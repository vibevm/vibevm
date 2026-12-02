//! The release smoke script (`distribution/release/smoke-bootstrap.sh`, and
//! `smoke-bootstrap.ps1` on Windows) run against the freshly built `vibe`:
//! it passes with the repository registry and stops at install with an empty
//! one. No test reaches the network.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn repository_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn run_smoke(registry: &Path) -> Output {
    let scripts = repository_root().join("distribution/release");
    let mut command = if cfg!(windows) {
        let mut command = Command::new("pwsh");
        command
            .args(["-NoLogo", "-NoProfile", "-NonInteractive"])
            .args(["-ExecutionPolicy", "Bypass", "-File"])
            .arg(scripts.join("smoke-bootstrap.ps1"));
        command
    } else {
        let mut command = Command::new("sh");
        command.arg(scripts.join("smoke-bootstrap.sh"));
        command
    };
    command
        .arg(env!("CARGO_BIN_EXE_vibe"))
        .arg(registry)
        .output()
        .unwrap()
}

#[test]
fn smoke_script_installs_wal_with_the_built_vibe() {
    let output = run_smoke(&repository_root().join("vibevm/vibepacks"));
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "stdout={stdout} stderr={stderr}");
    assert!(
        stdout.contains("org.vibevm.world/wal  dynamic"),
        "stdout={stdout}"
    );
    assert!(stdout.contains("smoke-bootstrap: ok"), "stdout={stdout}");
}

#[test]
fn smoke_script_fails_at_install_with_an_empty_registry() {
    let registry = tempfile::tempdir().unwrap();
    let output = run_smoke(registry.path());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "stderr={stderr}");
    assert!(
        stderr.contains("smoke-bootstrap: install failed"),
        "stderr={stderr}"
    );
}
