#![deny(unsafe_code)]
use super::journal::{self, Error, Result};
pub use super::snapshot::{Diagnostic, Snapshot};
use regex::Regex;
use rusqlite::{Connection, params, params_from_iter};
use std::{
    collections::HashSet,
    fs,
    path::{Component, Path, PathBuf},
    sync::LazyLock,
};
const DAY: i64 = 86_400_000;
static SECRET: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?ix)https?://[^/\s]+@|(?:[\w-]*(?:token|password|secret|api[_-]?key|sessionid)|authorization)["']?\s*[:=]\s*["']?(?:bearer\s+|basic\s+)?[^&\s"']+|bearer\s+\S+|(?:sk-|ghp_|github_pat_)[\w-]+"#).expect("fixed expression")
});
pub fn redact(s: &str) -> String {
    SECRET
        .replace_all(s, "[redacted]")
        .chars()
        .map(|c| if c.is_control() && c != '\n' { ' ' } else { c })
        .collect()
}
#[derive(Default, Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Entry {
    pub id: String,
    pub title: String,
    pub provider: String,
    pub path: String,
    pub repo: String,
    pub text: String,
    pub prompt: String,
    pub summary: String,
    pub started_ms: i64,
    pub duration_minutes: i64,
    pub cents: i64,
    pub status: String,
    pub subtitle: String,
    pub diff: String,
    pub turns: u32,
}
impl Entry {
    pub fn sanitize(&mut self) {
        for s in [
            &mut self.title,
            &mut self.provider,
            &mut self.path,
            &mut self.repo,
            &mut self.text,
            &mut self.prompt,
            &mut self.summary,
            &mut self.subtitle,
            &mut self.diff,
            &mut self.status,
        ] {
            *s = redact(s)
        }
    }
    pub fn matches(&self, q: &str, full: bool) -> bool {
        let meta = format!(
            "{} {} {} {} {}",
            self.title, self.provider, self.path, self.repo, self.subtitle
        )
        .to_lowercase();
        let q = q.to_lowercase();
        q.split_whitespace().all(|word| {
            if let Some(repo) = word.strip_prefix("repo:") {
                self.repo.to_lowercase().contains(repo)
            } else if let Some(path) = word.strip_prefix("path:") {
                self.path.to_lowercase().contains(path)
            } else {
                meta.contains(word)
                    || full
                        && [&self.text, &self.prompt, &self.summary]
                            .iter()
                            .any(|s| s.to_lowercase().contains(word))
            }
        })
    }
}
pub struct Index(Connection);

// Only the user-machine settings file can authorize deletion or team provisioning.
// This crate cannot depend on the settings resolver.
pub(crate) fn host_dir() -> Option<PathBuf> {
    let dir = std::env::var_os("VIBE_SETTINGS")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
            Some(PathBuf::from(home).join(".vibe"))
        })?;
    if !dir.is_absolute() {
        return None;
    }
    Some(dir)
}
pub(crate) fn global_agents() -> Option<toml::Table> {
    Some(layered_agents(std::env::current_dir().ok().as_deref()))
}

pub(crate) fn layered_agents(cwd: Option<&Path>) -> toml::Table {
    let host = host_dir()
        .and_then(|d| agents_at(&d.join("settings.toml")))
        .unwrap_or_default();
    resolve(host, cwd)
}

