mod common;

use common::UserScratch;
use std::{fs, process::Output};

fn publish(json: bool, extra: &[&str]) -> Output {
    let root = tempfile::tempdir().unwrap();
    let project = root.path().join("project");
    let package = root.path().join("notes");
    fs::create_dir(&project).unwrap();
    fs::create_dir(&package).unwrap();
    fs::write(project.join("vibe.toml"), "[project]\nname='publisher'\nversion='0.1.0'\n[[registry]]\nname='acme'\nurl='https://github.com/acme'\n").unwrap();
    fs::write(
        package.join("vibe.toml"),
        "[package]\ngroup='org.acme'\nname='notes'\nkind='flow'\nversion='0.1.0'\n",
    )
    .unwrap();
    fs::write(package.join("payload"), "hello\n").unwrap();
    let user = UserScratch::new();
    let mut command = user.vibe();
    command
        .env("VIBE_NO_DEFAULT_REGISTRY", "1")
        .env_remove("VIBEVM_PUBLISH_TOKEN")
        .env_remove("VIBEVM_PUBLISH_TOKEN_GITHUB")
        .env("HTTPS_PROXY", "http://127.0.0.1:9")
        .env("https_proxy", "http://127.0.0.1:9");
    if json {
        command.arg("--json");
    }
    command
        .args(["registry", "publish"])
        .arg(package)
        .arg("--path")
        .arg(project)
        .args(extra)
        .output()
        .unwrap()
}

#[test]
fn dry_run_without_token_reports_presence_not_checked() {
    let output = publish(false, &["--dry-run"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = std::str::from_utf8(&output.stdout).unwrap();
    assert!(
        stdout.contains("repository presence: not checked (no publish token for github.com)"),
        "{stdout}"
    );
    assert!(
        stdout.contains("would push to `https://github.com/acme/"),
        "{stdout}"
    );
    assert!(stdout.contains("tag `v0.1.0`"), "{stdout}");
    assert!(!stdout.contains("Loaded publish token"), "{stdout}");
}

#[test]
fn dry_run_without_token_json_reports_repo_presence_unchecked() {
    let output = publish(true, &["--dry-run"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["repo_presence"], "unchecked");
    assert_eq!(report["dry_run"], true);
    assert_eq!(report["created_repo"], false);
    assert_eq!(report["host"], "github.com");
    assert_eq!(report["tag"], "v0.1.0");
}

#[test]
fn publish_without_token_still_refuses() {
    let output = publish(false, &[]);
    assert!(!output.status.success());
    let stderr = std::str::from_utf8(&output.stderr).unwrap();
    assert!(
        stderr.contains("no token available for host `github.com`"),
        "{stderr}"
    );
}
