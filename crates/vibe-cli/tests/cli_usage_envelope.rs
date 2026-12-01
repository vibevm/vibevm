mod common;

use common::UserScratch;
use serde_json::Value;

#[test]
fn a_mistyped_flag_under_json_is_a_usage_envelope() {
    let output = UserScratch::new()
        .vibe()
        .args(["install", "--no-such-flag", "--json"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    let stderr = std::str::from_utf8(&output.stderr).unwrap().trim();
    assert_eq!(stderr.lines().count(), 1, "{stderr}");
    let doc: Value = serde_json::from_str(stderr).unwrap();
    assert_eq!(doc.as_object().unwrap().len(), 4);
    assert_eq!(doc["ok"], false);
    assert_eq!(doc["code"], "usage");
    assert_eq!(doc["refusal"], true);
    assert!(doc["error"].as_str().unwrap().contains("--no-such-flag"));
}

#[test]
fn help_under_json_is_not_a_usage_envelope() {
    let output = UserScratch::new()
        .vibe()
        .args(["--json", "--help"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = std::str::from_utf8(&output.stdout).unwrap().trim();
    assert!(!stdout.is_empty() && !stdout.starts_with('{'), "{stdout}");
}

#[test]
fn a_mistyped_flag_without_json_prints_no_usage_envelope() {
    let output = UserScratch::new()
        .vibe()
        .args(["install", "--no-such-flag"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    let stderr = std::str::from_utf8(&output.stderr).unwrap().trim();
    assert!(
        !stderr.starts_with('{') && stderr.contains("--no-such-flag"),
        "{stderr}"
    );
}