// Only shared, non-authorizing preferences may be read from a checkout. Never
// recursively merge arbitrary tables into host permissions or executable maps.
fn resolve(mut host: toml::Table, cwd: Option<&Path>) -> toml::Table {
    use toml::Value as V;
    host.retain(|key, v| match key {
        "default_args" if v.is_array() => v.as_array().unwrap().iter().all(V::is_str),
        "command_override" | "default_args" => {
            v.as_table().is_some_and(|t| t.values().all(V::is_str))
        }
        "default_env" => v.as_table().is_some_and(|t| {
            t.values().all(V::is_str)
                || t.values()
                    .all(|env| env.as_table().is_some_and(|e| e.values().all(V::is_str)))
        }),
        "per_agent_availability" => {
            v.as_table().is_some_and(|t| t.values().all(V::is_bool))
                || v.as_array().is_some_and(|a| a.iter().all(V::is_str))
        }
        "status_hooks" | "codex_terminal_server_isolation" => v.is_bool(),
        "workspace_trust" => {
            v.is_bool() || matches!(v.as_str(), Some("ask" | "do-not-touch" | "untrusted"))
        }
        "cli_update_mode" => matches!(v.as_str(), Some("remind" | "off" | "auto")),
        "session_history" => v.as_table_mut().is_some_and(|t| {
            t.retain(|k, x| match k {
                "search_enabled" => x.is_bool(),
                "retention_days" => {
                    let Some(n) = x
                        .as_float()
                        .or_else(|| x.as_integer().map(|n| n as f64))
                        .filter(|n| n.is_finite() && *n > 0.0)
                    else {
                        return false;
                    };
                    *x = V::Integer(n.floor().clamp(1.0, 3650.0) as i64);
                    true
                }
                _ => false,
            });
            true
        }),
        _ => true,
    });
    for (key, value) in [
        ("cli_update_mode", V::from("remind")),
        ("status_hooks", true.into()),
        ("codex_terminal_server_isolation", true.into()),
        ("workspace_trust", "ask".into()),
    ] {
        host.entry(key).or_insert(value);
    }
    let Some(root) = cwd.and_then(|p| {
        p.ancestors()
            .find(|p| p.join(".git").exists() || p.join(".vibevm").is_dir())
    }) else {
        return host;
    };
    let dir = root.join(".vibevm");
    if dir.is_symlink() {
        return host;
    }
    for name in ["settings.toml", "settings.local.toml"] {
        let file = dir.join(name);
        if file.is_symlink() || !file.is_file() {
            continue;
        }
        let Some(layer) = agents_at(&file) else {
            continue;
        };
        for section in ["attention", "chat"] {
            let Some(values) = layer.get(section).and_then(V::as_table) else {
                continue;
            };
            for (key, value) in values {
                let valid = match (section, key.as_str()) {
                    ("attention", "enabled")
                    | ("chat", "composer_markdown" | "prompt_suggestions" | "queue_follow_ups") => {
                        value.is_bool()
                    }
                    ("attention", "muted_hosts") => {
                        value.as_array().is_some_and(|a| a.iter().all(V::is_str))
                    }
                    ("attention", "call_outside_set") => {
                        matches!(value.as_str(), Some("always" | "never" | "failures"))
                    }
                    _ => false,
                };
                if valid
                    && let Some(t) = host
                        .entry(section)
                        .or_insert_with(|| V::Table(Default::default()))
                        .as_table_mut()
                {
                    t.insert(key.clone(), value.clone());
                }
            }
        }
    }
    host
}
pub fn agents_at(path: &Path) -> Option<toml::Table> {
    let raw = std::fs::read_to_string(path).ok()?;
    let mut root: toml::Table = toml::from_str(&raw).ok()?;
    match root.remove("agents")? {
        toml::Value::Table(t) => Some(t),
        _ => None,
    }
}
pub fn search_enabled() -> bool {
    global_agents()
        .and_then(|a| a.get("session_history")?.get("search_enabled")?.as_bool())
        .unwrap_or(false)
}
pub fn retained_since(now: i64) -> i64 {
    cutoff(now, retention_days())
}
fn retention_days() -> Option<i64> {
    let agents = global_agents()?;
    let days = agents.get("session_history")?.get("retention_days")?;
    let n = days
        .as_float()
        .or_else(|| days.as_integer().map(|n| n as f64))?;
    (n.is_finite() && n > 0.0).then(|| n.floor().clamp(1.0, 3650.0) as i64)
}
fn cutoff(now: i64, days: Option<i64>) -> i64 {
    days.map_or(i64::MIN, |d| now.saturating_sub(d * DAY))
}

