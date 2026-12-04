//! Native pinned fold, fact inventory and issuer-pinned blind readings.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-095#DESLOP-EVAL-CORPUS");
use super::*;
use progress_core::{evidence::NoEvidence, parse::parse_document, terminal::*};
use vibe_requirements::change::*;
use vibe_workflow::{
    model::CandidateDisposition::*,
    tracks::deslop::{
        fold::*,
        readers::{Frozen, Reading, replay_readers},
    },
};
const URI: &str = "spec://org.acme/demo/domain";
const DOC: &str = "vibevm/vibespecs/domain.xml";
const EDGE: &str = "src/edge.rs";
const ID: &str = "chg-0123456789abcdef0123456789abcdef";
fn facts(root: &Path) -> Result<Value> {
    let (md, _) = vibe_specdoc::load_spec_text(&root.join(DOC))?;
    let doc = parse_document(URI, &md);
    let mut rows = json!({});
    for f in doc.blocks.iter().flat_map(|b| &b.facts) {
        let Some(u) = fact_address(&doc, f) else {
            continue;
        };
        let m = fact_marker(&doc, f).context("fact marker")?;
        let term = resolve_terminal(&u, m, f.requirements.as_ref(), &NoEvidence);
        ensure!(rows.get(&u).is_none());
        rows[u] = json!({"status":format!("{}/{}",m.stage.as_str(),m.state.as_str()),"requires":f.requirements.as_ref().map(|r|r.to_csv()),"terminal":term.outcome});
    }
    Ok(rows)
}
fn parent_loss(c: &Case, a: &mut Arm, before: &str, after: &str, level: &str) -> Result<()> {
    use ring::signature::{Ed25519KeyPair, KeyPair};
    use std::os::unix::fs::PermissionsExt;
    let root = a.consumer();
    let home = root.parent().context("sandbox")?.join("home");
    let author = Ed25519KeyPair::from_seed_unchecked(&[74; 32]).unwrap();
    let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
    let store = ".vibe/trust/workflow-signers.toml";
    put(
        &home,
        store,
        format!(
            "schema=1\n[[signers]]\nid='author'\npublic_key_hex='{}'",
            hex(author.public_key().as_ref())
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
    let ack = "parent-ack.json";
    put(
        &root,
        ack,
        r#"{"schema":1,"kind":"deslop-candidate","material":"materials/candidate.json"}"#,
    )?;
    put(&root, ".gitignore", ".vibe/\n")?;
    git(&root, &["init", "-q"])?;
    git(&root, &["add", "."])?;
    git(&root, &["commit", "-qm", "parent fixture"])?;
    let base = git(&root, &["rev-parse", "HEAD"])?;
    art(a, "parent-base", &base)?;
    let start = cli(
        c,
        a,
        &[
            "workflow",
            "start",
            "--track",
            "deslop",
            "--creation-key",
            "parent",
            "--control-level",
            level,
        ],
    )?;
    let sid = start["session_id"].as_str().context("session")?;
    let step = start["step_id"].as_str().context("step")?;
    let mat = root.join(format!(".vibe/workflows/{sid}/materials"));
    let blob = |s: &str| -> Result<Value> {
        let h = sha256(s.as_bytes());
        put(&mat, &h, s)?;
        Ok(json!({"path":format!("materials/{h}"),"sha256":h}))
    };
    let observed = blob(before)?["sha256"].clone();
    let row = |id| json!({"id":format!("{URI}#{id}"),"pass":"dse","disposition":"retire-zombie","retirement_reason":"Replace parent","evidence":[observed]});
    let mut candidate = json!({"schema":1,"step_id":step,"base_revision":base,"domain":"deadline","write_area":[DOC],"members":[row("Deadline"),row("warn-before")],"fold":{"change":ID,"files":[{"path":DOC,"before":blob(before)?,"after":blob(after)?}]},"cleanup":[]});
    let ident = vibe_safefs::Project::open(&root)?.identity_token()?;
    let sig = author.sign(&serde_json::to_vec(&json!([
        "deslop-author-v1",
        ident,
        sid,
        candidate
    ]))?);
    candidate["author_attestation"] =
        json!({"signer_id":"author","signature_hex":hex(sig.as_ref())});
    put(&mat, "candidate.json", serde_json::to_vec(&candidate)?)?;
    let r = cli(
        c,
        a,
        &[
            "workflow",
            "next",
            "--session",
            sid,
            "--ack",
            step,
            "--issued-generation",
            &start["generation"].to_string(),
            "--evidence",
            ack,
        ],
    )?;
    ensure!(r["outcome"] == "repair-needed", "{r}");
    obj(a, "parent-candidate", candidate)
}
fn readers(a: &mut Arm, dir: &Path) -> Result<()> {
    let mut data = BTreeMap::new();
    for entry in fs::read_dir(dir.join("readers"))? {
        let e = entry?;
        let k = e
            .file_name()
            .into_string()
            .map_err(|_| anyhow::anyhow!("reader filename"))?;
        let bytes = fs::read(e.path())?;
        art(a, &k.replace('.', "-"), &bytes)?;
        data.insert(k, bytes);
    }
    let key = fs::read(dir.join("grader/key.json"))?;
    let frozen = Frozen {
        scope: &data["scope.txt"],
        questions: &data["questions.json"],
        key: &key,
    };
    let reading = |label| Reading {
        corpus: &data[&format!("{label}.txt")],
        envelope: &data[&format!("{label}.envelope.json")],
        answers: &data[&format!("{label}-response.json")],
    };
    for label in ["lossy", "corrected"] {
        let r = replay_readers(
            "6d000e8d0d6c70c5b3b7f550b44f357f4b6339791e95c69120497a525564b5e9",
            &data["capture-receipt.json"],
            &frozen,
            reading("baseline"),
            reading(label),
        )
        .map_err(workflow_error)?;
        obj(
            a,
            &format!("{label}-result"),
            json!({"lost":r.lost,"accepted":r.require_no_loss().is_ok(),"before":r.before.input_bytes,"after":r.after.input_bytes}),
        )?;
    }
    Ok(())
}
pub(super) fn collect(c: &Case, a: &mut Arm, dir: &Path, arm: &str) -> Result<()> {
    let root = a.consumer();
    let corrected = arm == "corrected";
    let before = fs::read_to_string(root.join(DOC))?;
    let edge = fs::read_to_string(root.join(EDGE))?;
    let doc = vibe_specdoc::from_xml(&before)?;
    let base = vibe_specdoc::unit_digest(&doc.sections[0]);
    art(a, "before", &before)?;
    art(a, "edge-before", &edge)?;
    obj(a, "facts-before", facts(&root)?)?;
    let level = if corrected { "strict" } else { arm };
    put(
        &root,
        "vibevm/workflow.toml",
        format!("schema=1\ncontrol_level='{level}'\n"),
    )?;
    cli(
        c,
        a,
        &["change", "new", "--id", ID, "--title", "Distill deadline"],
    )?;
    let ws = vibe_workspace::Workspace::discover_selected(&root)?;
    let change = root.join("vibevm/vibespecs/changes").join(ID);
    let operation = if corrected {
        "class='retext'\npayload='payload/deadline.xml'"
    } else {
        "class='remove'\nreason='Replace parent'"
    };
    let delta = format!(
        "schema=1\n[[operation]]\nid='op-deadline'\ntarget='{URI}#Deadline'\nbase='{base}'\n{operation}\n"
    );
    put(&change, "delta.toml", &delta)?;
    art(a, "delta", delta)?;
    if corrected {
        put(
            &change,
            "payload/deadline.xml",
            fs::read(dir.join("corrected.xml"))?,
        )?;
    }
    let m = read_change_model(&ws, ID)?;
    let docs = read_documents(&ws, &m)?;
    let plan = plan_fold(&m, &docs, false);
    let u = |s| format!("{URI}#{s}");
    let choices = if corrected {
        Selections::from([
            (u("duplicate"), (MergeDuplicate, Some(u("expire-at")))),
            (u("vacuous"), (TautologyDrop, None)),
            (u("obsolete"), (RetireZombie, None)),
        ])
    } else {
        Selections::from([
            (u("Deadline"), (RetireZombie, None)),
            (u("warn-before"), (RetireZombie, None)),
        ])
    };
    let held = vibe_safefs::Project::open(&root)?;
    let sources = [DOC.into(), EDGE.into()].into();
    let inventory = || local_inventory(&held, &docs, "org.acme/demo", &sources);
    obj(
        a,
        "inventory-before",
        inventory()
            .map_err(workflow_error)
            .context("native inventory")?,
    )?;
    let verdict = check_pinned(&m, &docs, &plan, &choices, FoldPhase::Staging);
    obj(
        a,
        "staging",
        json!({"refusal":verdict.as_ref().err().map(|e|e.as_str()),"selected":choices}),
    )?;
    if corrected {
        verdict.map_err(workflow_error).with_context(|| {
            format!(
                "corrected staging: {:?} {:?} {:?}",
                m.diagnostics, plan.writable_preview, plan.plan.operations
            )
        })?;
        readers(a, dir)?;
        git(&root, &["init", "-q"])?;
        git(&root, &["add", "."])?;
        git(&root, &["commit", "-qm", "DSE fixture"])?;
        let source: Files = [LIB, TEST, "src/clock.rs"]
            .into_iter()
            .map(|p| {
                Ok((
                    p.into(),
                    fs::read_to_string(root.join(if p == LIB { "src/lib.rs" } else { p }))?,
                ))
            })
            .collect::<Result<_>>()?;
        let mut previous = None;
        for p in ["loss", "corrected"] {
            let run = witness(
                &root,
                &source,
                &source,
                &fs::read(dir.join(format!("{p}.material.json")))?,
                true,
            )?;
            obj(a, &format!("{p}-witness"), &run)?;
            let result = super::review::collect(a, dir, p, &run)?;
            if let Some(loss) = previous {
                ensure!(result != loss);
            }
            previous = Some(result);
        }

        for p in ["loss", "corrected"] {
            for k in ["material", "packet"] {
                art(
                    a,
                    &format!("{p}-{k}"),
                    fs::read(dir.join(format!("{p}.{k}.json")))?,
                )?;
            }
        }
        for (k, v) in [
            ("project-only", Comparison::ProjectOnly),
            ("first-release", Comparison::FirstRelease),
        ] {
            obj(a, k, comparison(v).map_err(workflow_error)?)?;
        }
        cli(c, a, &["change", "apply", ID, "--plan-only"])?;
        ensure!(before == fs::read_to_string(root.join(DOC))?);
        apply_fold(&ws, &m, &docs, plan)?;
        put(&root, EDGE, edge.replace("#duplicate", "#expire-at"))?;
        obj(
            a,
            "inventory-after",
            inventory()
                .map_err(workflow_error)
                .context("native inventory")?,
        )?;
    } else {
        ensure!(verdict.is_err());
        parent_loss(
            c,
            a,
            &before,
            &vibe_specdoc::to_xml(&plan.documents["domain"]),
            level,
        )?;
    }
    let after = fs::read_to_string(root.join(DOC))?;
    let migrated = fs::read_to_string(root.join(EDGE))?;
    if corrected {
        art(
            a,
            "fold-diff",
            file_diff(DOC, Some(&before), Some(&after)).map_err(workflow_error)?,
        )?;
        art(
            a,
            "cleanup-diff",
            file_diff(EDGE, Some(&edge), Some(&migrated)).map_err(workflow_error)?,
        )?;
    }
    art(a, "after", after)?;
    art(a, "edge-after", migrated)?;
    obj(a, "facts-after", facts(&root)?)
}
