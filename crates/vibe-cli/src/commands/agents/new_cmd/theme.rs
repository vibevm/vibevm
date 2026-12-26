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
    let light = resolved.values.get("theme").and_then(|v| v.as_str()) == Some("light");
    if let Some(overlay) = settings.claude_theme_overlay(light) {
        args.extend(["--settings".into(), overlay.to_string()]);
    }
}

#[test]
fn claude_launch_theme_sync_is_opt_in() {
    let dir = tempfile::tempdir().unwrap();
    let user = dir.path().join("settings.toml");
    for (enabled, theme) in [(false, "light"), (true, "light"), (true, "dark")] {
        std::fs::write(
            &user,
            format!("[agents]\ntheme='{theme}'\nterminal.claude_code_theme_sync={enabled}"),
        )
        .unwrap();
        let mut args = vec!["--verbose".into()];
        apply_at(&user, dir.path(), &mut args);
        assert_eq!(args[0], "--verbose");
        if enabled {
            assert_eq!(args[1], "--settings");
            assert_eq!(args[2], serde_json::json!({"theme":theme}).to_string());
        } else {
            assert_eq!(args.len(), 1);
        }
    }
}
