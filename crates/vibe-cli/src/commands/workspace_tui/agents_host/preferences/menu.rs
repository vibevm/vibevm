#![deny(unsafe_code)]
use super::*;

pub(super) fn order(s: &Settings) -> V {
    V::Array(
        s.launch
            .iter()
            .map(|(id, _)| V::String(id.clone()))
            .collect(),
    )
}
pub(super) fn disabled(s: &Settings) -> V {
    V::Array(
        s.launch
            .iter()
            .filter(|(_, on)| !on)
            .map(|(id, _)| V::String(id.clone()))
            .collect(),
    )
}
pub(super) fn load(
    s: &mut Settings,
    raw: &vibe_settings::loader::LayeredRaw,
    layers: &[LayerFile],
) {
    if let Ok(projection) = vibe_settings::agents::AgentSettings::resolve(raw) {
        let prefs = projection.preferences;
        let mode = match prefs.agent_teams_mode.as_str() {
            "native-panes" => "native-panes-shim",
            mode => mode,
        };
        s.teams_mode = Settings::TEAMS
            .iter()
            .position(|v| *v == mode)
            .unwrap_or_default();
        s.notifications = prefs.attention.enabled;
        s.outside_set = Settings::OUTSIDE
            .iter()
            .position(|v| *v == prefs.attention.call_outside_set)
            .unwrap_or_default();
    }
    let present = |key: &str| {
        [&raw.l1, &raw.l2, &raw.l3]
            .iter()
            .any(|t| t.get("agents").and_then(|a| a.get(key)).is_some())
            || layers
                .iter()
                .any(|l| l.status().pending_keys.iter().any(|k| k == key))
    };
    let t = LayerFile::resolve(&layers.iter().collect::<Vec<_>>());
    let ids = |key: &str| {
        t[key]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(V::as_str)
            .take(128)
    };
    if present("newMenuOrder") {
        s.launch = ids("newMenuOrder")
            .map(|id| (id.to_owned(), true))
            .collect();
    }
    s.normalize();
    if let Some(ids) = raw
        .l1
        .get("agents")
        .and_then(|a| a.get("per_agent_availability"))
        .and_then(V::as_array)
    {
        let hidden: BTreeSet<_> = ids.iter().filter_map(V::as_str).collect();
        for (id, on) in &mut s.launch {
            *on = id == "shell" || !hidden.contains(id.as_str());
        }
    }
}
#[test]
fn portable_launch_menu_reorders_and_hides_after_restart() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let path = root.join("settings.toml");
    std::fs::write(&path, "[agents_native]\nlaunch=[['shell',true]]\n")?;
    let mut stage = crate::commands::workspace_tui::agents_stage::Stage::default();
    let mut prefs = Preferences::open_stage(&mut stage, root, false, Some(root), root)?;
    assert_eq!(stage.settings.launch[0].0, "shell");
    stage.settings.launch.swap(1, 3);
    stage.settings.launch[2].1 = false;
    prefs.save(&stage.settings)?;
    let raw = vibe_settings::loader::load_layer(&path)?;
    assert_eq!(
        raw["agents"]["newMenuOrder"][1].as_str(),
        Some(Tier1Agent::ALL[2].slug())
    );
    assert_eq!(
        raw["agents"]["per_agent_availability"][0].as_str(),
        Some(Tier1Agent::ALL[1].slug())
    );
    assert!(!raw.contains_key("agents_native"));
    let mut fresh = crate::commands::workspace_tui::agents_stage::Stage::default();
    Preferences::open_stage(&mut fresh, root, false, Some(root), root)?;
    let providers = fresh.settings.providers();
    assert_eq!(providers[0], 2);
    assert!(!providers.contains(&1));
    Ok(())
}

#[test]
fn launch_and_attention_reload_from_canonical_keys() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    std::fs::write(
        root.join("settings.toml"),
        "[agents]\nagent_teams_mode=\"in-process\"\n[agents.attention]\nenabled=false\ncall_outside_set=\"never\"\n",
    )?;
    let mut stage = crate::commands::workspace_tui::agents_stage::Stage::default();
    Preferences::open_stage(&mut stage, root, false, Some(root), root)?;
    assert_eq!(stage.settings.teams_mode, 1);
    assert!(!stage.settings.notifications);
    assert_eq!(stage.settings.outside_set, 1);
    Ok(())
}

