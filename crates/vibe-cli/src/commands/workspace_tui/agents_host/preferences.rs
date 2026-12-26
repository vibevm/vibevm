#![deny(unsafe_code)]
use super::*;
mod menu;
use crate::commands::workspace_tui::agents_stage::settings::Settings;
use toml::{Table, Value as V};
use vibe_settings::portable::LayerFile;
pub(in super::super) struct Preferences {
    layers: Vec<LayerFile>,
    before: Table,
    grants: BTreeSet<String>,
    delivery: Table,
    registered: Table,
    unc: String,
}
mod migration;
use migration::registered;
fn values(s: &Settings) -> Table {
    let mut t = menu::values(s);
    let power = ["off", "auto", "on"].get(s.awake).unwrap_or(&"off");
    t.insert("keep_awake".into(), V::String((*power).into()));
    for (k, v) in [
        ("bell", s.bell),
        ("wrap", s.wrap),
        ("closeGuard", s.guard),
        ("keep_display_on", s.screen),
        ("copyOnSelect", s.copy_on_select),
        ("trimGutter", s.trim),
        ("rightClickPaste", s.right),
        ("middleClickPaste", s.middle),
        ("focusFollowsMouse", s.follow),
        ("cursorBlink", s.appearance.blink),
        ("boldBright", s.appearance.bright.unwrap_or(true)),
    ] {
        t.insert(k.into(), V::Boolean(v));
    }
    for (k, v) in [("scrollback", s.scrollback), ("terminalLimit", s.limit)] {
        t.insert(k.into(), V::Integer(v as i64));
    }
    t.insert("scrollSpeed".into(), V::Float(s.speed));
    t.insert(
        "inactiveDim".into(),
        V::Float(if s.appearance.inactive_dim { 0.9 } else { 1.0 }),
    );
    t.insert("shell".into(), V::String(s.shell.clone()));
    t.insert(
        "cursorStyle".into(),
        V::String(
            match s.appearance.cursor {
                3 | 4 => "underline",
                5 | 6 => "bar",
                _ => "block",
            }
            .into(),
        ),
    );
    t
}
impl Preferences {
    pub fn open(app: &mut WorkspaceApp) -> Result<Self> {
        let state = crate::commands::agents::state_dir()?;
        let global = vibe_core::settings::settings_dir();
        let selector = app.is_selector();
        Self::open_stage(
            &mut app.roster.pult.stage,
            &app.root,
            selector,
            global.as_deref(),
            &state,
        )
    }
    pub(in super::super) fn open_stage(
        stage: &mut crate::commands::workspace_tui::agents_stage::Stage,
        root: &std::path::Path,
        selector: bool,
        global: Option<&std::path::Path>,
        state: &std::path::Path,
    ) -> Result<Self> {
        let mut layers = vec![];
        if !selector && let Some(global) = global {
            Settings::migrate(&global.join("settings.toml"), state)?;
            use vibe_settings::loader::Layer;
            for (name, path, level) in [
                ("user", global.join("settings.toml"), Layer::L1),
                ("repository", root.join(".vibe/settings.toml"), Layer::L2),
                ("local", root.join(".vibe/settings.local.toml"), Layer::L3),
            ] {
                layers.push(LayerFile::open_at(
                    path,
                    state.join(format!("{name}.pending.toml")),
                    level,
                )?);
            }
        }
        let mut projection = vibe_settings::agents::AgentSettings::default();
        if layers.len() == 3 {
            let raw = vibe_settings::loader::load_all(
                &layers[0].status().path,
                &layers[1].status().path,
                &layers[2].status().path,
            )?;
            if let Some(value) = [&raw.l3, &raw.l2, &raw.l1]
                .into_iter()
                .find_map(|layer| layer.get("agents")?.get("middleClickPaste")?.as_bool())
            {
                stage.settings.middle = value;
            }
            menu::load(&mut stage.settings, &raw, &layers);
            projection =
                vibe_settings::agents::AgentSettings::resolve(&raw).map_err(anyhow::Error::msg)?;
            stage.settings.load_terminal(&raw, &projection)?;
            stage.settings.unc_hosts = projection.preferences.links.unc_hosts.join(", ");
        }
        stage.slots = projection.presets;
        stage.pocket = vibe_agents::transfer::KarmanStore::new(projection.ring_capacity);
        let s = &mut stage.settings;
        s.grants = projection.osc52_allow_providers;
        s.settle = projection.settle_ms;
        s.threshold = projection.large_text_threshold_bytes;
        s.ring = projection.ring_capacity;
        s.policy = projection.osc52_policy as usize;
        s.click = projection.click_mode as usize;
        s.load_link_preview = projection.load_link_preview;
        let t = LayerFile::resolve(&layers.iter().collect::<Vec<_>>());
        for (k, v) in [
            ("bell", &mut s.bell),
            ("wrap", &mut s.wrap),
            ("closeGuard", &mut s.guard),
            ("copyOnSelect", &mut s.copy_on_select),
            ("trimGutter", &mut s.trim),
            ("rightClickPaste", &mut s.right),
            ("focusFollowsMouse", &mut s.follow),
            ("cursorBlink", &mut s.appearance.blink),
        ] {
            if let Some(b) = t[k].as_bool() {
                *v = b;
            }
        }
        let w = &projection.preferences.workspaces;
        s.sleep_minutes = w.sleep_minutes as usize;
        s.sleep = if w.sleep { s.sleep_minutes } else { 0 };
        s.launch_host = projection.preferences.hosts.default_host.clone();
        for (k, v) in [
            ("scrollback", &mut s.scrollback),
            ("terminalLimit", &mut s.limit),
        ] {
            if let Some(n) = t[k].as_integer() {
                *v = n as usize;
            }
        }
        s.shell = t["shell"].as_str().unwrap_or_default().into();
        s.awake = awake(t.get("keep_awake"));
        s.screen = t
            .get("keep_display_on")
            .and_then(V::as_bool)
            .unwrap_or(false);
        s.appearance.bright = t["boldBright"].as_bool();
        let decimal = |v: &V| v.as_float().or_else(|| v.as_integer().map(|n| n as f64));
        s.speed = decimal(&t["scrollSpeed"])
            .filter(|n| (0.5..=3.0).contains(n))
            .unwrap_or(1.15);
        s.appearance.inactive_dim = decimal(&t["inactiveDim"]).unwrap_or(0.9) < 1.0;
        s.appearance.cursor = match t["cursorStyle"].as_str() {
            Some("bar") => 6,
            Some("underline") => 4,
            _ => 2,
        };
        Ok(Self {
            layers,
            before: values(s),
            grants: s.grants.clone(),
            delivery: delivery(s),
            registered: registered(s),
            unc: s.unc_hosts.clone(),
        })
    }
    pub fn save(&mut self, s: &Settings) -> Result<()> {
        if s.grants != self.grants
            && let Some(local) = self.layers.get_mut(2)
        {
            local.set(
                "osc52_allow_providers",
                V::Array(s.grants.iter().cloned().map(V::String).collect()),
            )?;
            self.grants.clone_from(&s.grants);
        }
        let current = values(s);
        let next = delivery(s);
        if let Some(layer) = self.layers.first_mut() {
            for (key, value) in &next {
                if self.delivery.get(key) != Some(value) {
                    let mut merged = value.clone();
                    if let Some(new) = merged.as_table_mut() {
                        let raw = vibe_settings::loader::load_layer(&layer.status().path)?;
                        if let Some(prev) = raw
                            .get("agents")
                            .and_then(|v| v.get(key))
                            .and_then(V::as_table)
                        {
                            for (k, v) in prev {
                                if !new.contains_key(k) {
                                    new.insert(k.clone(), v.clone());
                                }
                            }
                        }
                    }
                    layer.set(key, merged)?;
                }
            }
        }
        self.delivery = next;
        if let Some(layer) = self.layers.first_mut() {
            // Migrate both halves together, even on a reorder-only legacy edit.
            let menu_changed = ["newMenuOrder", "newMenuHidden"]
                .iter()
                .any(|key| current.get(*key) != self.before.get(*key));
            for (k, v) in &current {
                if self.before.get(k) != Some(v)
                    || (menu_changed && matches!(k.as_str(), "newMenuOrder" | "newMenuHidden"))
                {
                    layer.set(k, v.clone())?;
                }
            }
        }
        if let Some(layer) = self.layers.first()
            && self.unc != s.unc_hosts
        {
            use vibe_settings::agents::{Writer, save_setting};
            use vibe_settings::loader::Layer::L1;
            let path = &layer.status().path;
            let names = s
                .unc_hosts
                .split(',')
                .map(str::trim)
                .filter(|x| !x.is_empty());
            let hosts = V::Array(names.map(|x| V::String(x.to_ascii_lowercase())).collect());
            let key = "agents.links.unc_hosts";
            save_setting(path, L1, Writer::InteractiveTui, key, hosts)?;
            self.unc = s.unc_hosts.clone();
        }
        let next = registered(s);
        if let Some(layer) = self.layers.first() {
            for (key, value) in &next {
                if self.registered.get(key) != Some(value) {
                    vibe_settings::agents::save_setting(
                        &layer.status().path,
                        vibe_settings::loader::Layer::L1,
                        vibe_settings::agents::Writer::InteractiveTui,
                        key,
                        value.clone(),
                    )?;
                }
            }
        }
        self.registered = next;
        self.before = current;
        Ok(())
    }
    pub fn messages(&self) -> Vec<String> {
        self.layers
            .iter()
            .flat_map(|l| l.status().messages())
            .collect()
    }
}

