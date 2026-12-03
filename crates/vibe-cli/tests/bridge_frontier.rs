//! A real offline install between the approval and the ordinary M1 change frontier.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-094#HOST-BRIDGE-MIXED");
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path, process::Command};
use vibe_workflow::state::sha256;
const MAN: &str = "[project]\ngroup='org.fixture'\nname='bridge'\nversion='1.0.0'\n";
const SELECTED: &str = "process='vibesdd'\n[requires.packages]\n'flow:org.vibevm.world/working-rules'='=1.0.14'\n'flow:org.vibevm.world/vibesdd'='=1.0.15'\n";
fn put(root: &Path, path: &str, data: impl AsRef<[u8]>) {
    let p = root.join(path);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, data).unwrap();
}
fn git(root: &Path, args: &[&str]) {
    let out = Command::new("git")
        .current_dir(root)
        .env("GIT_AUTHOR_NAME", "Fixture")
        .env("GIT_AUTHOR_EMAIL", "fixture@example.invalid")
        .env("GIT_COMMITTER_NAME", "Fixture")
        .env("GIT_COMMITTER_EMAIL", "fixture@example.invalid")
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
}
fn run(root: &Path, args: &[&str], ok: bool) -> Vec<u8> {
    let home = root.parent().unwrap().join("home");
    fs::create_dir_all(&home).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_vibe"))
        .current_dir(root)
        .env("HOME", &home)
        .env("VIBE_SETTINGS", home.join("settings"))
        .env("VIBE_NO_DEFAULT_REGISTRY", "1")
        .args(args)
        .output()
        .unwrap();
    assert_eq!(
        out.status.success(),
        ok,
        "{args:?}: {} {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}
fn workflow(root: &Path, args: &[&str], ok: bool) -> Value {
    serde_json::from_slice(&run(
        root,
        &[&["--json", "workflow"][..], args].concat(),
        ok,
    ))
    .unwrap()
}
fn start(root: &Path) -> Value {
    workflow(
        root,
        &["start", "--track", "bridge", "--creation-key", "bridge"],
        true,
    )
}
fn ack(root: &Path, v: &Value, e: &Value, ok: bool) -> Value {
    let path = root.parent().unwrap().join("ack.json");
    fs::write(&path, e.to_string()).unwrap();
    workflow(
        root,
        &[
            "next",
            "--session",
            v["session_id"].as_str().unwrap(),
            "--ack",
            v["step_id"].as_str().unwrap(),
            "--issued-generation",
            &v["generation"].to_string(),
            "--evidence",
            path.to_str().unwrap(),
        ],
        ok,
    )
}
fn fixture(root: &Path, level: &str) {
    put(root, "vibe.toml", MAN);
    put(
        root,
        "vibevm/vibespecs/common/RULE.xml",
        r#"<spec xmlns="https://vibevm.org/spec/1"><Rule title="Rule" kind="req"><p>Original.</p></Rule></spec>"#,
    );
    put(root, ".gitignore", ".vibe/\n");
    put(
        root,
        "vibevm/workflow.toml",
        format!("schema=1\ncontrol_level='{level}'\n"),
    );
    vibe_core::manifest::Lockfile::empty("vibe", "1970-01-01T00:00:00Z")
        .write(root.join("vibe.lock"))
        .unwrap();
    git(root, &["init", "-q"]);
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "fixture"]);
}
fn files(root: &Path) -> BTreeMap<String, Vec<u8>> {
    walkdir::WalkDir::new(root)
        .into_iter()
        .filter_entry(|e| !matches!(e.file_name().to_str(), Some(".git" | ".vibe")))
        .map(Result::unwrap)
        .filter(|e| e.file_type().is_file())
        .map(|e| {
            (
                vibe_core::machine_json_path(e.path().strip_prefix(root).unwrap()),
                fs::read(e.path()).unwrap(),
            )
        })
        .collect()
}
fn install(root: &Path) {
    let registry = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../vibevm/vibepacks")
        .canonicalize()
        .unwrap();
    run(
        root,
        &[
            "--offline",
            "install",
            "--registry",
            registry.to_str().unwrap(),
            "--assume-yes",
        ],
        true,
    );
}
fn stage(root: &Path, demo: &Path) {
    let before = files(root);
    let after = files(demo);
    let mut paths = Vec::new();
    for (name, data) in &after {
        if before.get(name) == Some(data) || name == "vibevm/workflow.toml" {
            continue;
        }
        put(
            root,
            &format!(".vibe/bridge-rehearsal/{}.json", paths.len()),
            json!({"before":before.get(name).map(|b|sha256(b)),"replacement":data}).to_string(),
        );
        paths.push(name);
    }
    put(
        root,
        ".vibe/bridge-rehearsal/paths.json",
        json!(paths).to_string(),
    );
}
#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-094#HOST-BRIDGE-MIXED")]
fn legacy_enrollment_precedes_change_creation() {
    let tmp = tempfile::tempdir().unwrap();
    let demo = tmp.path().join("demo");
    fixture(&demo, "yolo");
    put(&demo, "vibe.toml", format!("{MAN}{SELECTED}"));
    install(&demo);
    let root = tmp.path().join("legacy");
    fixture(&root, "yolo");
    stage(&root, &demo);
    let strict = tmp.path().join("strict");
    fixture(&strict, "strict");
    stage(&strict, &demo);
    let inspect = start(&strict);
    let inventory: Value =
        serde_json::from_str(inspect["prompt"]["expected_evidence"][1].as_str().unwrap()).unwrap();
    let pause = ack(&strict, &inspect, &inventory, true);
    assert_eq!(pause["outcome"], "awaiting-owner");
    assert_eq!(
        ack(&strict, &pause, &json!({"approved":true}), false)["code"],
        "WF-APPROVAL-REQUIRED"
    );
    let inspect = start(&root);
    let inventory: Value =
        serde_json::from_str(inspect["prompt"]["expected_evidence"][1].as_str().unwrap()).unwrap();
    let mut wrong = inventory.clone();
    wrong["base_revision"] = "fake".into();
    assert_eq!(
        ack(&root, &inspect, &wrong, false)["code"],
        "WF-STALE-APPROVAL"
    );
    let task = ack(&root, &inspect, &inventory, true);
    assert_eq!(task["step_id"], "install-enrollment");
    assert_eq!(task["prompt"]["gate_class"], "architectural");
    let effects = root.join(format!(
        ".vibe/workflows/{}/generations/{}/effects",
        task["session_id"].as_str().unwrap(),
        task["generation"]
    ));
    let mut entries = fs::read_dir(effects).unwrap();
    let digest = entries.next().unwrap().unwrap().path();
    let receipt: Value =
        serde_json::from_slice(&fs::read(digest.join("receipt.json")).unwrap()).unwrap();
    assert_eq!(receipt["provenance"], "auto-yolo");
    let changes = root.join("vibevm/vibespecs/changes");
    assert!(!changes.exists());
    for f in ["vibe.toml", "vibe.lock"] {
        fs::copy(demo.join(f), root.join(f)).unwrap();
    }
    install(&root);
    let lock = vibe_core::manifest::Lockfile::read(root.join("vibe.lock")).unwrap();
    let installed:Vec<_>=["vibesdd","working-rules"].map(|n|{let row=lock.packages.iter().find(|r|r.name==n).unwrap();json!({"coordinate":format!("{}/{n}",row.group),"version":row.version,"content_hash":row.content_hash})}).into();
    let hash = |f| sha256(&fs::read(root.join(f)).unwrap());
    let evidence = json!({"manifest_sha256":hash("vibe.toml"),"lock_sha256":hash("vibe.lock"),"installed":installed});
    let mut bad = evidence.clone();
    bad["lock_sha256"] = "wrong".into();
    assert_eq!(ack(&root, &task, &bad, false)["code"], "WF-STALE-APPROVAL");
    let next = ack(&root, &task, &evidence, true);
    assert_eq!(next["step_id"], "inspect");
    assert!(!changes.exists());
    let create = ack(&root, &next, &json!({"change_id":null}), true);
    assert_eq!(create["step_id"], "create-change");
    let selection: Value =
        serde_json::from_str(create["prompt"]["expected_evidence"][0].as_str().unwrap()).unwrap();
    assert_eq!(
        ack(&root, &create, &json!({"change_id":"wrong"}), false)["code"],
        "WF-PREREQUISITE-MISSING"
    );
    let id = selection["change_id"].as_str().unwrap();
    run(
        &root,
        &["change", "new", "--title", "Bridge proof", "--id", id],
        true,
    );
    assert_ne!(
        ack(&root, &create, &selection, true)["step_id"],
        "create-change"
    );
    let already = start(&demo);
    let accepts = already["prompt"]["expected_evidence"].as_array().unwrap();
    assert_eq!(accepts.len(), 1);
    assert_eq!(
        ack(&demo, &already, &json!({"change_id":null}), true)["step_id"],
        "create-change"
    );
}
