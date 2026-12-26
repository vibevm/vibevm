#![deny(unsafe_code)]
use std::process::Command;

#[test]
fn mux_preferences_obey_schema() {
    let tmp = tempfile::tempdir().unwrap();
    let prefs = |args: &[&str], success: bool| {
        let output = Command::new(env!("CARGO_BIN_EXE_vibe"))
            .current_dir(tmp.path())
            .env("VIBE_SETTINGS", tmp.path().join("user"))
            .arg("prefs")
            .args(args)
            .output()
            .unwrap();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(output.status.success(), success, "{args:?}: {text}");
        text
    };
    prefs(&["set", "vibemux.theme", "light"], true);
    for key in ["theme", "leader", "ribbon_mode", "dock_visibility"] {
        prefs(&["set", &format!("vibemux.{key}"), "neon"], false);
    }
    for layer in ["L2", "L3"] {
        for (key, value) in [
            ("trusted_repos", "[]"),
            ("restore.program", "sh"),
            ("restore.allow_list", "[]"),
            ("tmux_shim", "false"),
        ] {
            prefs(
                &["set", &format!("vibemux.{key}"), value, "--layer", layer],
                false,
            );
        }
    }
    assert!(prefs(&["get", "vibemux.theme"], true).contains("light"));
    prefs(&["set", "agents.launch.show", "all", "--layer", "L1"], true);
    assert!(prefs(&["get", "agents.launch.show"], true).contains("all"));
    let check = prefs(&["check"], true);
    assert!(!check.to_lowercase().contains("unknown key"), "{check}");
}
