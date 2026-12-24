#![deny(unsafe_code)]
use super::*;
use crate::commands::workspace_tui::agents_stage::settings::Settings;
use toml::{Table, Value as V};
use vibe_settings::portable::LayerFile;
pub(super) struct Preferences {
    layers: Vec<LayerFile>,
    before: Table,
    grants: BTreeSet<String>,
    delivery: Table,
}
fn values(s: &Settings) -> Table {
    let mut t = Table::new();
    t.insert(
        "keepAwake".into(),
        V::String(
            match s.awake {
                1 => "while-working",
                2 => "always",
                _ => "off",
            }
            .into(),
        ),
    );
    for (k, v) in [
        ("closeGuard", s.guard),
        ("keepDisplayOn", s.screen),
        ("copyOnSelect", s.copy_on_select),
        ("trimGutter", s.trim),
        ("rightClickPaste", s.right),
        ("middleClickPaste", s.middle),
        ("focusFollowsMouse", s.follow),
        ("cursorBlink", s.appearance.blink),
    ] {
        t.insert(k.into(), V::Boolean(v));
    }
    for (k, v) in [
        ("scrollback", s.scrollback),
        ("scrollSpeed", s.speed),
        ("terminalLimit", s.limit),
        (
            "inactiveDim",
            if s.appearance.inactive_dim { 20 } else { 0 },
        ),
    ] {
        t.insert(k.into(), V::Integer(v as i64));
    }
    t.insert(
        "hibernation".into(),
        if s.sleep == 0 {
            V::String("off".into())
        } else {
            V::Integer(s.sleep as i64)
        },
    );
    t.insert(
        "shell".into(),
        V::String(if s.shell.is_empty() {
            "default".into()
        } else {
            s.shell.clone()
        }),
    );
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
        let mut layers = vec![];
        let state = crate::commands::agents::state_dir()?;
        if !app.is_selector()
            && let Some(global) = vibe_core::settings::settings_dir()
        {
            for (name, path) in [
                ("user", global.join("settings.toml")),
                ("repository", app.root.join(".vibe/settings.toml")),
                ("local", app.root.join(".vibe/settings.local.toml")),
            ] {
                layers.push(LayerFile::open(
                    path,
                    state.join(format!("{name}.pending.toml")),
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
            projection =
                vibe_settings::agents::AgentSettings::resolve(&raw).map_err(anyhow::Error::msg)?;
        }
        let stage = &mut app.roster.pult.stage;
        stage.slots = projection.presets;
        stage.pocket = vibe_agents::transfer::KarmanStore::new(projection.ring_capacity);
        let s = &mut stage.settings;
        s.grants = projection.osc52_allow_providers;
        s.settle = projection.settle_ms;
        s.threshold = projection.large_text_threshold_bytes;
        s.ring = projection.ring_capacity;
        s.policy = projection.osc52_policy as usize;
        s.click = projection.click_mode as usize;
        let t = LayerFile::resolve(&layers.iter().collect::<Vec<_>>());
        for (k, v) in [
            ("closeGuard", &mut s.guard),
            ("copyOnSelect", &mut s.copy_on_select),
            ("trimGutter", &mut s.trim),
            ("rightClickPaste", &mut s.right),
            ("middleClickPaste", &mut s.middle),
            ("focusFollowsMouse", &mut s.follow),
            ("cursorBlink", &mut s.appearance.blink),
        ] {
            if let Some(b) = t[k].as_bool() {
                *v = b;
            }
        }
        for (k, v) in [
            ("scrollback", &mut s.scrollback),
            ("scrollSpeed", &mut s.speed),
            ("terminalLimit", &mut s.limit),
            ("hibernation", &mut s.sleep),
        ] {
            if let Some(n) = t[k].as_integer() {
                *v = n as usize;
            }
        }
        s.shell = t["shell"].as_str().unwrap_or_default().into();
        s.awake = awake(t.get("keepAwake"));
        s.screen = t.get("keepDisplayOn").and_then(V::as_bool).unwrap_or(false);
        s.appearance.inactive_dim = t["inactiveDim"].as_integer() != Some(0);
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
            for (k, v) in &current {
                if self.before.get(k) != Some(v) {
                    layer.set(k, v.clone())?;
                }
            }
        }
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
            V::Table(Table::from_iter([(
                "click_mode".into(),
                V::String(["menu", "open", "none"][s.click.min(2)].into()),
            )])),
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
        Some("always") => 2,
        Some("while-working") => 1,
        _ => usize::from(v.and_then(V::as_bool) == Some(true)),
    }
}

#[test]
fn power_survives_layer_reopen() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let open = || {
        LayerFile::open(
            dir.path().join("settings.toml"),
            dir.path().join("pending.toml"),
        )
    };
    let mut settings = Settings::default();
    let mut prefs = Preferences {
        layers: vec![open()?],
        before: values(&settings),
        grants: settings.grants.clone(),
        delivery: delivery(&settings),
    };
    settings.awake = 2;
    settings.screen = true;
    prefs.save(&settings)?;
    drop(prefs);
    let table = LayerFile::resolve(&[&open()?]);
    assert_eq!(table["keepAwake"].as_str(), Some("always"));
    assert_eq!(awake(table.get("keepAwake")), 2);
    assert_eq!(table["keepDisplayOn"].as_bool(), Some(true));
    Ok(())
}

#[test]
fn power_roundtrip() {
    for i in 0..3 {
        let mut settings = Settings::default();
        settings.awake = i;
        settings.screen = true;
        let t = values(&settings);
        assert_eq!(awake(t.get("keepAwake")), i);
        assert_eq!(t["keepDisplayOn"].as_bool(), Some(true));
    }
    for b in [true, false] {
        assert_eq!(awake(Some(&V::Boolean(b))), usize::from(b));
    }
}
