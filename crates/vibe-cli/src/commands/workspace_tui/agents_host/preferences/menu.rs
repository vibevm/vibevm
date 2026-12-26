#![deny(unsafe_code)]
use super::*;

pub(super) fn values(s: &Settings) -> Table {
    let mut t = Table::new();
    for (key, hidden) in [("newMenuOrder", false), ("newMenuHidden", true)] {
        let ids = s
            .launch
            .iter()
            .filter(|(_, on)| !hidden || !on)
            .map(|(id, _)| V::String(id.clone()))
            .collect();
        t.insert(key.into(), V::Array(ids));
    }
    t
}
pub(super) fn load(
    s: &mut Settings,
    raw: &vibe_settings::loader::LayeredRaw,
    layers: &[LayerFile],
) {
    if let Ok(projection) = vibe_settings::agents::AgentSettings::resolve(raw) {
        let prefs = projection.preferences;
        s.teams_mode = Settings::TEAMS
            .iter()
            .position(|v| *v == prefs.agent_teams_mode)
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
    } else if let Some(legacy) = raw.l1.get("agents_native").and_then(|n| n.get("launch")) {
        s.launch = legacy.clone().try_into().unwrap_or_default();
    }
    s.normalize();
    if present("newMenuHidden") {
        let hidden: BTreeSet<_> = ids("newMenuHidden").collect();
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
        raw["agents"]["newMenuHidden"][0].as_str(),
        Some(Tier1Agent::ALL[1].slug())
    );
    assert_eq!(raw["agents_native"]["launch"].as_array().unwrap().len(), 1);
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
