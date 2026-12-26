#![deny(unsafe_code)]
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use vibe_mux::clipboard::TextAdmission;

pub const LIST_LIMIT: usize = 4063232;
pub const PROMPT_LIMIT: usize = 262144;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    ShellCommand,
    AgentPrompt,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    User,
    Project,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    Global,
    Project {
        repo_id: String,
        folder_name: String,
    },
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Preset {
    pub slot: char,
    pub id: String,
    pub label: String,
    pub text: String,
    pub kind: Kind,
    pub scope: Scope,
    pub enter: bool,
    pub origin: Origin,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Invalid,
    PromptTooLarge,
    ListTooLarge,
    NonCanonical,
}

pub fn slot_key(key: char) -> Option<char> {
    let c = key.to_lowercase().next()?;
    if ('а'..='я').contains(&c) {
        return Some(c);
    }
    let idx = "qwertyuiop[]asdfghjkl;'zxcvbnm,.".find(c)?;
    "йцукенгшщзхъфывапролджэячсмитьбю".chars().nth(idx)
}
pub(super) fn prefix(s: &str, mut units: usize) -> &str {
    for (i, c) in s.char_indices() {
        if c.len_utf16() > units {
            return &s[..i];
        }
        units -= c.len_utf16();
    }
    s
}
impl Preset {
    pub fn normalize(mut self) -> Result<Self, Error> {
        self.slot = slot_key(self.slot).ok_or(Error::Invalid)?;
        for field in [&mut self.id, &mut self.label] {
            *field = prefix(field.trim(), 80).trim_end().into();
            if field.is_empty() || field.chars().any(char::is_control) {
                return Err(Error::Invalid);
            }
        }
        if let Scope::Project { repo_id, .. } = &self.scope
            && (repo_id.trim().is_empty() || repo_id.chars().count() > 200)
        {
            self.scope = Scope::Global
        }
        if self.text.trim().is_empty() {
            return Err(Error::Invalid);
        }
        match self.kind {
            Kind::ShellCommand => {
                self.text = self
                    .text
                    .split(['\r', '\n'])
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join("; ");
                if self.text.encode_utf16().count() > 4000 {
                    return Err(Error::Invalid);
                }
            }
            Kind::AgentPrompt => {
                if self.text.len() > PROMPT_LIMIT
                    || serde_json::to_vec(&self.text)
                        .map_err(|_| Error::Invalid)?
                        .len()
                        > PROMPT_LIMIT
                {
                    return Err(Error::PromptTooLarge);
                }
            }
        }
        TextAdmission::default()
            .write(&self.text)
            .map_err(|_| Error::Invalid)?;
        Ok(self)
    }
    pub fn shell_input(&self) -> Option<String> {
        (self.kind == Kind::ShellCommand)
            .then(|| format!("{}{}", self.text, if self.enter { "\r" } else { "" }))
    }
    pub fn matches(&self, target: &str, catalog: &[(String, String)]) -> bool {
        let Scope::Project { repo_id, .. } = &self.scope else {
            return true;
        };
        if catalog.is_empty() {
            return repo_id == target;
        }
        let projects = |id: &str| {
            catalog
                .iter()
                .filter(|(repo, _)| repo == id)
                .map(|(_, project)| project)
                .collect::<BTreeSet<_>>()
        };
        let source = projects(repo_id);
        source.len() == 1 && source == projects(target)
    }
}
#[derive(Default, Clone)]
pub struct Presets(BTreeMap<(Origin, char), Preset>);
impl Presets {
    pub fn from_canonical(items: Vec<Preset>) -> Result<Self, Error> {
        let mut out = Self::default();
        for item in items {
            let key = (item.origin, item.slot);
            if out.0.contains_key(&key) || out.upsert(item.clone())? != &item {
                return Err(Error::NonCanonical);
            }
        }
        Ok(out)
    }
    pub fn upsert(&mut self, mut item: Preset) -> Result<&Preset, Error> {
        item = item.normalize()?;
        let key = (item.origin, item.slot);
        let base = item.id.clone();
        let mut n = 2;
        while self.0.iter().any(|(k, p)| *k != key && p.id == item.id) {
            let suffix = format!("-{n}");
            item.id = format!("{}{suffix}", prefix(&base, 80 - suffix.len()).trim_end());
            n += 1;
        }
        let mut candidate = self.clone();
        candidate.0.insert(key, item);
        candidate.wire()?;
        *self = candidate;
        Ok(&self.0[&key])
    }
    pub fn delete(&mut self, origin: Origin, key: char) -> Option<Preset> {
        self.0.remove(&(origin, slot_key(key)?))
    }
    pub fn wire(&self) -> Result<Vec<u8>, Error> {
        let bytes =
            serde_json::to_vec(&self.0.values().collect::<Vec<_>>()).map_err(|_| Error::Invalid)?;
        if bytes.len() > LIST_LIMIT {
            return Err(Error::ListTooLarge);
        }
        Ok(bytes)
    }
    pub fn lookup(
        &self,
        key: char,
        kind: Kind,
        repo: &str,
        catalog: &[(String, String)],
    ) -> Option<&Preset> {
        let slot = slot_key(key)?;
        self.0
            .get(&(Origin::Project, slot))
            .or_else(|| self.0.get(&(Origin::User, slot)))
            .filter(|p| p.kind == kind && p.matches(repo, catalog))
    }
}
#[derive(Default)]
pub struct Draft {
    pub shell: String,
    pub prompt: String,
}
impl Draft {
    pub fn body(&mut self, kind: Kind) -> &mut String {
        match kind {
            Kind::ShellCommand => &mut self.shell,
            Kind::AgentPrompt => &mut self.prompt,
        }
    }
}
#[test]
fn slots() {
    let mut list = Presets::default();
    let mut p = Preset {
        slot: 'а',
        id: "i".into(),
        label: format!("{}😀", "a".repeat(79)),
        text: " a\n\n b\r".into(),
        kind: Kind::ShellCommand,
        scope: Scope::Global,
        enter: true,
        origin: Origin::User,
    };
    let first = list.upsert(p.clone()).unwrap();
    assert_eq!(first.label.len(), 79);
    assert_eq!(first.shell_input().unwrap(), "a; b\r");
    p.origin = Origin::Project;
    p.kind = Kind::AgentPrompt;
    assert_eq!(list.upsert(p.clone()).unwrap().id, "i-2");
    assert!(list.lookup('F', Kind::ShellCommand, "", &[]).is_none());
    p.text = "\"".repeat(131072);
    assert_eq!(list.upsert(p), Err(Error::PromptTooLarge));
    assert!(list.delete(Origin::Project, 'f').is_some());
    assert!(list.lookup('А', Kind::ShellCommand, "", &[]).is_some());
    let mut p = list.delete(Origin::User, 'а').unwrap();
    p.scope = Scope::Project {
        repo_id: "a".into(),
        folder_name: "x".into(),
    };
    let mut c = vec![("a".into(), "p".into()), ("b".into(), "p".into())];
    assert!(p.matches("b", &c));
    c.push(("b".into(), "q".into()));
    assert!(!p.matches("b", &c));
}

