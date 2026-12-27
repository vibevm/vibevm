#![deny(unsafe_code)]
use crate::commands::workspace_tui::agents_stage::settings::Settings;
use std::path::Path;
use vibe_settings::{agents::AgentSettings, loader};

// A bad optional preference must not prevent a normal Claude launch.
pub(super) fn apply(root: &Path, args: &mut Vec<String>) {
    if let Some(user) = vibe_core::settings::settings_toml_path() {
        apply_at(&user, root, args);
    }
}

fn apply_at(user: &Path, root: &Path, args: &mut Vec<String>) {
    let Ok(raw) = loader::load_all(
        user,
        &root.join(".vibe/settings.toml"),
        &root.join(".vibe/settings.local.toml"),
    ) else {
        return;
    };
    let Ok(resolved) = AgentSettings::resolve(&raw) else {
        return;
    };
    let mut settings = Settings::default();
    if settings.load_terminal(&raw, &resolved).is_err() {
        return;
    }
    let light = match resolved.values.get("theme").and_then(|v| v.as_str()) {
        Some("light") => true,
        Some("system") => std::env::var("COLORFGBG")
            .ok()
            .and_then(|v| v.rsplit(';').next()?.parse::<u8>().ok())
            .is_some_and(|bg| matches!(bg, 7 | 9..=15)),
        _ => false,
    };
    if let Some(overlay) = settings.claude_theme_overlay(light) {
        args.extend(["--settings".into(), overlay.to_string()]);
    }
}

#[test]
fn claude_launch_theme_sync_is_opt_in() {
    use crate::{
        cli::{AgentModeArg, PrefsArgs, PrefsSetArgs, PrefsSubcommand},
        commands::prefs,
        output::Context,
    };
    use std::{env, process::Command};
    const CHILD: &str = "VIBE_THEME_SYNC_CHILD";
    let thread = std::thread::current();
    let name = thread.name().unwrap();
    if env::var(CHILD).as_deref() != Ok(name) {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let out = Command::new(env::current_exe().unwrap())
            .args(["--exact", name, "--nocapture"])
            .current_dir(home)
            .env(CHILD, name)
            .env("COLORFGBG", "0;15")
            .env("HOME", home)
            .env("USERPROFILE", home)
            .env("VIBE_SETTINGS", home.join("settings"))
            .env("VIBE_NO_DEFAULT_REGISTRY", "1")
            .env_remove("VIBE_AGENT_SESSION")
            .env_remove("VIBE_AGENT_TOKEN")
            .env_remove("VIBE_BOT_ID")
            .output()
            .unwrap();
        assert!(
            out.status.success() && String::from_utf8_lossy(&out.stdout).contains("1 passed"),
            "{out:?}"
        );
        return;
    }
    let root = env::current_dir().unwrap();
    let ctx = Context::from_flags(true, false, None, false, AgentModeArg::Auto);
    let save = |key: &str, value: &str| {
        let args = PrefsSetArgs {
            key: format!("agents.{key}"),
            value: value.into(),
            layer: None,
            path: root.clone(),
        };
        prefs::run(
            &ctx,
            PrefsArgs {
                command: Some(PrefsSubcommand::Set(args)),
            },
            true,
        )
        .unwrap();
    };
    // SET-TERMINAL-CLAUDE-CODE-THEME-SYNC
    for (enabled, theme) in [
        (true, "system"),
        (true, "light"),
        (true, "dark"),
        (false, "dark"),
    ] {
        save("theme", theme);
        save("terminal.claude_code_theme_sync", &enabled.to_string());
        let mut args = vec!["--verbose".into()];
        apply(&root, &mut args);
        assert_eq!(args[0], "--verbose");
        if enabled {
            assert_eq!(args[1], "--settings");
            let theme = if theme == "system" { "light" } else { theme };
            assert_eq!(args[2], serde_json::json!({"theme":theme}).to_string());
        } else {
            assert_eq!(args.len(), 1);
        }
    }
}
