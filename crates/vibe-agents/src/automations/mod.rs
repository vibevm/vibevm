#![deny(unsafe_code)]
//! Host-side rule admission. Caller identity is supplied by the authenticated transport.
mod dispatch;
mod host;
pub use host::*;
mod schedule;
mod triggers;
pub use crate::state_api::rpc::Caller;
pub use dispatch::*;
pub use schedule::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    io::{self, Write},
    path::Path,
};
pub use triggers::*;
pub type Checked<T> = Result<T, &'static str>;
pub fn person(c: Caller) -> Checked<()> {
    (c == Caller::Owner)
        .then_some(())
        .ok_or("Person only: automations")
}
pub(crate) fn split<T: serde::de::DeserializeOwned>(text: &str) -> Checked<(T, String)> {
    if text.len() > 1024 * 1024 {
        return Err("file too large");
    }
    let normalized = text.replace("\r\n", "\n");
    let (meta, body) = normalized
        .strip_prefix("+++\n")
        .and_then(|s| s.split_once("\n+++\n"))
        .ok_or("expected +++ front matter")?;
    if body.trim().is_empty() {
        return Err("empty instructions");
    }
    Ok((
        toml::from_str(meta).map_err(|_| "invalid front matter")?,
        body.into(),
    ))
}
pub(crate) fn digest(text: &str) -> String {
    format!("{:x}", Sha256::digest(text))
}
pub(crate) fn safe_name(s: &str) -> bool {
    !s.is_empty()
        && s.trim() == s
        && s.chars().count() <= 64
        && !s.contains(['/', ':', '\\'])
        && !s.chars().any(char::is_control)
        && !s.starts_with('.')
        && !s.ends_with('.')
}
pub(crate) fn atomic(path: &Path, text: &str, create: bool) -> io::Result<()> {
    let dir = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let mut f = tempfile::NamedTempFile::new_in(dir)?;
    f.write_all(text.as_bytes())?;
    f.as_file().sync_all()?;
    if create {
        f.persist_noclobber(path)?;
    } else {
        f.persist(path)?;
    }
    #[cfg(unix)]
    std::fs::File::open(dir)?.sync_all()?;
    Ok(())
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuleMeta {
    pub name: String,
    pub agent: String,
    #[serde(
        default,
        alias = "extra_args",
        deserialize_with = "preferences::arguments"
    )]
    pub args: Vec<String>,
    pub target: Option<String>,
    pub tracker: Option<String>,
    pub workspace: Option<String>,
    pub setup: Option<String>,
    #[serde(default)]
    pub reuse_session: bool,
    pub schedule: Option<String>,
    pub timezone: Option<String>,
    #[serde(default, rename = "trigger", alias = "on")]
    pub on: Vec<String>,
    #[serde(default)]
    pub grace_minutes: u32,
    pub precheck: Option<String>,
    pub timeout: Option<u32>,
    pub results_to: Option<String>,
    pub bot: Option<String>,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
}
#[derive(Debug, Clone)]
pub struct Rule {
    meta: RuleMeta,
    details: std::collections::BTreeMap<String, toml::Table>,
    prompt: String,
    hash: String,
    schedule: Option<Schedule>,
}
fn default_enabled() -> bool {
    true
}

