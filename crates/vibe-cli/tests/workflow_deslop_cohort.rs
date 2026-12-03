//! Literal signed candidate round trip over native fold and Rust verifier inventories.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-TRINITY-DCE-DSE-DTE");
use ring::signature::{Ed25519KeyPair, KeyPair};
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};
use vibe_workflow::state::sha256;
const DOC: &str = "vibevm/vibespecs/common/RULE.xml";
const RS: &str = "crates/checks/tests/verify.rs";
const BASE: &str = "spec://org.fixture/demo/common/RULE";
const ID: &str = "chg-0123456789abcdef0123456789abcdef";
fn put(root: &Path, path: &str, data: impl AsRef<[u8]>) {
    let p = root.join(path);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, data).unwrap();
}
fn run(root: &Path, cmd: &str, args: &[&str], ok: bool) -> String {
    let o = Command::new(cmd)
        .current_dir(root)
        .env("HOME", root.parent().unwrap().join("home"))
        .env("VIBE_SETTINGS", root.parent().unwrap().join("home/.vibe"))
        .args(args)
        .output()
        .unwrap();
    assert_eq!(o.status.success(), ok, "{args:?}: {o:?}");
    String::from_utf8(o.stdout).unwrap()
}
#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-TRINITY-DCE-DSE-DTE"
)]
fn parent_removal_expands_live_losses_before_any_control_gate() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let root = tmp.path().join("repo");
    let key = Ed25519KeyPair::from_seed_unchecked(&[29; 32]).unwrap();
    let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
    put(
        &home,
        ".vibe/trust/workflow-signers.toml",
        format!(
            "schema=1\n[[signers]]\nid='author'\npublic_key_hex='{}'",
            hex(key.public_key().as_ref())
        ),
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for (p, m) in [
            ("", 0o700),
            (".vibe", 0o700),
            (".vibe/trust", 0o700),
            (".vibe/trust/workflow-signers.toml", 0o600),
        ] {
            fs::set_permissions(home.join(p), fs::Permissions::from_mode(m)).unwrap();
        }
    }
    put(
        &root,
        "vibe.toml",
        "[project]\ngroup='org.fixture'\nname='demo'\nversion='1.0.0'\n",
    );
    put(&root, ".gitignore", ".vibe/\n");
    put(
        &root,
        "vibevm/workflow.toml",
        "schema=1\ncontrol_level='yolo'\n",
    );
    let verifier =
        format!("#[spec(verifies=\"{BASE}#B\")]\n#[test] fn verify_b() {{assert_eq!(2+2,4);}}\n");
    put(&root, RS, &verifier);
    let xml = r#"<spec xmlns="https://vibevm.org/spec/1"><P title="P" kind="req"><A title="A" kind="req"/><B title="B" kind="req"><p><I fact="true" status="spec/done" requires="verification">Keep I.</I></p></B></P><Keep title="Keep" kind="req"/></spec>"#;
    let parsed = vibe_specdoc::from_xml(xml).unwrap();
    let canonical = vibe_specdoc::to_xml(&parsed);
    let xml = canonical.as_str();
    put(&root, DOC, xml);
    let pin = vibe_specdoc::unit_digest(&parsed.sections[0]);
    let dir = root.join(format!("vibevm/vibespecs/changes/{ID}"));
    let cli = env!("CARGO_BIN_EXE_vibe");
    run(
        &root,
        cli,
        &["change", "new", "--title", "Retire parent", "--id", ID],
        true,
    );
    let delta = format!(
        "schema=1\n[[operation]]\nid='op-1'\nclass='remove'\ntarget='{BASE}#P'\nbase='{pin}'\nreason='Obsolete'\nheir='{BASE}#Keep'\n"
    );
    put(&dir, "delta.toml", &delta);
    let fixed = "chg-1123456789abcdef0123456789abcdef";
    run(
        &root,
        cli,
        &[
            "change",
            "new",
            "--title",
            "Keep inline contract",
            "--id",
            fixed,
        ],
        true,
    );
    let corrected = root.join(format!("vibevm/vibespecs/changes/{fixed}"));
    let keep_pin = vibe_specdoc::unit_digest(&parsed.sections[1]);
    put(
        &corrected,
        "delta.toml",
        format!(
            "{delta}[[operation]]\nid='op-2'\nclass='retext'\ntarget='{BASE}#Keep'\nbase='{keep_pin}'\npayload='payload/op-2.xml'\n"
        ),
    );
    put(
        &corrected,
        "payload/op-2.xml",
        r#"<spec xmlns="https://vibevm.org/spec/1"><Keep title="Keep" kind="req"><p><I fact="true" status="spec/done" requires="verification">Keep I.</I></p></Keep></spec>"#,
    );
    let git = |args: &[&str]| run(&root, "git", args, true);
    git(&["init", "-q"]);
    git(&["add", "."]);
    git(&[
        "-c",
        "commit.gpgsign=false",
        "-c",
        "user.name=Fixture",
        "-c",
        "user.email=test@example.invalid",
        "commit",
        "-qm",
        "fixture",
    ]);
    let base = git(&["rev-parse", "HEAD"]);
    let cli_json = |args: &[&str], ok| {
        serde_json::from_str::<Value>(&run(
            &root,
            cli,
            &[&["--json", "workflow"][..], args].concat(),
            ok,
        ))
        .unwrap()
    };
    let mut view = cli_json(
        &["start", "--track", "deslop", "--creation-key", "pilot"],
        true,
    );
    let session = view["session_id"].as_str().unwrap().to_string();
    let step = view["step_id"].clone();
    let material = root.join(format!(".vibe/workflows/{session}/materials"));
    let checkout = vibe_safefs::Project::open(&root)
        .unwrap()
        .identity_token()
        .unwrap();
    let selected = vibe_workspace::Workspace::discover_selected(&root).unwrap();
    use vibe_requirements::change::*;
    let m = read_change_model(&selected, ID).unwrap();
    let docs = read_documents(&selected, &m).unwrap();
    let plan = plan_fold(&m, &docs, false);
    let proposed = vibe_specdoc::to_xml(&plan.documents["common/RULE"]);
    let blob = |s: &str| {
        let h = sha256(s.as_bytes());
        put(&material, &h, s);
        h
    };
    let evidence = blob("Observed original contract and verifier.");
    let src = blob(&verifier);
    let before = blob(xml);
    let after = blob(&proposed);
    let row = |id: &str| json!({"id":format!("{BASE}#{id}"),"pass":"dse","disposition":"retire-zombie","retirement_reason":"Obsolete contract","evidence":[evidence]});
    let reference = |h: &str| json!({"path":format!("materials/{h}"),"sha256":h});
    let mut effect = json!({"schema":1,"step_id":step,"base_revision":base.trim(),"domain":"rule","write_area":[DOC,RS],"members":[row("P"),row("A")],"fold":{"change":ID,"files":[{"path":DOC,"before":reference(&before),"after":reference(&after)}]},"cleanup":[{"path":RS,"before":reference(&src),"after":null}]});
    let ack = home.join("candidate.json");
    put(
        &home,
        "candidate.json",
        r#"{"schema":1,"kind":"deslop-candidate","material":"materials/candidate.json"}"#,
    );
    let submit = |view: &Value, e: &Value, ok| {
        let mut e = e.clone();
        let sig = key
            .sign(&serde_json::to_vec(&json!(["deslop-author-v1", checkout, session, e])).unwrap());
        e["author_attestation"] = json!({"signer_id":"author","signature_hex":hex(sig.as_ref())});
        put(&material, "candidate.json", e.to_string());
        cli_json(
            &[
                "next",
                "--session",
                &session,
                "--ack",
                step.as_str().unwrap(),
                "--issued-generation",
                &view["generation"].to_string(),
                "--evidence",
                ack.to_str().unwrap(),
            ],
            ok,
        )
    };
    fs::remove_file(material.join(&src)).unwrap();
    assert_eq!(submit(&view, &effect, false)["code"], "WF-INVALID-STATE");
    put(&material, &src, "bad digest");
    assert_eq!(submit(&view, &effect, false)["code"], "WF-INVALID-STATE");
    blob(&verifier);
    for (count, ids) in [(3, vec!["B", "I"]), (2, vec!["I"])] {
        view = submit(&view, &effect, true);
        assert_eq!(view["session_id"], session);
        assert_eq!(view["step_id"], step);
        assert_eq!(view["outcome"], "repair-needed");
        let missing = view["missing_input"].as_array().unwrap();
        assert_eq!(missing.len(), count, "{view}");
        for id in ids {
            assert!(missing.contains(&json!(format!("{BASE}#{id}"))));
        }
        assert!(missing.contains(&json!(format!("{RS}#checks::tests::verify::verify_b"))));
        if count == 3 {
            effect["members"].as_array_mut().unwrap().push(row("B"));
        }
    }
    effect["members"].as_array_mut().unwrap().extend([json!({"id":format!("{RS}#checks::tests::verify::verify_b"),"pass":"dte","disposition":"retire-zombie","retirement_reason":"Behavior B retired","evidence":[evidence]}),json!({"id":format!("{BASE}#I"),"pass":"dse","disposition":"essential-contract","retained_promise":"Keep I.","successor":format!("{BASE}#I"),"witness":evidence,"evidence":[evidence]})]);
    view = submit(&view, &effect, true);
    assert_eq!(view["missing_input"], json!([format!("{BASE}#I")]));
    let fixed_model = read_change_model(&selected, fixed).unwrap();
    let fixed_docs = read_documents(&selected, &fixed_model).unwrap();
    let plan = plan_fold(&fixed_model, &fixed_docs, false);
    let kept = vibe_specdoc::to_xml(&plan.documents["common/RULE"]);
    fs::remove_file(material.join(after)).unwrap();
    effect["fold"]["change"] = fixed.into();
    effect["fold"]["files"][0]["after"] = reference(&blob(&kept));
    view = submit(&view, &effect, true);
    assert_eq!(view["step_id"], "classify-cohort");
    assert_eq!(view["prompt"]["write_area"], json!([]));
    assert_eq!(fs::read(root.join(DOC)).unwrap(), xml.as_bytes());
    assert_eq!(fs::read(root.join(RS)).unwrap(), verifier.as_bytes());
}
