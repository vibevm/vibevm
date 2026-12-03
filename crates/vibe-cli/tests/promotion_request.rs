//! A product answer is verified before enrollment or session allocation.
#![cfg(unix)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-F-DIALECT-BRIDGE");
use ring::signature::{Ed25519KeyPair, KeyPair};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
};
const VIBE: &str = env!("CARGO_BIN_EXE_vibe");
const DOC: &str = "spec://org.acme/demo/domain";
const TARGET: &str = "spec://org.acme/demo/domain#Idle_timeout";
const LIVE: &str = "openspec/specs/session/spec.md";
const ARCHIVE: &str =
    "openspec/changes/archive/2026-11-30-shorten-idle-timeout/specs/session/spec.md";
const SESSION: &str = include_str!(
    "../../vibe-dialect/tests/corpus/openspec/2.2/lost-update/input/specs/session/spec.md"
);
const SHORTEN: &str = include_str!(
    "../../vibe-dialect/tests/corpus/openspec/2.2/lost-update/input/changes/ten-minutes/specs/session/spec.md"
);
const REQUEST: &str = "requests/import.json";
fn hex(b: &[u8]) -> String {
    b.iter().map(|n| format!("{n:02x}")).collect()
}
fn put(root: &Path, path: &str, data: &str) {
    let p = root.join(path);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, data).unwrap();
}
fn snapshot(p: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    walkdir::WalkDir::new(p)
        .into_iter()
        .map(Result::unwrap)
        .map(|e| {
            (
                e.path().into(),
                e.file_type().is_file().then(|| fs::read(e.path()).unwrap()),
            )
        })
        .collect()
}
fn cmd(root: &Path, home: &Path, program: &str, args: &[&str], code: i32) -> Vec<u8> {
    let o = Command::new(program)
        .current_dir(root)
        .env("HOME", home)
        .env("VIBE_SETTINGS", home.join("settings"))
        .env("VIBE_NO_DEFAULT_REGISTRY", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .args(args)
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(code), "{args:?}: {o:?}");
    o.stdout
}
fn workflow(root: &Path, home: &Path, args: &[&str], code: i32) -> Value {
    let before = snapshot(root);
    let args = [&["--json", "workflow", "--path", "."][..], args].concat();
    let raw = cmd(root, home, VIBE, &args, code);
    assert_eq!(before, snapshot(root));
    serde_json::from_slice(&raw).unwrap()
}
fn diagnosis(root: &Path, home: &Path) -> (Value, Value) {
    let report = workflow(root, home, &["diagnose"], 0);
    let preview = report["domains"]
        .as_array()
        .unwrap()
        .iter()
        .find_map(|r| r.get("import_preview"))
        .unwrap();
    (report["project_binding"].clone(), preview.clone())
}
fn find<'a>(preview: &'a Value, path: &str) -> &'a Value {
    preview["candidates"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["source_path"] == path && r["source_id"] == "Idle_timeout")
        .unwrap()
}
fn sign(key: &Ed25519KeyPair, binding: &Value, preview: &Value, path: &str, answer: &str) -> Value {
    let row = find(preview, path);
    let frame = json!([
        "vibe-workflow-selection-v1",
        binding,
        "import",
        "openspec",
        TARGET,
        row["locator"],
        row["origin_space"],
        preview["preview_sha256"],
        preview["subject_revision"],
        answer,
        "Keep the current timeout"
    ]);
    json!({"locator":row["locator"],"origin_space":row["origin_space"],"preview_sha256":preview["preview_sha256"],"subject_revision":preview["subject_revision"],"answer":answer,"rationale":"Keep the current timeout","signer_id":"owner","signature_hex":hex(key.sign(&serde_json::to_vec(&frame).unwrap()).as_ref())})
}
fn refused(root: &Path, home: &Path, path: &str, code: &str) {
    let start = "start --track import --creation-key pilot --control-level yolo --request";
    let args: Vec<_> = start.split_whitespace().chain([path]).collect();
    let r = workflow(root, home, &args, 1);
    assert_eq!(r["code"], code);
}
fn request(root: &Path, home: &Path, selection: Value, code: &str) {
    put(root,REQUEST,&json!({"schema":1,"action":"promote","domain":"openspec","target":TARGET,"selection":selection}).to_string());
    refused(root, home, REQUEST, code);
}
#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-F-DIALECT-BRIDGE")]
fn selection_is_bound_to_the_preview() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    let key = Ed25519KeyPair::from_seed_unchecked(&[39; 32]).unwrap();
    let pin = ".vibe/trust/workflow-signers.toml";
    let public = hex(key.public_key().as_ref());
    put(
        &home,
        pin,
        &format!("schema=1\n[[signers]]\nid=\"owner\"\npublic_key_hex=\"{public}\"\n"),
    );
    for p in ["", ".vibe", ".vibe/trust", pin] {
        let mode = if p == pin { 0o600 } else { 0o700 };
        fs::set_permissions(home.join(p), fs::Permissions::from_mode(mode)).unwrap();
    }
    let missing = "WF-MISSING-SELECTION";
    let prereq = "WF-PREREQUISITE-MISSING";
    let mut previous = None;
    for sub in ["empty-a", "empty-b", "demo"] {
        let root = &tmp.path().join(sub);
        if sub == "demo" {
            let reg = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vibevm/vibepacks");
            let setup = "--offline init demo --group org.acme --from-flow org.vibevm.world/vibesdd@=1.0.15 --registry";
            let args: Vec<_> = setup
                .split_whitespace()
                .chain([reg.to_str().unwrap()])
                .collect();
            cmd(tmp.path(), &home, VIBE, &args, 0);
            cmd(
                root,
                &home,
                VIBE,
                &["spec", "new", "domain.xml", "--title", "Domain"],
                0,
            );
            put(
                root,
                "vibevm/workflow.toml",
                "schema=1\ncontrol_level='yolo'\nallow_yolo_override=true\n",
            );
        }
        put(root, LIVE, SESSION);
        put(root, ARCHIVE, SHORTEN);
        let (_, base) = diagnosis(root, &home);
        let map = |path| {
            let r = find(&base, path);
            json!({"source_path":path,"locator":r["locator"],"source_id":"Idle_timeout","origin_space":r["origin_space"],"target":TARGET,"input":"idle","expected_output":"expire"})
        };
        let maps = |rows: Value| {
            put(
                root,
                "openspec/observations/import.json",
                &json!({"schema":1,"document":DOC,"mappings":rows,"witnesses":[]}).to_string(),
            )
        };
        maps(json!([map(LIVE), map(ARCHIVE)]));
        if sub == "demo" {
            for args in [
                "init -q",
                "add .",
                "-c user.name=T -c user.email=t@example.invalid -c commit.gpgsign=false commit -qm setup",
            ] {
                cmd(
                    root,
                    &home,
                    "git",
                    &args.split_whitespace().collect::<Vec<_>>(),
                    0,
                );
            }
        }
        let (binding, p) = diagnosis(root, &home);
        assert_eq!(binding.as_str().unwrap().len(), 64);
        let mut rows = p["candidates"].clone();
        rows.sort_all_objects();
        assert_eq!(
            p["preview_sha256"],
            vibe_workflow::state::sha256(&serde_json::to_vec(&rows).unwrap())
        );
        assert_eq!(p["subject_revision"].is_null(), sub != "demo");
        let signed = sign(&key, &binding, &p, LIVE, TARGET);
        request(root, &home, Value::Null, missing);
        let historical = sign(&key, &binding, &p, ARCHIVE, TARGET);
        request(root, &home, historical, missing);
        request(root, &home, sign(&key, &binding, &p, LIVE, "no"), missing);
        let mut unsigned = signed.clone();
        unsigned["signature_hex"] = json!("");
        request(root, &home, unsigned, missing);
        if sub != "demo" {
            if let Some((old_binding, old)) = previous.take() {
                assert_ne!(old_binding, binding);
                request(root, &home, old, missing);
            }
            request(root, &home, signed.clone(), prereq);
            std::os::unix::fs::symlink("import.json", root.join("requests/link")).unwrap();
            refused(root, &home, "requests/link", missing);
            fs::remove_file(root.join("requests/link")).unwrap();
            previous = Some((binding.clone(), signed.clone()));
        }
        maps(json!([map(LIVE), map(LIVE)]));
        let (_, ambiguous) = diagnosis(root, &home);
        request(root, &home, signed, missing);
        let duplicate = sign(&key, &binding, &ambiguous, LIVE, TARGET);
        request(root, &home, duplicate, missing);
    }
}
