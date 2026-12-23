#![deny(unsafe_code)]
use super::*;
use crate::commands::workspace_tui::agents_stage::settings::Settings;
use toml::{Table, Value as V};
use vibe_settings::portable::LayerFile;
pub(super) struct Preferences {
    layers: Vec<LayerFile>,
    before: Table,
}
fn values(s: &Settings) -> Table {
    let mut t = Table::new();
    for (k, v) in [
        ("closeGuard", s.guard),
        ("keepAwake", s.awake != 0),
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
        let s = &mut app.roster.pult.stage.settings;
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
        s.awake = usize::from(t["keepAwake"].as_bool() == Some(true));
        s.appearance.inactive_dim = t["inactiveDim"].as_integer() != Some(0);
        s.appearance.cursor = match t["cursorStyle"].as_str() {
            Some("bar") => 6,
            Some("underline") => 4,
            _ => 2,
        };
        Ok(Self {
            layers,
            before: values(s),
        })
    }
    pub fn save(&mut self, s: &Settings) -> Result<()> {
        let current = values(s);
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