// Keep full host routing records alongside the scheduler’s scalar projection.
fn normalize(meta: &mut toml::Table) -> Checked<std::collections::BTreeMap<String, toml::Table>> {
    let mut details = std::collections::BTreeMap::new();
    for (alias, key, fields) in [
        (
            "run_target",
            "target",
            &["project_id", "project", "host_id", "host", "id"][..],
        ),
        ("bot_target", "bot", &["bot_id", "bot", "id"]),
        ("tracker_source", "tracker", &["provider", "tracker"]),
        ("workspace_mode", "workspace", &["mode"]),
        (
            "schedule",
            "schedule",
            &["cron", "rrule", "cadence", "preset"],
        ),
        ("precheck", "precheck", &["command"]),
        ("setup_decision", "setup", &["decision"]),
    ] {
        if alias != key
            && let Some(v) = meta.remove(alias)
            && meta.insert(key.into(), v).is_some()
        {
            return Err("duplicate rule field");
        }
        let Some(toml::Value::Table(record)) = meta.get(key) else {
            continue;
        };
        let record = record.clone();
        let value = fields
            .iter()
            .find_map(|k| record.get(*k)?.as_str())
            .filter(|s| !s.trim().is_empty())
            .ok_or("invalid rule object")?;
        let value = match (key, value) {
            ("workspace", "new per run" | "new-per-run" | "new_per_run") => "new",
            _ => value,
        };
        meta.insert(key.into(), value.into());
        if key == "schedule" {
            for (field, source) in [
                ("timezone", "timezone"),
                ("grace_minutes", "grace_minutes"),
                ("grace_minutes", "missed_run_grace_minutes"),
            ] {
                if let Some(v) = record.get(source)
                    && meta.insert(field.into(), v.clone()).is_some()
                {
                    return Err("duplicate schedule field");
                }
            }
            meta.entry("timezone").or_insert_with(|| "UTC".into());
        }
        if key == "precheck" {
            let timeout = record
                .get("timeout_seconds")
                .or_else(|| record.get("timeout"))
                .and_then(toml::Value::as_integer)
                .filter(|n| *n > 0)
                .ok_or("positive timeout required")?;
            if meta.insert("timeout".into(), timeout.into()).is_some() {
                return Err("duplicate timeout");
            }
        }
        details.insert(key.to_string(), record);
    }
    Ok(details)
}
impl Rule {
    pub fn details(&self, key: &str) -> Option<&toml::Table> {
        self.details.get(key)
    }
    pub fn parse(text: &str) -> Checked<Self> {
        let (mut fields, prompt) = split::<toml::Table>(text)?;
        let details = normalize(&mut fields)?;
        let meta: RuleMeta = toml::Value::Table(fields)
            .try_into()
            .map_err(|_| "invalid front matter")?;
        if !safe_name(&meta.name)
            || !safe_name(&meta.agent)
            || meta.workspace.as_deref().is_some_and(|s| {
                !matches!(s, "existing" | "new" | "reuse" | "worktree" | "current")
            })
            || meta
                .setup
                .as_deref()
                .is_some_and(|s| !matches!(s, "inherit" | "ask" | "run" | "skip"))
            || meta.on.len() > 32
            || meta.on.is_empty() && meta.schedule.is_none()
            || meta.on.iter().filter(|v| *v == "webhook").count() > 1
        {
            return Err("invalid automation");
        }
        for source in &meta.on {
            source_kind(source)?;
        }
        let schedule = meta
            .schedule
            .as_ref()
            .map(|s| Schedule::parse(s, meta.timezone.as_deref().ok_or("timezone required")?))
            .transpose()?;
        Ok(Self {
            meta,
            details,
            prompt,
            hash: digest(text),
            schedule,
        })
    }
    pub fn meta(&self) -> &RuleMeta {
        &self.meta
    }
    pub fn schedule(&self) -> Option<&Schedule> {
        self.schedule.as_ref()
    }
    pub fn prompt(&self) -> &str {
        &self.prompt
    }
    pub fn trust(&self, c: Caller) -> Checked<String> {
        person(c)?;
        Ok(self.hash.clone())
    }
    pub fn trusted(&self, receipt: &str) -> bool {
        self.hash == receipt
    }
    pub fn save(dir: &Path, c: Caller, text: &str, create: bool) -> Checked<String> {
        person(c)?;
        let rule = Self::parse(text)?;
        atomic(&dir.join(format!("{}.md", rule.meta.name)), text, create)
            .map_err(|_| "cannot save rule")?;
        rule.trust(c)
    }
    pub fn origin(&self, ru: bool) -> String {
        format!("{} · {}", if ru { "авто" } else { "auto" }, self.meta.name)
    }
}

pub mod preferences;
