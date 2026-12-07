//! Pruned tree walk, domain ownership partitioning, workspace folding, and top-down source grading.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-CONSUMER-DIAGNOSE");

use super::{DomainRow, join, local};
use std::collections::{BTreeSet, HashMap};
use vibe_safefs::{ChildKind, Pinned, Project};

pub(super) fn ignored(name: &str) -> bool {
    matches!(
        name,
        ".git"
            | ".vibe"
            | "target"
            | "node_modules"
            | "vibedeps"
            | "vibepacks"
            | ".claude"
            | ".agents"
            | ".opencode"
            | ".qwen"
            | ".worktrees"
            | ".zcode"
    )
}

#[derive(Default)]
pub(super) struct Tree {
    pub(super) dirs: BTreeSet<String>,
    pub(super) files: BTreeSet<String>,
    pub(super) errors: BTreeSet<String>,
}

impl Tree {
    pub(super) fn walk(&mut self, project: &Project, dir: &Pinned, root: &str) {
        let Ok(names) = project.child_names(dir) else {
            self.errors.insert(root.into());
            return;
        };
        if !root.is_empty() && names.iter().any(|n| n == ".git") {
            return;
        }
        if !root.is_empty() {
            self.dirs.insert(root.to_owned());
        }
        for name in names.into_iter().filter(|n| !ignored(n)) {
            let path = join(root, &name);
            match dir.child_kind(&name) {
                Ok(Some(ChildKind::Directory)) => match dir.open_child(&name) {
                    Ok(d) => self.walk(project, &d, &path),
                    Err(_) => {
                        self.errors.insert(path);
                    }
                },
                Ok(Some(ChildKind::Regular)) => {
                    self.files.insert(path);
                }
                _ => {
                    self.errors.insert(path);
                }
            }
        }
    }

    pub(super) fn markers(&self, root: &str) -> Vec<(&'static str, Vec<String>)> {
        [
            ("L4a", &["openspec"][..]),
            ("L4b", &[".specify", "specs"]),
            ("L4c", &[".kiro/specs"]),
        ]
        .into_iter()
        .filter_map(|(level, paths)| {
            let paths: Vec<_> = paths.iter().map(|p| join(root, p)).collect();
            paths
                .iter()
                .all(|p| self.dirs.contains(p))
                .then_some((level, paths))
        })
        .collect()
    }
}

pub(crate) fn cargo_workspace_members(
    project: &Project,
    ws_root: &str,
) -> Option<(Vec<String>, Vec<String>)> {
    let bytes = project
        .read_source_bytes(&join(ws_root, "Cargo.toml"))
        .ok()??;
    let text = std::str::from_utf8(&bytes).ok()?;
    let table: toml::Table = toml::from_str(text).ok()?;
    let ws = table.get("workspace")?.as_table()?;
    let members = ws
        .get("members")?
        .as_array()?
        .iter()
        .map(|v| v.as_str().map(str::to_owned))
        .collect::<Option<Vec<_>>>()?;
    let exclude = match ws.get("exclude") {
        None => Vec::new(),
        Some(v) => v
            .as_array()?
            .iter()
            .map(|item| item.as_str().map(str::to_owned))
            .collect::<Option<Vec<_>>>()?,
    };
    Some((members, exclude))
}

fn normalize_rel(mut s: &str) -> &str {
    while let Some(rest) = s.strip_prefix("./") {
        s = rest;
    }
    s = s.trim_end_matches('/');
    if s == "." { "" } else { s }
}

fn seg_matches(pat: &str, text: &str) -> bool {
    let mut parts = pat.split('*');
    let Some(first) = parts.next() else {
        return pat == text;
    };
    let Some(mut rest) = text.strip_prefix(first) else {
        return false;
    };
    let Some(last) = parts.next_back() else {
        return rest.is_empty();
    };
    for mid in parts {
        let Some(idx) = rest.find(mid) else {
            return false;
        };
        rest = &rest[idx + mid.len()..];
    }
    rest.ends_with(last)
}

fn glob_matches(pattern: &str, rel: &str) -> bool {
    let pat: Vec<&str> = normalize_rel(pattern)
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();
    let path: Vec<&str> = normalize_rel(rel)
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();
    let mut dp = vec![false; path.len() + 1];
    dp[0] = true;
    for &p in &pat {
        if p == "**" {
            for i in 1..=path.len() {
                dp[i] = dp[i] || dp[i - 1];
            }
        } else {
            for i in (1..=path.len()).rev() {
                dp[i] = dp[i - 1] && seg_matches(p, path[i - 1]);
            }
            dp[0] = false;
        }
    }
    dp[path.len()]
}

pub(crate) fn cargo_workspace_matches(
    rel_from_ws: &str,
    members: &[String],
    exclude: &[String],
) -> bool {
    members.iter().any(|m| glob_matches(m, rel_from_ws))
        && !exclude.iter().any(|e| glob_matches(e, rel_from_ws))
}

pub(super) fn owner_of<'a>(mut cur: &'a str, boundaries: &BTreeSet<String>) -> &'a str {
    loop {
        if boundaries.contains(cur) {
            return cur;
        }
        if cur.is_empty() {
            return "";
        }
        cur = cur.rsplit_once('/').map(|(p, _)| p).unwrap_or("");
    }
}

pub(super) struct Partition<'a> {
    files: HashMap<&'a str, Vec<&'a str>>,
    dirs: HashMap<&'a str, Vec<&'a str>>,
    errors: HashMap<&'a str, Vec<&'a str>>,
}

