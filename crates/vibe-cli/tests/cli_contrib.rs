//! Contribute shortcuts are safe, read-only summaries when no terminal is attached.
use std::{fs, path::Path};

use serde_json::Value;
use vibe_test_support::UserScratch;

fn run(scratch: &UserScratch, cwd: &Path, args: &[&str]) -> Vec<u8> {
    scratch
        .vibe()
        .current_dir(cwd)
        .env("VIBE_LANG", "en")
        .args(args)
        .assert()
        .success()
        .get_output()
        .stdout
        .clone()
}

fn seed(scratch: &UserScratch, text: &str) -> std::path::PathBuf {
    let file = scratch.settings.join("tui/contrib/state.toml");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, text).unwrap();
    file
}

const STATE: &str = r#"
schema = 1
default_area_id = "release"

[[managed_packages]]
id = "alpha"
path = "/managed/alpha"
staged = true

[[managed_packages]]
id = "beta"
path = "/managed/beta"
staged = false

[[areas]]
id = "release"
name = "Release"
package_ids = ["alpha", "beta"]

[[area_publish_defaults]]
area_id = "release"
settings = { target_alias = "private-registry", replace = true }

[[package_publish_defaults]]
package_id = "alpha"
settings = { target_alias = "package-target" }

[unknown_credentials]
password = "DO_NOT_DISCLOSE"
"#;

#[test]
fn empty_workspace_summarizes_outside_a_project_without_creating_state() {
    let scratch = UserScratch::new();
    let cwd = tempfile::tempdir().unwrap();
    for verb in ["contrib", "contribute"] {
        let bytes = run(&scratch, cwd.path(), &[verb, "--json", "--offline"]);
        let data: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(data["schema"], 1);
        assert_eq!(data["managed_packages"], serde_json::json!([]));
        let areas = data["areas"].as_array().unwrap();
        assert!(areas.iter().any(|area| area["id"] == "everything"));
        assert_eq!(
            areas
                .iter()
                .filter(|area| area["is_default"] == true)
                .count(),
            1
        );
        let human = String::from_utf8(run(&scratch, cwd.path(), &[verb])).unwrap();
        assert!(human.contains("Contribute"));
        assert!(human.contains("No managed packages."));
    }
    assert!(!scratch.settings.join("tui").exists());
    assert!(!scratch.settings.join("registry.toml").exists());
    assert!(!scratch.settings.join("tg").exists());
    assert!(fs::read_dir(cwd.path()).unwrap().next().is_none());
}

#[test]
fn saved_workspace_has_consistent_json_and_human_summaries_without_writes_or_secrets() {
    let scratch = UserScratch::new();
    let cwd = tempfile::tempdir().unwrap();
    let file = seed(&scratch, STATE);
    let before = fs::read(&file).unwrap();
    let json = run(&scratch, cwd.path(), &["contrib", "--json"]);
    assert_eq!(
        json,
        run(&scratch, cwd.path(), &["contribute", "--json", "--offline"])
    );
    let data: Value = serde_json::from_slice(&json).unwrap();
    assert_eq!(data["default_area_id"], "release");
    assert_eq!(data["managed_packages"].as_array().unwrap().len(), 2);
    let areas = data["areas"].as_array().unwrap();
    let release = areas.iter().find(|area| area["id"] == "release").unwrap();
    assert_eq!(release["name"], "Release");
    assert_eq!(release["is_default"], true);
    assert_eq!(release["staged_count"], 1);
    assert_eq!(release["package_ids"], serde_json::json!(["alpha", "beta"]));
    let everything = areas
        .iter()
        .find(|area| area["id"] == "everything")
        .unwrap();
    assert_eq!(everything["package_ids"], release["package_ids"]);
    assert_eq!(everything["staged_count"], 1); // Legacy globally excluded package stays excluded.
    let human = run(&scratch, cwd.path(), &["contrib"]);
    assert_eq!(human, run(&scratch, cwd.path(), &["contribute", "--plain"]));
    let human = String::from_utf8(human).unwrap();
    assert!(human.contains("* Release (release)"));
    assert!(human.contains("Staged: 1/2"));
    assert!(human.contains("[x] alpha · /managed/alpha"));
    assert!(human.contains("[ ] beta · /managed/beta"));
    for text in [String::from_utf8(json).unwrap(), human] {
        for hidden in [
            "DO_NOT_DISCLOSE",
            "password",
            "private-registry",
            "package-target",
        ] {
            assert!(!text.contains(hidden), "unexpected field {hidden}");
        }
        assert!(!text.contains('\u{1b}'));
    }
    assert!(run(&scratch, cwd.path(), &["contrib", "--quiet"]).is_empty());
    assert_eq!(fs::read(file).unwrap(), before);
    assert!(!scratch.settings.join("registry.toml").exists());
    assert!(!scratch.settings.join("tg").exists());
    assert!(fs::read_dir(cwd.path()).unwrap().next().is_none());
}

#[test]
fn invalid_state_falls_back_without_repairing_file_and_unsafe_entries_are_filtered() {
    let scratch = UserScratch::new();
    let cwd = tempfile::tempdir().unwrap();
    let file = seed(&scratch, "not valid TOML {{{");
    let bytes = run(&scratch, cwd.path(), &["contrib", "--json"]);
    let empty: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(empty["managed_packages"], serde_json::json!([]));
    assert_eq!(fs::read_to_string(&file).unwrap(), "not valid TOML {{{");
    let unsafe_state = r#"
schema = 1
[[managed_packages]]
id = "alpha"
path = "/managed/alpha"
staged = true
[[managed_packages]]
id = "unsafe"
path = "https://example.invalid/password=DO_NOT_DISCLOSE"
staged = true
[[areas]]
id = "release"
name = "Release"
package_ids = ["alpha", "unsafe", "missing"]
"#;
    fs::write(&file, unsafe_state).unwrap();
    let bytes = run(&scratch, cwd.path(), &["contribute", "--json"]);
    let text = String::from_utf8(bytes).unwrap();
    assert!(!text.contains("DO_NOT_DISCLOSE"));
    assert!(!text.contains("unsafe"));
    let data: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(data["managed_packages"].as_array().unwrap().len(), 1);
    let release = data["areas"]
        .as_array()
        .unwrap()
        .iter()
        .find(|area| area["id"] == "release")
        .unwrap();
    assert_eq!(release["package_ids"], serde_json::json!(["alpha"]));
    assert_eq!(fs::read_to_string(file).unwrap(), unsafe_state);
}

#[test]
fn help_exposes_contribute_alias() {
    let scratch = UserScratch::new();
    let cwd = tempfile::tempdir().unwrap();
    let help = String::from_utf8(run(&scratch, cwd.path(), &["--help"])).unwrap();
    assert!(help.contains("contrib"));
    assert!(help.contains("contribute"));
    for verb in ["contrib", "contribute"] {
        let help = String::from_utf8(run(&scratch, cwd.path(), &[verb, "--help"])).unwrap();
        assert!(help.contains("managed areas and packages"));
    }
}