fn delivery(s: &Settings) -> Table {
    Table::from_iter([
        (
            "osc52_policy".into(),
            V::String(["ask", "allow", "deny"][s.policy.min(2)].into()),
        ),
        (
            "delivery".into(),
            V::Table(Table::from_iter([(
                "large_text_threshold_bytes".into(),
                V::Integer(s.threshold as i64),
            )])),
        ),
        (
            "links".into(),
            V::Table(Table::from_iter([
                (
                    "click_mode".into(),
                    V::String(["actions", "open", "none"][s.click.min(2)].into()),
                ),
                ("load_preview".into(), V::Boolean(s.load_link_preview)),
            ])),
        ),
        (
            "karman".into(),
            V::Table(Table::from_iter([(
                "ring_capacity".into(),
                V::Integer(s.ring as i64),
            )])),
        ),
    ])
}

fn awake(v: Option<&V>) -> usize {
    match v.and_then(V::as_str) {
        Some("on") => 2,
        Some("auto") => 1,
        _ => usize::from(v.and_then(V::as_bool) == Some(true)),
    }
}

pub(super) fn to_wire_preset(
    p: &vibe_settings::agents::Preset,
) -> vibe_agents::transfer::presets::Preset {
    use vibe_agents::transfer::presets as w;
    use vibe_settings::agents as s;
    w::Preset {
        slot: w::slot_key(p.slot).unwrap_or(p.slot),
        id: p.id.clone(),
        label: p.label.clone(),
        text: p.text.clone(),
        kind: match p.kind {
            s::Kind::ShellCommand => w::Kind::ShellCommand,
            s::Kind::AgentPrompt => w::Kind::AgentPrompt,
        },
        scope: match &p.scope {
            s::PresetScope::Global => w::Scope::Global,
            s::PresetScope::Project {
                repo_id,
                folder_name,
            } => w::Scope::Project {
                repo_id: repo_id.clone(),
                folder_name: folder_name.clone(),
            },
        },
        enter: p.enter(),
        origin: match p.origin {
            s::Origin::User => w::Origin::User,
            s::Origin::Project => w::Origin::Project,
        },
    }
}

