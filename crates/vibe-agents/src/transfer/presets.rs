#![deny(unsafe_code)]
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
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
