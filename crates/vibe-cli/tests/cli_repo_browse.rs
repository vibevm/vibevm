//! A pipe never starts the full-screen browser, even outside a Vibe project.
use vibe_test_support::UserScratch;

#[test]
fn bare_and_shortcut_commands_list_without_a_terminal() {
    let scratch = UserScratch::new();
    let cwd = tempfile::tempdir().unwrap();
    std::fs::write(
        scratch.settings.join("registry.toml"),
        "[[registry]]\nname='fixture'\nurl='file:///fixture/local'\n",
    )
    .unwrap();
    let run = |args: &[&str]| {
        scratch
            .vibe()
            .current_dir(cwd.path())
            .args(args)
            .assert()
            .success()
            .get_output()
            .stdout
            .clone()
    };
    let expected = run(&["--json", "registry", "list"]);
    for args in [
        vec!["--json", "registry"],
        vec!["--json", "repo"],
        vec!["--json", "repo", "fixture"],
        vec!["registry", "spot", "browse", "--json"],
        vec!["registry", "spot", "browse", "fixture", "--json"],
    ] {
        assert_eq!(run(&args), expected, "{args:?}");
    }
    assert_eq!(run(&["registry"]), run(&["registry", "list"]));
    assert_eq!(
        run(&["--quiet", "registry"]),
        run(&["--quiet", "registry", "list"])
    );
    for flag in ["--json", "--quiet", "--plain"] {
        assert_eq!(run(&[flag, "tg"]), run(&[flag, "tg", "list"]));
    }
    assert!(!scratch.settings.join("tg/private/daemon.json").exists());
}
