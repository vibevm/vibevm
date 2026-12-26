#![deny(unsafe_code)]
use super::Error;
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Class {
    Observe,
    Interact,
    Secrets,
}
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Agent {
    pub name: String,
    pub tree: String,
    pub turn: u64,
}
pub enum Caller<'a> {
    Viewer,
    Automation(&'a Agent),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Approval {
    Yes,
    Always,
    No,
}
#[derive(Hash, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
struct Grant(String, String, Class, String, Option<u64>);
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct Gate {
    #[serde(skip)]
    enabled: bool,
    #[serde(default)]
    grants: HashSet<Grant>,
    cancelled: HashSet<(String, u64)>,
    pub history: Vec<(String, String, Class)>,
    pub driver: Option<String>,
    pub waiting: Option<String>,
    pub pointer: Option<(i64, i64)>,
    pub sized_by: Option<String>,
    pub entered: bool,
    pub hidden: bool,
    #[serde(skip)]
    pub(super) proxies: HashMap<String, super::cdp::Proxy>,
}
impl Gate {
    pub fn enable(&mut self, on: bool) {
        self.enabled = on;
        if !on {
            self.proxies.clear();
            self.grants.clear();
            self.driver = None;
            self.waiting = None;
            self.pointer = None
        }
    }
    pub fn revoke(&mut self, agent: &str, tree: &str) {
        self.grants.retain(|g| g.0 != agent || g.1 != tree);
        self.proxies
            .retain(|_, p| p.agent.name != agent || p.agent.tree != tree)
    }
    pub fn interrupt(&mut self, a: &Agent) {
        self.cancelled.insert((a.name.clone(), a.turn));
        self.proxies.retain(|_, p| p.agent.name != a.name);
        if self.driver.as_ref() == Some(&a.name) {
            self.driver = None;
            self.pointer = None
        }
        if self.waiting.as_ref() == Some(&a.name) {
            self.waiting = None
        }
    }
    /// `answer` comes exclusively from the trusted viewer's approval strip.
    pub fn admit(
        &mut self,
        caller: Caller<'_>,
        tree: &str,
        class: Class,
        kind: &str,
        answer: Option<Approval>,
    ) -> Result<(), Error> {
        let Caller::Automation(a) = caller else {
            return Ok(());
        };
        self.history.push((a.name.clone(), kind.into(), class));
        if !self.enabled {
            return Err(Error::Disabled);
        }
        if a.tree != tree {
            return Err(Error::TabNotFound);
        }
        if self.cancelled.contains(&(a.name.clone(), a.turn)) {
            return Err(Error::Cancelled);
        }
        if kind.eq_ignore_ascii_case("clipboard") {
            return Err(Error::Denied);
        }
        if self.hidden {
            return Err(Error::Withheld);
        }
        if class == Class::Observe {
            return Ok(());
        }
        if self.entered {
            self.waiting = Some(a.name.clone());
            return Err(Error::Waiting);
        }
        let grant = |turn| {
            Grant(
                a.name.clone(),
                tree.into(),
                class,
                if class == Class::Secrets {
                    kind.into()
                } else {
                    String::new()
                },
                turn,
            )
        };
        let once = kind == "cookie-import";
        if once
            || !self.grants.contains(&grant(None)) && !self.grants.contains(&grant(Some(a.turn)))
        {
            match answer {
                Some(Approval::Yes) if once => {}
                Some(Approval::Always) if once => return Err(Error::Ask),
                Some(Approval::No) => return Err(Error::Denied),
                None => return Err(Error::Ask),
                Some(choice) => {
                    self.grants
                        .insert(grant((choice == Approval::Yes).then_some(a.turn)));
                }
            }
        }
        self.driver = Some(a.name.clone());
        self.waiting = None;
        Ok(())
    }
}
#[derive(PartialEq, Eq)]
pub enum Access {
    Read,
    Write,
    Download,
}
/// Return a resolved path, never a command. New files require an existing parent.
pub fn confined(
    root: &Path,
    path: &Path,
    mode: Access,
    approved_files: &[PathBuf],
) -> Result<PathBuf, Error> {
    let root = root.canonicalize().map_err(|_| Error::Denied)?;
    let path = root.join(path);
    let resolved = match path.canonicalize() {
        Ok(p) => p,
        Err(_) if mode != Access::Read && path.symlink_metadata().is_err() => path
            .parent()
            .ok_or(Error::Denied)?
            .canonicalize()
            .map_err(|_| Error::Denied)?
            .join(path.file_name().ok_or(Error::Denied)?),
        _ => return Err(Error::Denied),
    };
    if mode == Access::Read && approved_files.contains(&resolved) {
        return Ok(resolved);
    }
    let rel = resolved.strip_prefix(&root).map_err(|_| Error::Denied)?;
    if rel
        .components()
        .any(|c| c.as_os_str().eq_ignore_ascii_case(".git"))
        || mode == Access::Download && !rel.starts_with("downloads")
    {
        return Err(Error::Denied);
    }
    Ok(resolved)
}
fn sensitive(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    matches!(
        name.as_str(),
        "cookie" | "set-cookie" | "headerstext" | "requestheaderstext" | "responseheaderstext"
    ) || ["token", "secret", "key", "session", "auth"]
        .iter()
        .any(|part| name.contains(part))
}

pub fn redact(value: &mut serde_json::Value) {
    redact_count(value);
}

pub(super) fn redact_count(value: &mut serde_json::Value) -> usize {
    use serde_json::Value;
    let mut count = 0;
    match value {
        Value::Object(o) => {
            let secret_pair = o.get("name").and_then(Value::as_str).is_some_and(sensitive);
            for (k, v) in o {
                if sensitive(k) || secret_pair && k == "value" {
                    if v != "[redacted]" {
                        *v = "[redacted]".into();
                        count += 1;
                    }
                } else if matches!(k.as_str(), "url" | "title")
                    && let Some(s) = v.as_str()
                {
                    let clean = super::cdp::clean(s);
                    if s != clean {
                        *v = clean.into();
                        count += 1;
                    }
                } else {
                    count += redact_count(v);
                }
            }
        }
        Value::Array(a) => count = a.iter_mut().map(redact_count).sum(),
        _ => {}
    }
    count
}
