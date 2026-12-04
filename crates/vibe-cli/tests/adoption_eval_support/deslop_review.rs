//! Disposable test trust: fixture prose is fixed, certificates bind actual held bytes.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-095#DESLOP-EVAL-CORPUS");
use super::*;
use ring::signature::{Ed25519KeyPair, KeyPair};
use std::os::unix::fs::PermissionsExt;
use vibe_workflow::{
    error::WorkflowErrorCode::SkepticRequired, model::CandidateDisposition::MergeDuplicate,
    tracks::deslop::skeptic::*, trust::TrustStore,
};
fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}
fn key(seed: u8) -> Ed25519KeyPair {
    Ed25519KeyPair::from_seed_unchecked(&[seed; 32]).unwrap()
}
fn pubkey(k: &Ed25519KeyPair) -> String {
    hex(k.public_key().as_ref())
}
fn signed(k: &Ed25519KeyPair, tag: &str, fields: &[&str]) -> String {
    let mut f = tag.as_bytes().to_vec();
    for s in fields {
        f.extend_from_slice(&(s.len() as u64).to_be_bytes());
        f.extend_from_slice(s.as_bytes());
    }
    hex(k.sign(&f).as_ref())
}
fn wire(v: &impl serde::Serialize) -> Result<Vec<u8>> {
    let mut v = serde_json::to_value(v)?;
    v.sort_all_objects();
    Ok(serde_json::to_vec(&v)?)
}
pub(super) fn collect(a: &mut Arm, dir: &Path, label: &str, run: &Value) -> Result<Value> {
    let tmp = tempfile::tempdir()?;
    let home = tmp.path();
    let store = ".vibe/trust/workflow-signers.toml";
    put(
        home,
        store,
        format!(
            "schema=1\n[[signers]]\nid='owner'\npublic_key_hex='{}'\n",
            pubkey(&key(73))
        ),
    )?;
    for (p, m) in [
        ("", 0o700),
        (".vibe", 0o700),
        (".vibe/trust", 0o700),
        (store, 0o600),
    ] {
        fs::set_permissions(home.join(p), fs::Permissions::from_mode(m))?;
    }
    put(home, "witness", serde_json::to_vec(run)?)?;
    let root = a.consumer();
    let o = Command::new(std::env::current_exe()?)
        .args(["deslop_test_trust_verifier", "--nocapture"])
        .env("HOME", home)
        .env("VIBE_SETTINGS", home.join(".vibe"))
        .env("DESLOP_CASE_ROOT", &root)
        .env("DESLOP_CASE_FIXTURE", dir.canonicalize()?)
        .env("DESLOP_CASE_PROPOSAL", label)
        .output()?;
    ensure!(o.status.success(), "{o:?}");
    let signed = fs::read(home.join("verified"))?;
    art(a, &format!("review-{label}"), &signed)?;
    Ok(serde_json::from_slice(&signed)?)
}
#[test]
fn deslop_test_trust_verifier() -> Result<()> {
    let Some(root) = std::env::var_os("DESLOP_CASE_ROOT") else {
        return Ok(());
    };
    let root = Path::new(&root);
    let home = std::env::var_os("HOME").context("test home")?;
    let home = Path::new(&home);
    let dir = std::env::var_os("DESLOP_CASE_FIXTURE").context("fixture")?;
    let dir = Path::new(&dir);
    let label = std::env::var("DESLOP_CASE_PROPOSAL")?;
    let trust = TrustStore::load().map_err(workflow_error)?;
    let (owner, author, reader) = (key(73), key(74), key(75));
    let (author_key, reader_key) = (pubkey(&author), pubkey(&reader));
    let ident = vibe_safefs::Project::open(root)?.identity_token()?;
    let base = git(root, &["rev-parse", "HEAD"])?;
    let data = |suffix: &str| fs::read(dir.join(format!("{label}.{suffix}.json")));
    let material = data("material")?;
    let fixed = data("packet")?;
    let record: Value = serde_json::from_slice(&fs::read(home.join("witness"))?)?;
    let m: Value = serde_json::from_slice(&material)?;
    let body: Value =
        serde_json::from_slice(&fs::read(dir.join(format!("skeptic-{label}.json")))?)?;
    let h = sha256(&material);
    ensure!(
        body["material_sha256"] == h
            && body["packet_sha256"] == sha256(&fixed)
            && record["candidate_sha256"] == h
    );
    let before: Files = serde_json::from_value(m["before"].clone())?;
    let after: Files = serde_json::from_value(m["after"].clone())?;
    let mut files = BTreeMap::new();
    let mut area = vec![];
    let mut fold_diff = String::new();
    let mut cleanup_diff = String::new();
    for (p, b) in &before {
        ensure!(fs::read(root.join(p))? == b.as_bytes(), "unheld {p}");
        let a = after.get(p).map(String::as_str);
        let folded = if p.ends_with(".xml") {
            a
        } else {
            Some(b.as_str())
        };
        files.insert(
            p.as_str(),
            Images {
                before: Some(b),
                folded,
                after: a,
                protected: true,
            },
        );
        if Some(b.as_str()) != a {
            area.push(p.as_str());
            let d = file_diff(p, Some(b), a).map_err(workflow_error)?;
            if p.ends_with(".xml") {
                fold_diff += &d
            } else {
                cleanup_diff += &d
            }
        }
    }
    let s = &record["selected"];
    let text = |k: &str| s[k].as_str().unwrap();
    let probe = Probe {
        name: text("test"),
        command: "rustc --test lib.rs; probe checks::equality_guard --exact",
        finding: "deadline equality",
        input: "7,7",
        guard: text("test_file"),
        guard_sha256: text("test_sha256"),
        intended: "pass",
        counterexample: "failed: deadline equality",
        final_result: "pass",
        verifier_signature: "",
    };
    let probe_sha = sha256(&wire(&probe)?);
    let author_capture = signed(
        &owner,
        "vibe-author-capture/1",
        &[&ident, &base, &h, "fixture-author", "creation", &author_key],
    );
    let mut held = HeldEffect {
        project: &ident,
        base: &base,
        step: "deslop-apply",
        candidate: &material,
        intent: "Preserve timer behavior",
        members: [("deadline", MergeDuplicate)].into(),
        write_area: &area,
        fold_diff: &fold_diff,
        cleanup_diff: &cleanup_diff,
        files,
        callers: &[],
        local_edges: &[],
        unknown_consumers: &["unknown"],
        probes: std::slice::from_ref(&probe),
        author: Author {
            principal: "fixture-author",
            session: "creation",
            public_key_hex: &author_key,
            owner_signature: &author_capture,
        },
    };
    let packet = held.packet().map_err(workflow_error)?;
    let ph = sha256(&packet);
    let observation = signed(
        &owner,
        "vibe-checked-witness/1",
        &[&ident, &base, held.step, &h, &ph, &probe_sha],
    );
    let probe = Probe {
        verifier_signature: &observation,
        ..probe.clone()
    };
    held.probes = std::slice::from_ref(&probe);
    let principal = body["principal"].as_str().context("principal")?;
    let session = body["session"].as_str().context("session")?;
    let cert = signed(
        &owner,
        "vibe-reader-session/1",
        &[
            &ident,
            "fresh-agent",
            principal,
            session,
            &reader_key,
            &base,
            &h,
            &ph,
        ],
    );
    let mut response = body.clone();
    response.as_object_mut().unwrap().remove("packet_sha256");
    response.as_object_mut().unwrap().remove("material_sha256");
    response["reviewer"] =
        json!({"kind":"fresh-agent","public_key_hex":reader_key,"certificate":cert});
    response["signature"] = "".into();
    let r: Review = serde_json::from_value(response.clone())?;
    response["signature"] = hex(reader.sign(&r.signing_bytes(&held, &packet)).as_ref()).into();
    let r: Review = serde_json::from_value(response.clone())?;
    let missing = require_clearance(&trust, &held, None).unwrap_err();
    ensure!(missing == SkepticRequired);
    let checked = require_clearance(&trust, &held, Some((&packet, &r)));
    ensure!(checked.is_ok() == (label != "loss"));
    let mut wrong = r.clone();
    wrong.session = "creation".into();
    ensure!(verify_skeptic(&trust, &held, &packet, &wrong).is_err());
    wrong = r.clone();
    wrong.principal = "fixture-author".into();
    ensure!(verify_skeptic(&trust, &held, &packet, &wrong).is_err());
    ensure!(verify_skeptic(&trust, &held, &fixed, &r).is_err());
    held.base = "other";
    ensure!(verify_skeptic(&trust, &held, &packet, &r).is_err());
    put(
        home,
        "verified",
        serde_json::to_vec(
            &json!({"packet":serde_json::from_slice::<Value>(&packet)?,"signed":response,"author_capture":author_capture,"observation":observation,"missing":missing.as_str(),"clear":checked.is_ok(),"author_key":author_key,"owner_key":pubkey(&owner),"fixed_packet":sha256(&fixed)}),
        )?,
    )
}