pub(super) fn from_wire_preset(
    p: vibe_agents::transfer::presets::Preset,
) -> vibe_settings::agents::Preset {
    use vibe_agents::transfer::presets as w;
    use vibe_settings::agents as s;
    s::Preset {
        slot: p.slot,
        id: p.id,
        label: p.label,
        kind: match p.kind {
            w::Kind::ShellCommand => s::Kind::ShellCommand,
            w::Kind::AgentPrompt => s::Kind::AgentPrompt,
        },
        text: p.text,
        scope: match p.scope {
            w::Scope::Global => s::PresetScope::Global,
            w::Scope::Project {
                repo_id,
                folder_name,
            } => s::PresetScope::Project {
                repo_id,
                folder_name,
            },
        },
        enter: Some(p.enter),
        origin: match p.origin {
            w::Origin::User => s::Origin::User,
            w::Origin::Project => s::Origin::Project,
        },
    }
}

#[test]
fn power_survives_layer_reopen() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let open = || {
        LayerFile::open_at(
            dir.path().join("settings.toml"),
            dir.path().join("pending.toml"),
            vibe_settings::loader::Layer::L1,
        )
    };
    let mut settings = Settings::default();
    let mut prefs = Preferences {
        layers: vec![open()?],
        before: values(&settings),
        grants: settings.grants.clone(),
        delivery: delivery(&settings),
        registered: registered(&settings),
        unc: settings.unc_hosts.clone(),
    };
    settings.awake = 2;
    settings.screen = true;
    prefs.save(&settings)?;
    drop(prefs);
    let table = LayerFile::resolve(&[&open()?]);
    assert_eq!(table["keep_awake"].as_str(), Some("on"));
    assert_eq!(awake(table.get("keep_awake")), 2);
    assert_eq!(table["keep_display_on"].as_bool(), Some(true));
    Ok(())
}

#[test]
fn power_roundtrip() {
    for i in 0..3 {
        let mut settings = Settings::default();
        settings.awake = i;
        settings.screen = true;
        let t = values(&settings);
        assert_eq!(awake(t.get("keep_awake")), i);
        assert_eq!(t["keep_display_on"].as_bool(), Some(true));
    }
    for b in [true, false] {
        assert_eq!(awake(Some(&V::Boolean(b))), usize::from(b));
    }
}

#[test]
fn preset_wire_roundtrip() -> Result<()> {
    let wire = vibe_agents::transfer::presets::Preset {
        slot: 'й',
        id: "check".into(),
        label: "Verify".into(),
        text: "cargo check".into(),
        kind: vibe_agents::transfer::presets::Kind::AgentPrompt,
        scope: vibe_agents::transfer::presets::Scope::Global,
        enter: true,
        origin: vibe_agents::transfer::presets::Origin::User,
    };
    let local = from_wire_preset(wire.clone());
    assert_eq!(to_wire_preset(&local), wire);
    Ok(())
}

