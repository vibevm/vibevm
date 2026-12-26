#![deny(unsafe_code)]
use super::*;
use crate::sessions::history::redact;
use std::{io::ErrorKind, path::PathBuf};
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Change {
    pub id: u64,
    pub timestamp: i64,
    pub author: String,
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub undoable: bool,
}
pub struct Memory {
    base: PathBuf,
    bot: String,
}
fn regular(p: &Path) -> Checked<bool> {
    match fs::symlink_metadata(p) {
        Ok(m) if m.is_file() => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                if m.nlink() != 1 {
                    return Err("linked memory");
                }
            }
            Ok(true)
        }
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        _ => Err("unsafe memory path"),
    }
}
fn directory(p: &Path) -> Checked<()> {
    if !p.try_exists().map_err(|_| "memory unavailable")? {
        let mut b = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            b.mode(0o700);
        }
        b.create(p).map_err(|_| "cannot create memory")?;
    }
    if !fs::symlink_metadata(p).is_ok_and(|m| m.is_dir()) {
        return Err("unsafe memory directory");
    }
    Ok(())
}
fn read(path: &Path) -> Checked<String> {
    if !regular(path)? {
        return Ok(String::new());
    }
    if fs::metadata(path).map_err(|_| "metadata")?.len() > 1048576 {
        return Err("memory too large");
    }
    fs::read_to_string(path).map_err(|_| "memory unreadable")
}
fn difference(a: &str, b: &str) -> Vec<String> {
    let mut counts = std::collections::BTreeMap::new();
    for line in b.lines() {
        *counts.entry(line).or_insert(0usize) += 1;
    }
    a.lines()
        .filter(|l| {
            let n = counts.entry(*l).or_default();
            if *n == 0 {
                true
            } else {
                *n -= 1;
                false
            }
        })
        .map(String::from)
        .collect()
}
impl Memory {
    /// `state` is a private, already resolved host state directory for one project.
    pub fn open(state: &Path, bot: &str) -> Checked<Self> {
        if !safe_name(bot) {
            return Err("invalid identity");
        }
        let base = state
            .canonicalize()
            .map_err(|_| "missing host state")?
            .join(digest(bot));
        let m = Self {
            base,
            bot: bot.into(),
        };
        m.root()?;
        Ok(m)
    }
    fn root(&self) -> Checked<PathBuf> {
        directory(&self.base)?;
        let root = self.base.join("notes");
        directory(&root)?;
        Ok(root)
    }
    fn path(&self, topic: Option<&str>) -> Checked<PathBuf> {
        let root = self.root()?;
        if let Some(slug) = topic {
            if !regex::Regex::new("^[a-z0-9][a-z0-9-]{0,39}$")
                .unwrap()
                .is_match(slug)
            {
                return Err("invalid topic");
            }
            let dir = root.join("memory");
            directory(&dir)?;
            Ok(dir.join(format!("{slug}.md")))
        } else {
            Ok(root.join("MEMORY.md"))
        }
    }
    fn lock(&self) -> Checked<fs::File> {
        self.root()?;
        let path = self.base.join("queue");
        regular(&path)?;
        let f = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(path)
            .map_err(|_| "queue unavailable")?;
        f.lock().map_err(|_| "queue lock")?;
        Ok(f)
    }
    // The transport supplies the bot identity bound to the authenticated launch token.
    fn access(&self, c: Caller, id: &str) -> Checked<()> {
        if c == Caller::Owner || c == Caller::Agent && self.bot == id {
            Ok(())
        } else {
            Err("foreign memory")
        }
    }
    pub fn load(&self, c: Caller, id: &str, topic: Option<&str>) -> Checked<String> {
        self.access(c, id)?;
        let text = read(&self.path(topic)?)?;
        let mut result = text.lines().take(200).collect::<Vec<_>>().join("\n");
        let omitted = text.lines().count().saturating_sub(200);
        if omitted > 0 {
            result.push_str(&format!("\n[{omitted} lines omitted]"))
        }
        Ok(result)
    }
    fn store(&self, rows: &[Change]) -> Checked<()> {
        let text = serde_json::to_string(rows).map_err(|_| "history serialization")?;
        atomic(&self.base.join("history.json"), &text, false).map_err(|_| "history write")
    }
    fn rows(&self, now: i64) -> Checked<Vec<Change>> {
        let p = self.base.join("history.json");
        if !regular(&p)? {
            return Ok(vec![]);
        }
        let mut rows: Vec<Change> =
            serde_json::from_slice(&fs::read(p).map_err(|_| "history read")?)
                .map_err(|_| "invalid history")?;
        let n = rows.len();
        rows.retain(|v| now.saturating_sub(v.timestamp) < 90 * 86400);
        rows.truncate(1000);
        if n != rows.len() {
            self.store(&rows)?
        }
        Ok(rows)
    }
    pub fn history(&self, c: Caller, now: i64) -> Checked<Vec<Change>> {
        owner(c)?;
        let _lock = self.lock()?;
        self.rows(now)
    }
    fn apply(&self, author: &str, now: i64, text: &str) -> Checked<()> {
        let p = self.path(None)?;
        let old = read(&p)?;
        if old == text {
            return Ok(());
        }
        if text.len() > 1048576 {
            return Err("memory too large");
        }
        let mut rows = self.rows(now)?;
        let mut added = difference(text, &old);
        let mut removed = difference(&old, text);
        let mut undoable = !added.is_empty() || !removed.is_empty();
        for line in added.iter_mut().chain(&mut removed) {
            let clean = redact(line);
            undoable &= clean == *line;
            *line = clean;
        }
        let id = rows
            .first()
            .map_or(Some(1), |r| r.id.checked_add(1))
            .ok_or("history exhausted")?;
        rows.insert(
            0,
            Change {
                id,
                timestamp: now,
                author: author.into(),
                added,
                removed,
                undoable,
            },
        );
        rows.truncate(1000);
        atomic(&p, text, false).map_err(|_| "memory write")?;
        if let Err(e) = self.store(&rows) {
            atomic(&p, &old, false).map_err(|_| "memory rollback failed")?;
            return Err(e);
        }
        Ok(())
    }
    pub fn edit(
        &self,
        c: Caller,
        id: &str,
        topic: Option<&str>,
        now: i64,
        text: &str,
    ) -> Checked<()> {
        self.access(c, id)?;
        let _lock = self.lock()?;
        if topic.is_some() {
            let p = self.path(topic)?;
            regular(&p)?;
            if text.len() > 1048576 {
                return Err("topic too large");
            }
            return atomic(&p, text, false).map_err(|_| "topic write");
        }
        self.apply(if c == Caller::Owner { "you" } else { "bot" }, now, text)
    }
    pub fn remember(&self, c: Caller, id: &str, now: i64, fact: &str) -> Checked<()> {
        self.access(c, id)?;
        let _lock = self.lock()?;
        let mut text = read(&self.path(None)?)?;
        let line = fact
            .trim()
            .replace(['\n', '\r', '\u{2028}', '\u{2029}'], " ")
            .replace('·', ".");
        if !line.chars().any(char::is_alphanumeric) {
            return Err("empty fact");
        }
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n')
        }
        text.push_str(&format!("- {line}\n"));
        self.apply(if c == Caller::Owner { "you" } else { "bot" }, now, &text)
    }
    pub fn forget(&self, c: Caller, id: &str, now: i64, line: &str) -> Checked<()> {
        self.access(c, id)?;
        let _lock = self.lock()?;
        let text = read(&self.path(None)?)?;
        let kept = text
            .split_inclusive('\n')
            .filter(|v| v.trim_end_matches(['\n', '\r']) != line)
            .collect::<String>();
        if kept == text {
            return Err("unknown fact");
        }
        self.apply(if c == Caller::Owner { "you" } else { "bot" }, now, &kept)
    }
    pub fn undo(&self, c: Caller, now: i64, id: u64) -> Checked<()> {
        memory_person(c, false)?;
        let _lock = self.lock()?;
        let rows = self.rows(now)?;
        let index = rows
            .iter()
            .position(|v| v.id == id)
            .ok_or("unknown change")?;
        let change = &rows[index];
        if !change.undoable {
            return Err("not undoable");
        }
        let current = read(&self.path(None)?)?;
        let mut lines: Vec<_> = current.lines().collect();
        for line in change.added.iter().chain(&change.removed) {
            if rows[..index]
                .iter()
                .any(|r| r.added.contains(line) || r.removed.contains(line))
            {
                return Err("superseded");
            }
        }
        for line in &change.added {
            let i = lines.iter().position(|v| v == line).ok_or("superseded")?;
            lines.remove(i);
        }
        for line in &change.removed {
            if lines.contains(&line.as_str()) {
                return Err("conflict");
            }
            lines.push(line)
        }
        let mut result = lines.join("\n");
        if !lines.is_empty() {
            result.push('\n')
        }
        self.apply("undo", now, &result)
    }
    pub fn delete_memory(&self, c: Caller, confirmed: bool) -> Checked<()> {
        owner(c)?;
        if !confirmed {
            return Err("confirm memory deletion");
        }
        let _lock = self.lock()?;
        let path = self.base.join("history.json");
        if regular(&path)? {
            fs::remove_file(path).map_err(|_| "history delete")?
        }
        fs::remove_dir_all(self.root()?).map_err(|_| "memory delete")
    }
}

pub(crate) fn memory_person(c: Caller, ru: bool) -> Checked<()> {
    (c == Caller::Owner).then_some(()).ok_or(if ru {
        "Только для человека: память бота"
    } else {
        "Person only: bot memory"
    })
}

#[test]
fn memory_undo_requires_person() {
    let dir = tempfile::tempdir().unwrap();
    let mem = Memory::open(dir.path(), "oak").unwrap();
    mem.remember(Caller::Owner, "oak", 42, "hello").unwrap();
    let id = mem.history(Caller::Owner, 42).unwrap()[0].id;
    assert_eq!(
        mem.undo(Caller::Agent, 42, id),
        Err("Person only: bot memory")
    );
    mem.undo(Caller::Owner, 42, id).unwrap();
    assert!(
        !mem.load(Caller::Owner, "oak", None)
            .unwrap()
            .contains("hello")
    );
}