impl Index {
    pub fn open(path: &Path, enabled: bool) -> Result<Option<Self>> {
        if !enabled {
            return Ok(None);
        }
        journal::private_file(path)?;
        let db = Connection::open(path)?;
        db.execute_batch("PRAGMA journal_mode=WAL;CREATE TABLE IF NOT EXISTS history(id TEXT PRIMARY KEY,started INTEGER,cents INTEGER,body BLOB);CREATE INDEX IF NOT EXISTS age ON history(started);CREATE VIRTUAL TABLE IF NOT EXISTS search USING fts5(title,provider,path,repo,subtitle,text,prompt,summary);")?;
        Ok(Some(Self(db)))
    }
    pub fn put(&mut self, mut e: Entry) -> Result<()> {
        e.sanitize();
        if e.id.is_empty() || e.cents < 0 {
            return Err(Error::Invalid);
        }
        let tx = self.0.transaction()?;
        let row:i64=tx.query_row("INSERT INTO history VALUES(?,?,?,?) ON CONFLICT(id) DO UPDATE SET started=excluded.started,cents=excluded.cents,body=excluded.body RETURNING rowid",params![e.id,e.started_ms,e.cents,journal::encode(&e)?],|r|r.get(0))?;
        tx.execute("INSERT OR REPLACE INTO search(rowid,title,provider,path,repo,subtitle,text,prompt,summary) VALUES(?,?,?,?,?,?,?,?,?)",params![row,e.title,e.provider,e.path,e.repo,e.subtitle,e.text,e.prompt,e.summary])?;
        tx.commit()?;
        Ok(())
    }
    pub fn search(&self, q: &str, now: i64) -> Result<Vec<Entry>> {
        let filter = q
            .split_whitespace()
            .filter_map(|s| {
                let (col, v) = if let Some(v) = s.strip_prefix("repo:") {
                    ("repo:", v)
                } else if let Some(v) = s.strip_prefix("path:") {
                    ("path:", v)
                } else {
                    ("", s)
                };
                v.chars()
                    .any(char::is_alphanumeric)
                    .then(|| format!("{col}\"{}\"*", v.replace('"', "\"\"")))
            })
            .collect::<Vec<_>>()
            .join(" AND ");
        let sql = if filter.is_empty() {
            "SELECT body FROM history WHERE started BETWEEN ?1 AND ?2 AND ?3='' ORDER BY started DESC,id"
        } else {
            "SELECT h.body FROM history h JOIN search ON h.rowid=search.rowid WHERE h.started BETWEEN ?1 AND ?2 AND search MATCH ?3 ORDER BY h.started DESC,h.id"
        };
        let mut st = self.0.prepare(sql)?;
        let rows = st.query_map(params![cutoff(now, retention_days()), now, filter], |r| {
            r.get::<_, Vec<u8>>(0)
        })?;
        rows.map(|row| serde_json::from_slice(&row?).map_err(|_| Error::Unreadable))
            .collect()
    }
    pub(crate) fn delete_line(&mut self, id: &str) -> Result<bool> {
        let tx = self.0.transaction()?;
        tx.execute(
            "DELETE FROM search WHERE rowid IN (SELECT rowid FROM history WHERE id=?)",
            [id],
        )?;
        let deleted = tx.execute("DELETE FROM history WHERE id=?", [id])?;
        tx.commit()?;
        Ok(deleted == 1)
    }
    pub fn retain_month(&mut self, now: i64) -> Result<usize> {
        let Some(days) = retention_days() else {
            return Ok(0);
        };
        let cutoff = cutoff(now, Some(days));
        let tx = self.0.transaction()?;
        tx.execute(
            "DELETE FROM search WHERE rowid IN (SELECT rowid FROM history WHERE started<?)",
            [cutoff],
        )?;
        let n = tx.execute("DELETE FROM history WHERE started<?", [cutoff])?;
        tx.commit()?;
        Ok(n)
    }
    pub fn weekly_cents(&self, now: i64) -> Result<i64> {
        Ok(self.0.query_row(
            "SELECT coalesce(sum(cents),0) FROM history WHERE started BETWEEN ? AND ?",
            [now.saturating_sub(7 * DAY), now],
            |r| r.get(0),
        )?)
    }
}
fn dated(rel: &Path) -> bool {
    let Some(parts) = rel.iter().map(|p| p.to_str()).collect::<Option<Vec<_>>>() else {
        return false;
    };
    let [year, month, day, name] = parts.as_slice() else {
        return false;
    };
    let Some(id) = name.strip_prefix("rollout-").and_then(|n| {
        n.strip_suffix(".jsonl")
            .or_else(|| n.strip_suffix(".jsonl.zst"))
    }) else {
        return false;
    };
    year.len() == 4
        && year.bytes().all(|b| b.is_ascii_digit())
        && month.len() == 2
        && matches!(month.parse::<u8>(), Ok(1..=12))
        && day.len() == 2
        && matches!(day.parse::<u8>(), Ok(1..=31))
        && !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}
