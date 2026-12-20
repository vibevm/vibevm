#![deny(unsafe_code)]
use std::{fs, process::Command};

#[test]
fn exit_code_busy_index_has_structured_error() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    assert!(
        Command::new("git")
            .current_dir(root)
            .args(["init", "-q"])
            .status()
            .unwrap()
            .success()
    );
    fs::write(root.join("f"), "work").unwrap();
    let lock = root.join(".git/index.lock");
    fs::write(&lock, "held").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_vibe"))
        .current_dir(root)
        .env("VIBE_SETTINGS", root.join("settings"))
        .args(["--json", "wt", "stage", "f"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(73), "{out:?}");
    let v: serde_json::Value = serde_json::from_slice(&out.stdout)
        .or_else(|_| serde_json::from_slice(&out.stderr))
        .unwrap();
    assert_eq!(v["error"]["code"], "git-index-locked");
    assert_eq!(fs::read(&lock).unwrap(), b"held");
}
