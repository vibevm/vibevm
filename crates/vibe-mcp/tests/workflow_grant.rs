//! Exercise workflow operations with the authority captured by the server.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-096#MCP-WORKFLOW-TOOLS");
use serde_json::json;
use specmark::spec;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use vibe_mcp::{ServerContext, workflow_grant::output};
use vibe_workflow::{
    error::WorkflowErrorCode::{InvalidState, UnsafePath},
    frontier,
    state::{MutationRequest, session_id},
};

fn snapshot(root: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    fn walk(base: &Path, p: &Path, out: &mut BTreeMap<PathBuf, Option<Vec<u8>>>) {
        for entry in fs::read_dir(p).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            let key = path.strip_prefix(base).unwrap().to_owned();
            if entry.file_type().unwrap().is_dir() {
                out.insert(key, None);
                walk(base, &path, out);
            } else {
                out.insert(key, Some(fs::read(path).unwrap()));
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}
fn start(key: &str) -> MutationRequest {
    serde_json::from_value(json!({"schema":1,"session_id":session_id(key).unwrap(),"expected_predecessor":null,"issued_generation":null,"op":"start","args":{"creation_key":key,"track":"bridge","control_level":"strict","storage":"private","destination_id":"private"}})).unwrap()
}
#[test]
#[spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-096#MCP-WORKFLOW-TOOLS")]
fn held_root_survives_rebinding() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("consumer");
    let moved = tmp.path().join("original");
    let outside = tmp.path().join("outside");
    let failed = ServerContext::new(&root);
    fs::create_dir(&root).unwrap();
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("proof"), b"outside sentinel").unwrap();
    fs::write(
        root.join("vibe.toml"),
        "[project]\nname='fixture'\ngroup='org.test'\nversion='1.0.0'\n",
    )
    .unwrap();
    fs::write(root.join(".gitignore"), ".vibe/\n").unwrap();
    for cmd in [
        &["init", "-q"][..],
        &["add", "."],
        &["commit", "-qm", "base"],
    ] {
        assert!(
            Command::new("git")
                .current_dir(&root)
                .args([
                    "-c",
                    "user.name=Tester",
                    "-c",
                    "user.email=test@example.invalid",
                    "-c",
                    "commit.gpgsign=false"
                ])
                .args(cmd)
                .status()
                .unwrap()
                .success()
        );
    }
    let ctx = ServerContext::with_store_root(&root, &outside);
    assert!(!root.join(".vibe").exists());
    assert_eq!(
        failed.workflow_grant().project().unwrap_err().code,
        UnsafePath
    );
    let grant = ctx.workflow_grant().clone();
    let req = start("first");
    let report = grant
        .with_store(None, |s| frontier::start(s, &req))
        .unwrap();
    let view = grant
        .with_store(None, |s| s.status(&req.session_id))
        .unwrap();
    assert_eq!(report["step_id"], view["step_id"]);
    let before = snapshot(&root.join(".vibe"));
    let external = snapshot(&outside);
    // A locally authored locator has no authority to name an external store.
    let locator = root
        .join(".vibe/workflow-local")
        .join(&req.session_id)
        .join("locator.json");
    let original = fs::read(&locator).unwrap();
    let mut forged: serde_json::Value = serde_json::from_slice(&original).unwrap();
    forged["storage"] = json!("custom");
    forged["destination_id"] = json!(outside);
    fs::write(&locator, forged.to_string()).unwrap();
    let tampered = snapshot(&root.join(".vibe"));
    assert_eq!(
        grant
            .with_store(None, |s| s.status(&req.session_id))
            .unwrap_err()
            .code,
        UnsafePath
    );
    assert_eq!(
        grant
            .with_store(None, |s| frontier::start(s, &req))
            .unwrap_err()
            .code,
        UnsafePath
    );
    assert_eq!(snapshot(&root.join(".vibe")), tampered);
    fs::write(&locator, original).unwrap();
    assert_eq!(
        grant
            .with_store(Some(&outside), |_| Ok(()))
            .unwrap_err()
            .code,
        UnsafePath
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        symlink(outside.join("proof"), root.join("leaf")).unwrap();
        symlink(&outside, root.join("ancestor")).unwrap();
        for path in ["leaf", "ancestor/proof", "../outside/proof"] {
            assert_eq!(
                grant
                    .read(Path::new(path), 512, InvalidState)
                    .unwrap_err()
                    .code,
                UnsafePath
            );
        }
        assert_eq!(
            grant
                .with_store(Some(Path::new("ancestor")), |_| Ok(()))
                .unwrap_err()
                .code,
            UnsafePath
        );
    }
    let second = start("second");
    // Resolve the Store first: the engine itself must refuse, even if the caller
    // retains it past a rename. Replace the name with a real directory, not a link.
    grant
        .with_store(None, |store| {
            fs::rename(&root, &moved).unwrap();
            fs::rename(&outside, &root).unwrap();
            assert_eq!(store.status(&req.session_id).unwrap_err().code, UnsafePath);
            assert_eq!(
                frontier::start(store, &second).unwrap_err().code,
                UnsafePath
            );
            Ok(())
        })
        .unwrap();
    assert_eq!(snapshot(&moved.join(".vibe")), before);
    assert_eq!(snapshot(&root), external);
    assert_eq!(
        grant
            .read(Path::new("proof"), 512, InvalidState)
            .unwrap_err()
            .code,
        UnsafePath
    );
}

#[test]
#[spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-096#MCP-WORKFLOW-TOOLS")]
fn canonical_report_text_and_value() {
    let ok = output(Ok(json!({"expected_predecessor":"inspect","effect_manifest_sha256":"abc","prompt":{"body":"é"}}))).unwrap();
    assert_eq!(
        ok.text(),
        r#"{"digests":["abc"],"effect_manifest_sha256":"abc","expected_predecessor":"inspect","prompt":{"body":"é"}}"#
    );
    let refusal = output(Err(UnsafePath.into())).unwrap();
    assert!(refusal.is_error());
    assert_eq!(
        refusal.text(),
        r#"{"code":"WF-UNSAFE-PATH","details":null,"ok":false}"#
    );
    for out in [ok, refusal] {
        assert_eq!(
            out.structured(),
            &serde_json::from_str::<serde_json::Value>(out.text()).unwrap()
        );
    }
}
