mod common;

use common::UserScratch;
use serde_json::Value;

use std::fs;

fn refusal(address: &str) -> Value {
    let project = tempfile::tempdir().unwrap();
    fs::write(
        project.path().join("vibe.toml"),
        "[project]\nname = \"host\"\ngroup = \"org.demo\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    let specs = project.path().join("vibevm/vibespecs/common");
    fs::create_dir_all(&specs).unwrap();
    fs::write(
        specs.join("OWN.md"),
        "# Own {#root}\n\n## Commits {#commits}\n\nCOMMIT_RULES\n",
    )
    .unwrap();
    let user = UserScratch::new();
    let out = user
        .vibe()
        .env_remove("VIBE_UNATTENDED")
        .env_remove("VIBE_INVOKED_BY")
        .args(["--json", "show", "section", address, "--path"])
        .arg(project.path())
        .output()
        .unwrap();
    let stderr = std::str::from_utf8(&out.stderr).unwrap();
    assert_eq!(out.status.code(), Some(1), "{stderr}");
    assert!(out.stdout.is_empty());
    let line = stderr
        .lines()
        .rfind(|line| line.starts_with('{'))
        .unwrap_or_else(|| panic!("missing error envelope in {stderr}"));
    let error: Value = serde_json::from_str(line).unwrap();
    assert_eq!(error["ok"], false);
    error
}

#[test]
fn unknown_package_refusal_carries_kind() {
    let error = refusal("spec://no.such/pkg/X#a");
    assert_eq!(error["kind"], "not-installed");
    assert!(error["error"].as_str().unwrap().contains("no.such/pkg"));
}

#[test]
fn missing_anchor_refusal_carries_kind() {
    let error = refusal("spec://org.demo/host/common/OWN#nosuch");
    assert_eq!(error["kind"], "anchor-not-found");
}
