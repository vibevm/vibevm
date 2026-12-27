#![deny(unsafe_code)]
//! Inspector projections over the shared application catalog, not L1 settings.
use super::*;
use std::path::Path;
use vibe_app::{EventKind, HomeEvent, SettingsRoot, UserLauncher, UserLaunchers};

pub(super) const KEYS: [(&str, &str); 3] = [
    ("vibemux.launcher.favorites", "[]"),
    ("vibemux.launcher.hidden", "[]"),
    ("vibemux.launcher.kind_override", "{}"),
];
fn kinds(layer: &UserLaunchers) -> BTreeMap<String, String> {
    layer
        .launchers
        .iter()
        .filter_map(|row| Some((row.key.clone(), row.kind.clone()?)))
        .collect()
}

pub(super) fn read(
    path: Option<&Path>,
    current: &mut BTreeMap<String, String>,
) -> Result<BTreeMap<String, String>, String> {
    let mut origins = BTreeMap::new();
    let Some(root) = path.and_then(Path::parent) else {
        return Ok(origins);
    };
    let home = SettingsRoot::new(root);
    let layer = UserLaunchers::load(&home).map_err(|e| e.to_string())?;
    let hidden: Vec<_> = layer
        .launchers
        .iter()
        .filter(|row| row.hidden)
        .map(|row| &row.key)
        .collect();
    let values = [
        serde_json::json!(layer.pins.favorites),
        serde_json::json!(hidden),
        serde_json::json!(kinds(&layer)),
    ];
    let file = home.user_launchers_path();
    let source = std::fs::read_to_string(&file).unwrap_or_default();
    for (((key, default), value), field) in
        KEYS.into_iter()
            .zip(values)
            .zip(["favorites", "hidden", "kind"])
    {
        let text = value.to_string();
        if text != default {
            current.insert(key.into(), text);
            let mut section = "";
            let n = source.lines().position(|line| {
                let line = line.trim();
                if line.starts_with('[') {
                    section = line;
                }
                section
                    == if field == "favorites" {
                        "[pins]"
                    } else {
                        "[[launcher]]"
                    }
                    && line.split_once('=').is_some_and(|(k, v)| {
                        k.trim() == field && (field != "hidden" || v.trim().starts_with("true"))
                    })
            });
            let origin = n.map_or_else(
                || file.display().to_string(),
                |i| format!("{}:{}", file.display(), i + 1),
            );
            origins.insert(key.into(), origin);
        }
    }
    Ok(origins)
}

fn replace(layer: &mut UserLaunchers, field: &str, text: &str) -> Result<(), String> {
    let mut overrides = BTreeMap::new();
    if field == "kind_override" {
        overrides =
            serde_json::from_str::<BTreeMap<String, String>>(text).map_err(|e| e.to_string())?;
        if overrides.values().any(|kind| {
            !matches!(
                kind.to_ascii_lowercase().as_str(),
                "gui" | "tui" | "command"
            )
        }) {
            return Err("Expected gui, tui or command".into());
        }
    } else {
        let keys: Vec<String> = serde_json::from_str(text).map_err(|e| e.to_string())?;
        for key in &keys {
            if overrides.insert(key.clone(), String::new()).is_some() {
                return Err("Duplicate launcher key".into());
            }
        }
        if field == "favorites" {
            layer.pins.favorites = keys;
        }
    }
    if overrides
        .keys()
        .any(|k| k.trim().is_empty() || k.chars().any(char::is_control))
    {
        return Err("Invalid launcher key".into());
    }
    if field == "favorites" {
        return Ok(());
    }
    for row in &mut layer.launchers {
        let value = overrides.remove(&row.key);
        if field == "hidden" {
            row.hidden = value.is_some();
        } else {
            row.kind = value;
        }
    }
    layer
        .launchers
        .retain(|row| row.hidden || row.kind.is_some() || row.name.is_some() || row.icon.is_some());
    layer
        .launchers
        .extend(overrides.into_iter().map(|(key, value)| UserLauncher {
            key,
            hidden: field == "hidden",
            kind: (field == "kind_override").then_some(value),
            ..Default::default()
        }));
    Ok(())
}

impl Views {
    pub(super) fn save_launchers(&mut self, field: &str, text: &str) -> Result<(), String> {
        let root = self
            .config
            .path
            .as_deref()
            .and_then(Path::parent)
            .ok_or("Missing settings home")?;
        let home = SettingsRoot::new(root);
        let _lock = home.lock().map_err(|e| e.to_string())?;
        let mut layer = UserLaunchers::load(&home).map_err(|e| e.to_string())?;
        replace(&mut layer, field, text)?;
        layer
            .save(&home, &HomeEvent::new(EventKind::LaunchersChanged))
            .map_err(|e| e.to_string())?;
        self.config.extra.kinds = kinds(&layer);
        self.catalog = None;
        Ok(())
    }
}