/// Selected home goes first; do not canonicalize an untrusted candidate before containment.
pub fn trusted_rollout(p: &Path, homes: &[PathBuf]) -> Option<PathBuf> {
    let s = p.to_str()?;
    if !p.is_absolute()
        || s.contains("GLOBALROOT")
        || s.starts_with(r"\\.")
        || s.starts_with(r"\\?")
        || s.split(['\\', '/']).any(|s| s == "..")
        || p.components()
            .any(|c| matches!(c,Component::Normal(v) if v.to_string_lossy().contains(':')))
    {
        return None;
    }
    for h in homes {
        let root = h.join("sessions");
        let direct = p.strip_prefix(&root).ok();
        if direct.is_none() && h.to_string_lossy().starts_with(r"\\") {
            continue;
        }
        let Ok(real) = root.canonicalize() else {
            continue;
        };
        let Some(rel) = direct.or_else(|| p.strip_prefix(&real).ok()) else {
            continue;
        };
        if !dated(rel) {
            continue;
        }
        let mut next = real.clone();
        for comp in rel.iter().take(3) {
            next.push(comp);
            if !fs::symlink_metadata(&next).ok()?.is_dir() || next.canonicalize().ok()? != next {
                return None;
            }
        }
        let file = real.join(rel);
        if !fs::symlink_metadata(&file).ok()?.is_file() || file.canonicalize().ok()? != file {
            return None;
        }
        return Some(root.join(rel));
    }
    None
}
pub fn twin(plain: &Path) -> Option<PathBuf> {
    if plain.extension()? != "jsonl" {
        return None;
    }
    let z = plain.with_extension("jsonl.zst");
    let stamp = |p: &Path| {
        let m = fs::symlink_metadata(p).ok()?;
        (m.is_file() && m.len() > 0)
            .then(|| m.modified().ok())
            .flatten()
    };
    let a = stamp(plain);
    let b = stamp(&z);
    if b > a {
        Some(z)
    } else {
        a.map(|_| plain.into())
    }
}
#[derive(Default)]
pub struct Recovery {
    stopped: bool,
}
impl Recovery {
    pub fn can_spawn(&mut self, running: bool, terminating: bool) -> bool {
        self.stopped |= terminating;
        running && !self.stopped
    }
}
/// Return only missing, externally visible threads for the host's backfill queue.
pub fn heal(db: &Connection, candidates: &[(&str, &str)]) -> Result<Vec<String>> {
    let mut seen = HashSet::new();
    let mut result = Vec::new();
    for batch in candidates.chunks(500) {
        let sql = format!(
            "SELECT id FROM threads WHERE id IN ({})",
            vec!["?"; batch.len()].join(",")
        );
        let mut stmt = db.prepare(&sql)?;
        for row in stmt.query_map(params_from_iter(batch.iter().map(|p| p.0)), |r| {
            r.get::<_, String>(0)
        })? {
            seen.insert(row?);
        }
        for &(id, source) in batch {
            if matches!(source, "cli" | "exec" | "subagent") && seen.insert(id.to_owned()) {
                result.push(id.into())
            }
        }
    }
    Ok(result)
}

/// Project only complete local prefixes; never repair or migrate the source on a read.
pub fn native(path: &Path, now: i64, full: bool) -> Result<Vec<Entry>> {
    let db = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    db.busy_timeout(std::time::Duration::from_millis(250))?;
    let mut st=db.prepare("SELECT id,CAST(record AS BLOB),started,last FROM sessions JOIN activity ON session=id WHERE last>=? ORDER BY last DESC")?;
    let mut rows = st.query([cutoff(now, retention_days())])?;
    let has_metrics = db.table_exists(None, "metrics")?;
    let mut result = Vec::new();
    while let Some(row) = rows.next()? {
        let raw: Vec<u8> = row.get(1)?;
        let Ok(s) = serde_json::from_slice::<super::session::Session>(&raw) else {
            continue;
        };
        let started: i64 = row.get(2)?;
        let last: i64 = row.get(3)?;
        let mut e = Entry {
            id: row.get(0)?,
            title: s
                .handles
                .last()
                .cloned()
                .unwrap_or_else(|| s.provider.clone()),
            provider: s.provider,
            subtitle: s.workspace.clone(),
            path: s.workspace,
            started_ms: started,
            duration_minutes: last.saturating_sub(started) / 60000,
            ..Default::default()
        };
        if has_metrics {
            let mut stats = Metrics::default();
            let mut q = db.prepare("SELECT body FROM metrics WHERE session=? ORDER BY seq")?;
            for raw in q.query_map([&e.id], |r| r.get::<_, Vec<u8>>(0))? {
                let m: Metrics = serde_json::from_slice(&raw?).map_err(|_| Error::Unreadable)?;
                stats.add(&m);
            }
            e.cents = (stats.usage.cost_micros / 10000) as i64;
            if stats.added != 0 || stats.removed != 0 {
                e.diff = format!("+{} −{}", stats.added, stats.removed);
            }
        }
        if full {
            let page = journal::replay(&db, &e.id, 0, usize::MAX)?;
            for event in page.events {
                let text = event.text();
                match event {
                    journal::Event::Send { .. } => {
                        e.prompt = text.clone();
                        e.turns += 1
                    }
                    journal::Event::Output(_) | journal::Event::Compact(_) => {
                        e.summary = text.clone()
                    }
                    _ => {}
                }
                if !text.is_empty() {
                    e.text.push_str(&text);
                    e.text.push(char::from(10))
                }
            }
            if page.truncated {
                e.status = "interrupted".into()
            }
        }
        e.sanitize();
        result.push(e)
    }
    Ok(result)
}

