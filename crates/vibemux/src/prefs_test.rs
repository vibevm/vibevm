#![deny(unsafe_code)]
use std::{path::Path, process::Command};

pub fn set(repo: &Path, home: &Path, key: &str, value: &str, layer: &str) {
    let binary = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/debug")
        .join(format!("vibe{}", std::env::consts::EXE_SUFFIX));
    let mut cli = if binary.is_file() {
        Command::new(binary)
    } else {
        let mut cmd = Command::new(env!("CARGO"));
        cmd.current_dir(env!("CARGO_MANIFEST_DIR")).args([
            "run",
            "--locked",
            "--offline",
            "--quiet",
            "-p",
            "vibe-cli",
            "--bin",
            "vibe",
            "--",
        ]);
        cmd
    };
    let result = cli
        .env("VIBE_SETTINGS", home)
        .args(["prefs", "set", key, value, "--layer", layer, "--path"])
        .arg(repo)
        .output()
        .unwrap();
    assert!(result.status.success(), "{result:?}");
}