#[test]
fn native_teams_alias_and_canonical_value_select_the_same_radio() -> Result<()> {
    for value in ["native-panes", "native-panes-shim"] {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path();
        std::fs::write(
            root.join("settings.toml"),
            format!("agents.agent_teams_mode='{value}'"),
        )?;
        let mut stage = crate::commands::workspace_tui::agents_stage::Stage::default();
        Preferences::open_stage(&mut stage, root, false, Some(root), root)?;
        assert_eq!(
            Settings::TEAMS[stage.settings.teams_mode],
            "native-panes-shim"
        );
    }
    Ok(())
}

#[test]
fn opacity_empty_shell_and_fractional_speed_roundtrip() -> Result<()> {
    use crate::commands::workspace_tui::agents_stage::Stage;
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let path = root.join("settings.toml");
    std::fs::write(
        &path,
        "[agents]\nshell='/bin/sh'\nscrollSpeed=2\ninactiveDim=0.0\n",
    )?;
    let mut stage = Stage::default();
    let mut prefs = Preferences::open_stage(&mut stage, root, false, Some(root), root)?;
    assert!(stage.settings.appearance.inactive_dim);
    assert_eq!(stage.settings.speed, 2.0);
    stage.settings.shell.clear();
    for (dim, speed) in [(false, 1.15), (true, 1.35)] {
        stage.settings.appearance.inactive_dim = dim;
        stage.settings.speed = speed;
        prefs.save(&stage.settings)?;
        let raw = vibe_settings::loader::load_layer(&path)?;
        assert_eq!(
            raw["agents"]["inactiveDim"].as_float(),
            Some(if dim { 0.9 } else { 1.0 })
        );
        assert_eq!(raw["agents"]["shell"].as_str(), Some(""));
        let mut fresh = Stage::default();
        Preferences::open_stage(&mut fresh, root, false, Some(root), root)?;
        assert_eq!(fresh.settings.speed, speed);
        assert_eq!(fresh.settings.appearance.inactive_dim, dim);
    }
    for expected in [2.0, 3.0, 0.5, 1.0, 1.15] {
        stage.settings.cycle_speed(false);
        assert_eq!(stage.settings.speed, expected);
    }
    Ok(())
}

#[test]
fn availability_from_cli_filters_providers() {
    use crate::commands::workspace_tui::{agents_stage::Stage, prefs_effects_tests::World};
    World::run(|w| {
        let global = vibe_core::settings::settings_dir().unwrap();
        for hidden in [0, 1] {
            w.set(
                "per_agent_availability",
                format!(r#"["{}"]"#, Tier1Agent::ALL[hidden].slug()),
            );
            let mut stage = Stage::default();
            Preferences::open_stage(&mut stage, &w.0, false, Some(&global), &w.0).unwrap();
            // SET-AGENTS-PER-AGENT-AVAILABILITY
            let providers = stage.settings.providers();
            assert!(!providers.contains(&hidden));
            assert!(providers.contains(&(1 - hidden)));
        }
    });
}

#[test]
fn sleep_deadline_from_cli() {
    use crate::commands::workspace_tui::{agents_stage::Stage, prefs_effects_tests::World};
    World::run(|w| {
        let global = vibe_core::settings::settings_dir().unwrap();
        w.set("workspaces.sleep", true);
        for minutes in [2, 10] {
            w.set("workspaces.sleep_minutes", minutes);
            let mut stage = Stage::default();
            Preferences::open_stage(&mut stage, &w.0, false, Some(&global), &w.0).unwrap();
            // SET-EXPERIMENTAL-IDLE-AGENT-SLEEP-MINUTES
            assert_eq!(
                super::super::effects::due(&stage.settings, 300_000),
                minutes == 2
            );
        }
    });
}