use crate::accounts::usage::{Ledger, Totals};
#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Metrics {
    pub usage: Totals,
    pub added: u64,
    pub removed: u64,
    pub account: String,
    pub provider: String,
}
impl Metrics {
    fn add(&mut self, other: &Self) {
        self.usage.add(other.usage);
        self.added = self.added.saturating_add(other.added);
        self.removed = self.removed.saturating_add(other.removed);
    }
}
impl journal::Journal {
    pub(crate) fn totals(&self, now: i64) -> Result<(Metrics, Metrics, Ledger)> {
        let db = self.db.lock().map_err(|_| Error::Unavailable)?;
        let mut st = db.prepare("SELECT at_ms,body FROM metrics WHERE at_ms BETWEEN ? AND ?")?;
        let mut rows = st.query([now - 30 * DAY, now])?;
        let (mut month, mut week, mut ledger) =
            (Metrics::default(), Metrics::default(), Ledger::default());
        while let Some(row) = rows.next()? {
            let at: i64 = row.get(0)?;
            let m: Metrics = serde_json::from_slice(&row.get::<_, Vec<u8>>(1)?)
                .map_err(|_| Error::Unreadable)?;
            ledger.record(&m.provider, &m.account, at as u64, m.usage, []);
            month.add(&m);
            if at >= now - 7 * DAY {
                week.add(&m)
            }
        }
        Ok((month, week, ledger))
    }
}

/// Attribute week totals to event time, not the creation date of a long-running session.
pub fn weekly_spend(path: &Path, now: i64) -> Result<i64> {
    let db = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    db.busy_timeout(std::time::Duration::from_millis(250))?;
    let mut st = db.prepare("SELECT body FROM metrics WHERE at_ms BETWEEN ? AND ?")?;
    let mut total = 0u64;
    for raw in st.query_map([now.saturating_sub(7 * DAY), now], |r| {
        r.get::<_, Vec<u8>>(0)
    })? {
        let m: Metrics = serde_json::from_slice(&raw?).map_err(|_| Error::Unreadable)?;
        total = total.saturating_add(m.usage.cost_micros);
    }
    Ok((total / 10000) as i64)
}

#[test]
fn shared_layers_do_not_supply_host_authority() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join(".vibevm");
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("settings.toml"),"[agents]\nstatus_hooks=false\ncommand_override.codex=\"bad\"\nattention.enabled=false\nattention.muted_hosts=[\"remote\"]").unwrap();
    fs::write(
        dir.join("settings.local.toml"),
        "[agents]\nworkspace_trust=true\nattention.enabled=true\nattention.muted_hosts=42",
    )
    .unwrap();
    let t = resolve(
        toml::from_str("workspace_trust=false\nsession_history.retention_days=-1").unwrap(),
        Some(tmp.path()),
    );
    assert_eq!(t["attention"]["enabled"].as_bool(), Some(true));
    assert_eq!(t["attention"]["muted_hosts"][0].as_str(), Some("remote"));
    assert!(!t.contains_key("command_override"));
    assert_eq!(t["status_hooks"].as_bool(), Some(true));
    assert_eq!(t["workspace_trust"].as_bool(), Some(false));
    assert!(t["session_history"].get("retention_days").is_none());
}
