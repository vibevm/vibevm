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
    for key in [
        "mouse",
        "slim",
        "broadcast",
        "direct_keys",
        "reduced_motion",
        "tmux_shim",
        "trusted_repos",
        "restore.allow_list",
        "restore.program",
        "grids",
    ] {
        prefs(
            &["set", &format!("vibemux.{key}"), "123", "--layer", "L1"],
            false,
        );
    }
    assert!(
        prefs(
            &[
                "set",
                "vibemux.restore.program",
                "vmx-missing-executable-92217",
                "--layer",
                "L1"
            ],
            false
        )
        .contains("PATH")
    );
    prefs(
        &["set", "vibemux.restore.program", "", "--layer", "L1"],
        true,
    );
    prefs(&["set", "vibemux.theme", "light", "--layer", "L1"], true);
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
    for (layer, file, theme) in [
        ("L2", "settings.toml", "dark"),
        ("L3", "settings.local.toml", "system"),
    ] {
        prefs(&["set", "vibemux.theme", theme, "--layer", layer], true);
        prefs(&["set", "vibemux.grids", "{}", "--layer", layer], true);
        prefs(&["set", "vibemux.mouse", "true", "--layer", layer], true);
        let raw = std::fs::read_to_string(tmp.path().join(".vibe").join(file)).unwrap();
        let parsed: toml::Table = toml::from_str(&raw).unwrap();
        let mux = &parsed["vibemux"];
        assert_eq!(mux["theme"].as_str(), Some(theme));
        assert_eq!(mux["mouse"].as_bool(), Some(true));
        assert!(mux["grids"].as_table().unwrap().is_empty());
        assert!(prefs(&["get", "vibemux.theme"], true).contains(theme));
    }
    let check = prefs(&["check"], true);
    assert!(!check.to_lowercase().contains("unknown key"), "{check}");
}