#[test]
fn load_link_preview_saves_under_links_and_survives_reopen() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let global = dir.path().join("global");
    let repo = dir.path().join("repo");
    let state = dir.path().join("state");
    std::fs::create_dir_all(&global)?;
    std::fs::create_dir_all(repo.join(".vibe"))?;
    std::fs::create_dir_all(&state)?;

    let mut stage = crate::commands::workspace_tui::agents_stage::Stage::default();
    let mut prefs = Preferences::open_stage(&mut stage, &repo, false, Some(&global), &state)?;
    assert!(stage.settings.load_link_preview);

    stage.settings.load_link_preview = false;
    prefs.save(&stage.settings)?;
    drop(prefs);

    let raw = vibe_settings::loader::load_layer(&global.join("settings.toml"))?;
    assert_eq!(
        raw.get("agents")
            .and_then(|a| a.get("links"))
            .and_then(|l| l.get("load_preview"))
            .and_then(V::as_bool),
        Some(false)
    );
    assert_eq!(
        raw.get("agents")
            .and_then(|a| a.get("links"))
            .and_then(|l| l.get("click_mode"))
            .and_then(V::as_str),
        Some("actions")
    );

    let mut reopened = crate::commands::workspace_tui::agents_stage::Stage::default();
    assert!(reopened.settings.load_link_preview);
    let _prefs = Preferences::open_stage(&mut reopened, &repo, false, Some(&global), &state)?;
    assert!(!reopened.settings.load_link_preview);
    Ok(())
}

#[test]
fn native_settings_screen_restart() -> Result<()> {
    use super::super::settings_screen::{activate, handle};
    use ratatui_crossterm::crossterm::event::{Event, KeyCode as K, KeyEvent, KeyModifiers};
    super::apply::tests::isolated("native_settings_screen_restart", |home| {
        let open = || -> Result<_> {
            let mut app = WorkspaceApp::new(Screen::Settings, None, home.join("p"), None, false);
            let host = Host::connect(&mut app, true)?;
            activate(&mut app)?;
            Ok((app, host))
        };
        let press = |app: &mut WorkspaceApp, k| {
            handle(&Event::Key(KeyEvent::new(k, KeyModifiers::NONE)), app)
        };
        let drain = |app: &mut WorkspaceApp, host: &mut Host| {
            assert!(matches!(
                app.roster.pult.stage.requests.front(),
                Some(Request::SaveSettings)
            ));
            assert!(host.drain(app));
        };
        let (mut app, mut host) = open()?;
        let s = &mut app.roster.pult.stage.settings;
        s.grants.insert("claude".into());
        s.bell = false;
        s.wrap = false;
        s.history = false;
        s.appearance.bright = Some(false);
        s.unc_hosts = "files".into();
        s.launch[0].1 = false;
        s.args = "-l".into();
        s.separators = ";".into();
        s.windows = "cmd.exe".into();
        s.powershell = "pwsh.exe".into();
        let expected = registered(s);
        host.prefs.save(s)?;
        activate(&mut app)?;
        for page in ["power", "delivery"] {
            assert!(
                app.settings
                    .as_mut()
                    .unwrap()
                    .select_search_target(&format!("vibe.prefs.agents.{page}"), None)
            );
            let _ = press(&mut app, K::Right)?;
            let _ = press(&mut app, K::F(2))?;
            drain(&mut app, &mut host);
        }
        drop((host, app));
        let (mut app, mut host) = open()?;
        let s = &app.roster.pult.stage.settings;
        assert_eq!((s.awake, s.threshold), (1, 65536));
        assert_eq!(registered(s), expected);
        assert_eq!(s.unc_hosts, "files");
        let raw = vibe_settings::loader::load_layer(&host.prefs.layers[0].status().path)?;
        assert_eq!(
            raw["agents"]["links"]["unc_hosts"][0].as_str(),
            Some("files")
        );
        assert!(!raw.contains_key("agents_native"));
        assert_eq!(s.appearance.bright, Some(false));
        assert!(s.grants.contains("claude"));
        assert!(
            app.settings
                .as_mut()
                .unwrap()
                .select_search_target("vibe.prefs.agents.delivery", None)
        );
        for k in [K::End, K::Enter, K::Tab, K::Enter] {
            let _ = press(&mut app, k)?;
        }
        drain(&mut app, &mut host);
        drop((host, app));
        assert!(open()?.0.roster.pult.stage.settings.grants.is_empty());
        Ok(())
    })
}

#[cfg(test)]
mod shell_effects;

#[cfg(test)]
mod migration_tests;
