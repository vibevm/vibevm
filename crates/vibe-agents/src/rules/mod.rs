#![deny(unsafe_code)]
//! Host-local, synchronous replacement. No remote update facility.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A02-osc7501-and-rules#rules"
);
mod evaluate;
use crate::Tier1Agent;
pub use evaluate::*;
use regex::{Regex, RegexBuilder};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Read,
    path::Path,
};
const MAX: usize = 262144;
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Bundle {
    version: u32,
    engine_version: u32,
    #[serde(default)]
    bundled_only: bool,
    files: Vec<File>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct File {
    id: String,
    engine_version: u32,
    profile: Option<Profile>,
    anchors: Vec<Entry>,
    rules: Vec<Entry>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Profile {
    #[serde(rename = "screen_origin")]
    screen_source: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Entry {
    id: String,
    state: String,
    region: String,
    #[serde(default)]
    priority: i32,
    anchor: Option<String>,
    regex: Option<String>,
    literal: Option<String>,
    #[serde(default)]
    terms: Vec<String>,
    rows: Option<usize>,
    #[serde(rename = "clockless_mode")]
    without_clock: Option<String>,
    strength: Option<String>,
    #[serde(default)]
    #[serde(rename = "needs_idle_window")]
    requires_quiet: bool,
    #[serde(skip)]
    compiled: Option<Regex>,
}
fn compile(pattern: &str) -> Result<Regex, String> {
    let mut groups = Vec::new();
    let mut escape = false;
    let mut class = false;
    let mut variable = false;
    for c in pattern.chars() {
        if escape {
            if c.is_ascii_digit() || c == 'k' {
                return Err("backreference".into());
            }
            escape = false;
            continue;
        }
        if c == '\\' {
            escape = true;
            variable = false;
            continue;
        }
        if class {
            class = c != ']';
            continue;
        }
        if variable && matches!(c, '+' | '*' | '{') {
            return Err("repeated variable group".into());
        }
        variable = false;
        match c {
            '[' => class = true,
            '(' => groups.push(false),
            ')' => variable = groups.pop().unwrap_or(false),
            '*' | '+' | '?' | '{' | '|' => groups.fill(true),
            _ => (),
        }
    }
    if pattern.contains("(?<=") || pattern.contains("(?<!") {
        return Err("lookbehind".into());
    }
    RegexBuilder::new(pattern)
        .size_limit(256 * 1024)
        .dfa_size_limit(256 * 1024)
        .build()
        .map_err(|e| e.to_string())
}
fn invalid() -> String {
    "invalid rule schema".into()
}
fn validate(mut b: Bundle) -> Result<Bundle, String> {
    if b.version == 0 || b.engine_version != 1 {
        return Err(invalid());
    }
    let mut files = BTreeSet::new();
    for f in &mut b.files {
        if f.engine_version != 1
            || !files.insert(f.id.clone())
            || !(f.id == "unregistered-pane" || Tier1Agent::ALL.iter().any(|a| a.slug() == f.id))
            || f.anchors.len() > 32
            || f.rules.len() > 32
            || f.profile
                .as_ref()
                .is_some_and(|p| !matches!(p.screen_source.as_str(), "trusted" | "live"))
        {
            return Err(invalid());
        }
        let mut ids = BTreeSet::new();
        let mut idle = BTreeSet::new();
        for (a, anchor) in f
            .anchors
            .iter_mut()
            .map(|a| (a, true))
            .chain(f.rules.iter_mut().map(|a| (a, false)))
        {
            if a.id.is_empty()
                || !ids.insert(a.id.clone())
                || !matches!(a.region.as_str(), "text" | "screen" | "title")
                || a.region == "screen" && f.profile.is_none()
                || !(1..=12).contains(&a.rows.unwrap_or(12))
                || a.terms.len() + usize::from(a.regex.is_some()) + usize::from(a.literal.is_some())
                    > 8
                || a.without_clock.as_deref().is_some_and(|v| v != "skip")
                || a.strength
                    .as_deref()
                    .is_some_and(|v| !matches!(v, "weak" | "strong"))
            {
                return Err(invalid());
            }
            if anchor {
                if !matches!(a.state.as_str(), "hold" | "blocked" | "live" | "idle") {
                    return Err(invalid());
                }
                if a.region == "text" && a.state == "idle" {
                    idle.insert(a.id.clone());
                }
            } else if !matches!(a.state.as_str(), "idle" | "hold")
                || a.region == "text" && !a.anchor.as_ref().is_some_and(|id| idle.contains(id))
            {
                return Err(invalid());
            }
            if a.literal.is_none()
                && a.regex.is_none()
                && a.terms.is_empty()
                && (anchor || a.region != "text")
            {
                return Err(invalid());
            }
            for s in a.terms.iter().chain(&a.literal).chain(&a.regex) {
                if !(1..=200).contains(&s.chars().count()) {
                    return Err(invalid());
                }
            }
            if a.region == "text"
                && a.terms
                    .iter()
                    .chain(&a.literal)
                    .any(|s| s.to_lowercase() != *s)
            {
                return Err(invalid());
            }
            a.compiled = a.regex.as_deref().map(compile).transpose()?;
        }
        f.rules.sort_by_key(|r| std::cmp::Reverse(r.priority));
    }
    Ok(b)
}
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct Activation {
    pub version: u32,
    pub source: &'static str,
}
pub struct Catalog {
    files: BTreeMap<String, File>,
    pub active: Activation,
    pub warnings: Vec<String>,
}
impl Default for Catalog {
    fn default() -> Self {
        let mut files = BTreeMap::new();
        for id in Tier1Agent::ALL
            .iter()
            .map(|a| a.slug())
            .chain(["unregistered-pane"])
        {
            let mut file: File =
                serde_json::from_str(include_str!("default.json")).expect("embedded rules");
            file.id = id.into();
            let b = validate(Bundle {
                version: 1,
                engine_version: 1,
                bundled_only: false,
                files: vec![file],
            })
            .expect("valid embedded rules");
            files.insert(id.into(), b.files.into_iter().next().unwrap());
        }
        Self {
            files,
            active: Activation {
                version: 1,
                source: "bundled",
            },
            warnings: vec![],
        }
    }
}
impl Catalog {
    /// Resolve conventional local layers without consulting the process environment.
    pub fn reload_local(&mut self, home: &Path, repo: &Path) -> Option<Activation> {
        let dirs = [
            home.join(".vibe/agents/rules"),
            repo.join(".vibe/agents/rules"),
        ];
        self.reload(
            &dirs
                .iter()
                .filter(|p| !matches!(p.try_exists(), Ok(false)))
                .map(|p| p.as_path())
                .collect::<Vec<_>>(),
        )
    }
    /// Supply user then repository rules directories (or explicit bundle paths).
    pub fn reload(&mut self, paths: &[&Path]) -> Option<Activation> {
        let mut next = Self::default();
        for path in paths {
            if path.is_symlink() {
                next.warnings.push("symlink refused".into());
                continue;
            }
            if path.is_dir() {
                match fs::read_dir(path) {
                    Ok(dir) => {
                        let mut files = vec![];
                        for item in dir.take(65) {
                            match item {
                                Ok(f) => files.push(f.path()),
                                Err(e) => next.warnings.push(e.to_string()),
                            }
                        }
                        if files.len() > 64 {
                            next.warnings.push("directory limit".into());
                            continue;
                        }
                        files.sort();
                        for file in files {
                            if matches!(
                                file.extension().and_then(|v| v.to_str()),
                                Some("json" | "toml")
                            ) {
                                next.load(&file)
                            }
                        }
                    }
                    Err(e) => next.warnings.push(e.to_string()),
                }
            } else {
                next.load(path)
            }
        }
        let changed = self.active != next.active;
        *self = next;
        changed.then_some(self.active)
    }
    fn load(&mut self, path: &Path) {
        match read(path) {
            Err(e) => self.warnings.push(format!("{}: {e}", path.display())),
            Ok(b) => {
                if b.bundled_only {
                    let warnings = std::mem::take(&mut self.warnings);
                    *self = Self::default();
                    self.warnings = warnings;
                    return;
                }
                self.active = Activation {
                    version: b.version,
                    source: "override",
                };
                for f in b.files {
                    self.files.insert(f.id.clone(), f);
                }
            }
        }
    }
}
fn read(path: &Path) -> Result<Bundle, String> {
    if path.is_symlink() || !path.is_file() {
        return Err("expected regular file".into());
    }
    let mut s = String::new();
    fs::File::open(path)
        .and_then(|f| f.take(MAX as u64 + 1).read_to_string(&mut s))
        .map_err(|e| e.to_string())?;
    if s.len() > MAX {
        return Err("bundle too large".into());
    }
    validate(if path.extension().is_some_and(|v| v == "toml") {
        toml::from_str(&s).map_err(|e| e.to_string())?
    } else {
        serde_json::from_str(&s).map_err(|e| e.to_string())?
    })
}

#[cfg(test)]
mod tests;
