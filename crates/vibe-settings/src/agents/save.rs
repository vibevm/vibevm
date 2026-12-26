#![deny(unsafe_code)]
use super::{Access, AgentSettings, Problem, SettingsIssue};
use crate::{
    loader::{Layer, LayeredRaw},
    persist::patch,
    schema::register::descriptor,
};
use std::{io, path::Path};
use toml::Value;
use toml_edit::{DocumentMut, Item, Table};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Writer {
    LocalCli,
    InteractiveTui,
    PairedTui,
    Script,
    Web,
    Phone,
}
#[derive(Debug, thiserror::Error)]
pub enum SaveError {
    #[error(transparent)]
    Invalid(#[from] SettingsIssue),
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("invalid settings document; no changes written")]
    Document,
}
/// Caller supplies the trusted host layer path. Never write a shared repository file.
pub fn save_setting(
    path: &Path,
    layer: Layer,
    writer: Writer,
    key: &str,
    value: Value,
) -> Result<(), SaveError> {
    writer.save(path, layer, key, value).map(drop)
}

impl Writer {
    /// Return the normalized value from the same transaction that installed it.
    pub fn save(
        self,
        path: &Path,
        layer: Layer,
        key: &str,
        value: Value,
    ) -> Result<Value, SaveError> {
        save_value(path, layer, self, key, value)
    }
}

fn save_value(
    path: &Path,
    layer: Layer,
    writer: Writer,
    key: &str,
    mut value: Value,
) -> Result<Value, SaveError> {
    let row = descriptor(key)
        .ok_or_else(|| SettingsIssue::new(layer, key, Problem::UnknownKey, "registered key"))?;
    if layer == Layer::L2 || !row.access.layers().contains(&layer) {
        return Err(SettingsIssue::new(
            layer,
            key,
            Problem::ForbiddenLayer,
            "choose an allowed personal layer",
        )
        .into());
    }
    if (row.access != Access::Shared || key == "agents.presets")
        && !matches!(
            writer,
            Writer::LocalCli | Writer::InteractiveTui | Writer::PairedTui
        )
    {
        return Err(SettingsIssue::new(
            layer,
            key,
            Problem::HumanOnly,
            format!("Human-only: setting {key} / Только для человека: настройка {key}"),
        )
        .into());
    }
    // Explicit edits must not silently clamp a range or replace a typo with a default.
    if matches!(writer, Writer::LocalCli | Writer::Script)
        && !row.rule.valid(&value)
        && (matches!(row.rule, crate::schema::register::Rule::Number(..))
            || matches!(
                row.relative(),
                "list_group_by"
                    | "workspaces.inline_agent_detail"
                    | "workspaces.project_order_by"
                    | "hook_prompt_policy"
            ))
    {
        return Err(SettingsIssue::new(
            layer,
            key,
            Problem::InvalidValue,
            format!("{:?}", row.rule),
        )
        .into());
    }
    if let Value::String(s) = &mut value {
        match row.relative() {
            "advanced.http_proxy_url" | "advanced.node_dist_mirror_url" => {
                let url = s.trim();
                let valid = url
                    .strip_prefix("https://")
                    .or_else(|| url.strip_prefix("http://"))
                    .is_some_and(|tail| {
                        let host = tail.split(['/', '?', '#']).next().unwrap_or_default();
                        !host.is_empty()
                            && !host.contains('@')
                            && !url.contains(['\\', '#'])
                            && !url.chars().any(|c| c.is_control() || c.is_whitespace())
                    });
                *s = if valid { url.to_owned() } else { String::new() };
            }
            "advanced.http_proxy_bypass_rules" => {
                *s = s
                    .split([',', ';'])
                    .map(str::trim)
                    .filter(|v| !v.is_empty())
                    .collect::<Vec<_>>()
                    .join(",")
            }
            _ => {}
        }
    }
    value = super::layers::normalize(row, &value);
    let base = patch::read(path)?;
    let raw = base.0.as_deref().unwrap_or_default();
    let mut doc = raw
        .trim_start_matches('\u{feff}')
        .parse::<DocumentMut>()
        .map_err(|_| SaveError::Document)?;
    if key.starts_with("agents.cleanup.")
        && doc.get("agents").and_then(|a| a.get("cleanup")).is_none()
    {
        let defaults = super::layers::defaults(super::Platform::current());
        let source = toml::to_string(&defaults["cleanup"]).map_err(|_| SaveError::Document)?;
        let policy = source
            .parse::<DocumentMut>()
            .map_err(|_| SaveError::Document)?
            .into_table();
        doc.entry("agents")
            .or_insert(Item::Table(Table::new()))
            .as_table_like_mut()
            .ok_or(SaveError::Document)?
            .insert("cleanup", Item::Table(policy));
    }
    let mut t: &mut dyn toml_edit::TableLike = doc.as_table_mut();
    let mut parts = key.split('.').peekable();
    while let Some(k) = parts.next() {
        if parts.peek().is_none() {
            let source = toml::to_string(&toml::Table::from_iter([("x".into(), value.clone())]))
                .map_err(|_| SaveError::Document)?;
            let mut new = source
                .parse::<DocumentMut>()
                .map_err(|_| SaveError::Document)?
                .remove("x")
                .ok_or(SaveError::Document)?;
            if let Some(old) = t.get_mut(k) {
                if let (Some(a), Some(b)) = (old.as_value(), new.as_value_mut()) {
                    *b.decor_mut() = a.decor().clone()
                }
                *old = new;
            } else {
                t.insert(k, new);
            }
            break;
        }
        if !t.contains_key(k) {
            t.insert(k, Item::Table(Table::new()));
        }
        t = t
            .get_mut(k)
            .and_then(Item::as_table_like_mut)
            .ok_or(SaveError::Document)?;
    }
    let mut text = doc.to_string();
    if raw.starts_with('\u{feff}') {
        text.insert(0, '\u{feff}')
    }
    if !raw.is_empty() && !raw.ends_with('\n') && text.ends_with('\n') {
        text.pop();
    }
    if raw.contains("\r\n") {
        text = text.replace("\r\n", "\n").replace('\n', "\r\n")
    }
    let mut candidate = LayeredRaw::new();
    let target = if layer == Layer::L1 {
        &mut candidate.l1
    } else {
        &mut candidate.l3
    };
    *target = toml::from_str(&text).map_err(|_| SaveError::Document)?;
    AgentSettings::resolve_checked(&candidate)?;
    patch::install(path, &base, text)?;
    Ok(value)
}