impl<'a> Partition<'a> {
    pub(super) fn build(tree: &'a Tree, boundaries: &BTreeSet<String>) -> Self {
        let mut files = HashMap::<&'a str, Vec<&'a str>>::new();
        for p in &tree.files {
            files
                .entry(owner_of(p.as_str(), boundaries))
                .or_default()
                .push(p.as_str());
        }
        let mut dirs = HashMap::<&'a str, Vec<&'a str>>::new();
        for p in &tree.dirs {
            dirs.entry(owner_of(p.as_str(), boundaries))
                .or_default()
                .push(p.as_str());
        }
        let mut errors = HashMap::<&'a str, Vec<&'a str>>::new();
        for p in &tree.errors {
            errors
                .entry(owner_of(p.as_str(), boundaries))
                .or_default()
                .push(p.as_str());
        }
        Self {
            files,
            dirs,
            errors,
        }
    }

    pub(super) fn files_for(&self, owner: &str) -> &[&'a str] {
        self.files.get(owner).map(Vec::as_slice).unwrap_or(&[])
    }

    pub(super) fn dirs_for(&self, owner: &str) -> &[&'a str] {
        self.dirs.get(owner).map(Vec::as_slice).unwrap_or(&[])
    }

    pub(super) fn errors_for(&self, owner: &str) -> &[&'a str] {
        self.errors.get(owner).map(Vec::as_slice).unwrap_or(&[])
    }
}

pub(super) struct Domain<'a> {
    pub(super) root: &'a str,
    pub(super) project: &'a Project,
    pub(super) tree: &'a Tree,
    pub(super) boundaries: &'a BTreeSet<String>,
    pub(super) partition: &'a Partition<'a>,
}

impl Domain<'_> {
    pub(super) fn owns(&self, path: &str) -> bool {
        let mut cur = path;
        while cur != self.root {
            if local(self.root, cur).is_none() {
                return true;
            }
            if self.boundaries.contains(cur) {
                return false;
            }
            cur = cur.rsplit_once('/').map(|(p, _)| p).unwrap_or("");
        }
        true
    }

    pub(super) fn text(&self, path: &str) -> Option<String> {
        String::from_utf8(self.project.read_source_bytes(path).ok()??).ok()
    }

    fn bucket(&self) -> &str {
        if self.boundaries.contains(self.root) {
            self.root
        } else {
            owner_of(self.root, self.boundaries)
        }
    }

    pub(super) fn files(&self) -> impl Iterator<Item = (&str, &str)> {
        self.partition
            .files_for(self.bucket())
            .iter()
            .copied()
            .filter(|&p| p != self.root)
            .filter_map(|p| local(self.root, p).map(|r| (p, r)))
    }

    pub(super) fn dirs(&self) -> impl Iterator<Item = (&str, &str)> {
        self.partition
            .dirs_for(self.bucket())
            .iter()
            .copied()
            .filter(|&p| p != self.root)
            .filter_map(|p| local(self.root, p).map(|r| (p, r)))
    }

    pub(super) fn errors(&self) -> impl Iterator<Item = &str> {
        self.partition
            .errors_for(self.bucket())
            .iter()
            .copied()
            .filter(|&p| p == self.root || local(self.root, p).is_some())
    }

    pub(super) fn source_level(&self, row: &mut DomainRow) -> &'static str {
        let mut levels: [Vec<String>; 3] = Default::default();
        let mut sources = Vec::new();
        for (path, rel) in self.files() {
            let lower = rel.to_ascii_lowercase();
            let name = lower.rsplit('/').next().unwrap_or(&lower);
            let ext = name.rsplit_once('.').map(|s| s.1).unwrap_or("");
            if matches!(
                rel,
                "CLAUDE.md" | "AGENTS.md" | ".github/copilot-instructions.md"
            ) || rel.starts_with(".cursor/rules/")
            {
                levels[0].push(path.into());
            } else if lower.starts_with("docs/rfc")
                || ext == "feature"
                || ((name.starts_with("prd") || name.starts_with("adr")) && ext == "md")
            {
                levels[1].push(path.into());
            } else if name.starts_with("readme")
                || name.contains(".openapi.")
                || matches!(ext, "proto" | "graphql" | "sql")
                || name.ends_with(".schema.json")
            {
                levels[2].push(path.into());
            } else if matches!(ext, "rs" | "go" | "py" | "js" | "ts" | "java" | "c" | "cpp") {
                sources.push((path, rel));
            }
        }
        for (dir, rel) in self.dirs() {
            if rel == "docs" {
                levels[2].push(dir.into());
            } else if rel.to_ascii_lowercase().starts_with("docs/rfc") {
                levels[1].push(dir.into());
            }
        }
        for (level, paths) in ["L3", "L2", "L1"].into_iter().zip(levels) {
            if !paths.is_empty() {
                row.witnesses = paths;
                return level;
            }
        }
        let mut l0: [Vec<String>; 2] = Default::default();
        for (path, rel) in sources {
            let Some(text) = self.text(path) else {
                row.missing.push(path.into());
                return "unknown";
            };
            let lower = rel.to_ascii_lowercase();
            let name = lower.rsplit('/').next().unwrap_or(&lower);
            let ext = name.rsplit_once('.').map(|s| s.1).unwrap_or("");
            let slot = if rel.split('/').any(|p| p == "tests")
                || name.ends_with("_test.go")
                || (ext == "py" && name.starts_with("test_"))
                || name.ends_with(".test.ts")
                || (ext == "rs" && text.contains("#[test]"))
            {
                0
            } else {
                1
            };
            l0[slot].push(path.into());
        }
        for (level, paths) in ["L0b", "L0a"].into_iter().zip(l0) {
            if !paths.is_empty() {
                row.witnesses = paths;
                return level;
            }
        }
        row.missing.push("no adoption evidence".into());
        "unknown"
    }
}