fn invalid(_: impl std::fmt::Debug) -> io::Error {
    io::ErrorKind::InvalidData.into()
}
// Parse source spans rather than searching for headers in user strings. Only
// remove preset tokens; retain comments and verify the full semantic result.
pub(crate) fn patch_presets(raw: &str, rows: Vec<toml::Value>) -> io::Result<String> {
    use toml::de::DeTable;
    let mut expected: toml::Table = toml::from_str(raw).map_err(invalid)?;
    let mut text = raw.to_owned();
    let root = DeTable::parse(raw).map_err(invalid)?;
    let old = root
        .get_ref()
        .get("agents")
        .and_then(|a| a.get_ref().get("presets"));
    let value = toml::Value::Array(rows);
    if expected.get("agents").and_then(|a| a.get("presets")) == Some(&value) {
        return Ok(text);
    }
    if old.is_none() && value.as_array().unwrap().is_empty() {
        return Ok(text);
    }
    let agents = expected
        .entry("agents")
        .or_insert_with(|| toml::Value::Table(Default::default()))
        .as_table_mut()
        .ok_or_else(|| io::ErrorKind::InvalidData)?;
    agents.insert("presets".into(), value.clone());
    if let Some(old) = old
        && !raw[old.span()].starts_with("[[")
    {
        text.replace_range(old.span(), &value.to_string());
    } else {
        if let Some(old) = old {
            let mut ranges = vec![];
            for row in old
                .get_ref()
                .as_array()
                .ok_or_else(|| io::ErrorKind::InvalidData)?
                .iter()
            {
                collect_tokens(raw, row, &mut ranges);
            }
            ranges.sort_by_key(|r| r.start);
            let mut end = text.len();
            for mut span in ranges.into_iter().rev() {
                if span.end > end {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                let newline = text[span.end..]
                    .find('\n')
                    .map_or(text.len(), |i| span.end + i + 1);
                if newline <= end && text[span.end..newline].trim().is_empty() {
                    span.end = newline;
                }
                end = span.start;
                text.replace_range(span, "");
            }
        }
        if value.as_array().unwrap().is_empty() {
            agents.remove("presets");
            if agents.is_empty() {
                expected.remove("agents");
            }
        } else {
            let mut block = toml::toml! {[agents] presets = []};
            block["agents"]["presets"] = value;
            let mut body = toml::to_string(&block).map_err(invalid)?;
            if raw.contains("\r\n") {
                body = body.replace("\n", "\r\n");
            }
            if !text.is_empty() && !text.ends_with('\n') {
                text.push('\n');
            }
            text.push_str(&body);
        }
    }
    let mut actual = toml::from_str::<toml::Table>(&text).map_err(invalid)?;
    if !expected.contains_key("agents")
        && actual
            .get("agents")
            .and_then(toml::Value::as_table)
            .is_some_and(toml::Table::is_empty)
    {
        actual.remove("agents");
    }
    if actual != expected {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(text)
}
fn collect_tokens(
    raw: &str,
    row: &toml::Spanned<toml::de::DeValue>,
    ranges: &mut Vec<std::ops::Range<usize>>,
) {
    if raw[row.span()].starts_with("[") {
        ranges.push(row.span());
    }
    if let Some(table) = row.get_ref().as_table() {
        for (key, value) in table {
            if value.get_ref().is_table() && !raw[value.span()].starts_with("{") {
                collect_tokens(raw, value, ranges);
            } else {
                ranges.push(key.span().start..value.span().end);
            }
        }
    }
}
#[test]
fn preset_patch_preserves_comments_and_nested_settings() {
    let raw = r#"[agents]
# command
[[agents.presets]]
slot="й"
text="line" # keep
[agents.presets.scope.project]
repo_id="repo"
folder_name="dir"
[agents.editor]
auto_save=true # neighbor
"#;
    let text = patch_presets(raw, vec![]).unwrap();
    assert!(
        text.contains("# command")
            && text.contains("# keep")
            && text.contains("auto_save=true # neighbor")
    );
    assert!(!text.contains("presets"));
    assert_eq!(
        patch_presets("agents.presets = [{slot=\"й\"}] # inline", vec![]).unwrap(),
        "agents.presets = [] # inline"
    );
}
