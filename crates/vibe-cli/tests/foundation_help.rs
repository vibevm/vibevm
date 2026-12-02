specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-086#INIT-WITH-SKILL-PROSE");

use serde_json::Value;
use vibe_test_support::UserScratch;

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-086#INIT-WITH-SKILL-PROSE")]
fn foundation_help_skill_selector() {
    const INSTALL: &str = "vibe mcp install --what both";
    let user = UserScratch::new();
    let project = tempfile::tempdir().unwrap();
    user.init_project(project.path());

    let run = |args: &[&str]| {
        user.vibe()
            .current_dir(project.path())
            .env("LC_ALL", "C")
            .args(args)
            .assert()
            .success()
    };
    let help = run(&["--help"]);
    let help = std::str::from_utf8(&help.get_output().stdout).unwrap();
    assert!(help.contains(INSTALL), "{help}");
    assert!(!help.contains("--with-skill"), "{help}");

    let install = run(&["mcp", "install", "--help"]);
    let install = std::str::from_utf8(&install.get_output().stdout).unwrap();
    let mut selector = install
        .lines()
        .skip_while(|line| !line.trim_start().starts_with("--what "))
        .take_while(|line| !line.trim().is_empty());
    assert!(selector.any(|line| line.contains("both")), "{install}");

    let config = run(&["--json", "show", "config"]);
    let config: Value = serde_json::from_slice(&config.get_output().stdout).unwrap();
    let description = config["invoked_by_resolution"]["description"]
        .as_str()
        .unwrap();
    assert!(description.contains(INSTALL), "{description}");
    assert!(!description.contains("--with-skill"), "{description}");
}
