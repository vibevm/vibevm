#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A07-catalog-and-launch#source"
);
use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
};
#[derive(Debug, PartialEq, Eq)]
pub enum Choice {
    Branch(String),
    Create(String),
}
pub fn branches(
    query: &str,
    busy: &BTreeSet<String>,
    limit: usize,
    fetch: impl FnOnce(usize) -> Vec<String>,
) -> Vec<Choice> {
    let mut exact = busy.contains(query);
    let mut rows = vec![];
    for name in fetch(limit.saturating_add(busy.len()).min(10000)) {
        let local = name.strip_prefix("refs/heads/");
        if let Some(branch) = local {
            exact |= branch == query;
            if busy.contains(branch) {
                continue;
            }
        }
        let short = local
            .or_else(|| name.strip_prefix("refs/remotes/"))
            .unwrap_or(&name);
        if short.starts_with(query) && rows.len() < limit {
            rows.push(Choice::Branch(name))
        }
    }
    if !exact && !query.is_empty() && safe_ref(query) {
        rows.push(Choice::Create(query.into()))
    }
    rows
}
pub fn hold_results(query: &str, settled: &str) -> bool {
    !query.is_empty()
        && !settled.is_empty()
        && (query.starts_with(settled) || settled.starts_with(query))
        && query.chars().count().abs_diff(settled.chars().count()) <= 4
}
#[derive(Default)]
pub struct Draft {
    pub name: String,
    pub branch: String,
    pub setup: bool,
    previous: String,
}
impl Draft {
    pub fn select(&mut self, branch: &str, busy: bool) {
        if self.name == self.previous {
            self.name = branch.into()
        }
        if self.branch == self.previous || self.branch.is_empty() {
            self.branch = if busy { String::new() } else { branch.into() }
        }
        self.previous = branch.into()
    }
    pub fn dirty(&self, default_setup: bool) -> bool {
        self.setup != default_setup || !self.name.is_empty() || !self.branch.is_empty()
    }
}
pub fn provider(url: &str) -> Option<&'static str> {
    let (_, path) = url.strip_prefix("https://")?.split_once('/')?;
    if path.starts_with("browse/") {
        Some("jira")
    } else if path.contains("/-/") {
        Some("gitlab")
    } else if path.contains("/pull/") || path.contains("/issues/") {
        Some("github")
    } else {
        None
    }
}
pub fn safe_ref(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with('-')
        && !s.ends_with('.')
        && !s.contains("..")
        && !s.contains("@{")
        && s != "@"
        && !s.chars().any(|c| c.is_control() || " ~^:?*[\\".contains(c))
        && s.split('/')
            .all(|c| !c.is_empty() && !c.starts_with('.') && !c.ends_with(".lock"))
}
/// Git returns None for a clean ref miss, Err on an inconclusive lookup.
pub type GitResult = Result<Option<String>, String>;
pub fn base(name: &str, mut git: impl FnMut(&[&str]) -> GitResult) -> Result<String, String> {
    if !safe_ref(name) {
        return Err("invalid base".into());
    }
    if name.starts_with("refs/")
        || matches!(name.len(), 40 | 64) && name.bytes().all(|b| b.is_ascii_hexdigit())
        || git(&[
            "show-ref",
            "--verify",
            "--quiet",
            &format!("refs/heads/{name}"),
        ])?
        .is_some()
    {
        return Ok(name.into());
    }
    let names = git(&["remote"])?.ok_or("cannot list remotes")?;
    let remotes: Vec<_> = names.lines().collect();
    let owners = |s: &str| {
        remotes
            .iter()
            .filter(|r| s.starts_with(&format!("{r}/")))
            .count()
    };
    match owners(name) {
        1 => return Ok(name.into()),
        0 => (),
        _ => return Err("Several remotes share the tracking ref".into()),
    }
    let origin = remotes.contains(&"origin");
    if origin {
        let _ = git(&["fetch", "origin"]);
    }
    if git(&["rev-parse", "--verify", "--quiet", name])?.is_some()
        || git(&[
            "show-ref",
            "--verify",
            "--quiet",
            &format!("refs/tags/{name}"),
        ])?
        .is_some()
    {
        return Ok(name.into());
    }
    let remote = if origin {
        "origin"
    } else if remotes.len() == 1 {
        remotes[0]
    } else {
        return Err(format!("Choose a remote for base branch {name:?}"));
    };
    let short = format!("{remote}/{name}");
    let full = format!("refs/remotes/{short}");
    if !safe_ref(remote) || owners(&short) != 1 {
        return Err(format!(
            "Several remotes share the tracking ref {full:?}. Choose a different base."
        ));
    }
    let verify = ["show-ref", "--verify", "--quiet", &full];
    if git(&verify)?.is_none() {
        if origin {
            return Err("unknown base".into());
        }
        git(&["fetch", remote])?;
        if git(&verify)?.is_none() {
            return Err("unknown base".into());
        }
    }
    Ok(full)
}
fn relative(s: &str) -> bool {
    !s.is_empty()
        && s.trim() == s
        && !s.contains(['\\', ':', '\0'])
        && s.split('/')
            .all(|part| !matches!(part, "" | "." | "..") && !part.eq_ignore_ascii_case(".git"))
}
fn regular(root: &Path, s: &str, linked: &[PathBuf]) -> bool {
    if !relative(s) {
        return false;
    }
    let mut path = root.to_owned();
    for part in s.split('/') {
        path.push(part);
        if path.is_symlink()
            || path.canonicalize().ok().as_ref() != Some(&path)
            || linked.iter().any(|p| p != root && path.starts_with(p))
        {
            return false;
        }
    }
    path.is_file()
}
/// Callback runs git ls-files with a 30s limit, preserving NUL separators.
pub fn includes(
    root: &Path,
    linked: &[PathBuf],
    mut list: impl FnMut(&[String]) -> io::Result<String>,
) -> Vec<String> {
    let Ok(root) = root.canonicalize() else {
        return vec![];
    };
    let config = root.join(".worktreeinclude");
    if !config
        .symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= 256 * 1024)
    {
        return vec![];
    }
    let Ok(data) = fs::read_to_string(config) else {
        return vec![];
    };
    let mut literals = vec![];
    let mut unique = BTreeSet::new();
    let mut patterns = vec![];
    for line in data
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with('#'))
    {
        let s = line.replace('\\', "/");
        if s.starts_with('!') || s.contains(['*', '?']) {
            patterns.push(
                s.replacen("!./", "!/", 1)
                    .trim_start_matches("./")
                    .to_owned(),
            );
            if s.starts_with("./") {
                patterns.last_mut().unwrap().insert(0, '/')
            }
        } else {
            let path = s.trim_start_matches("./").trim_end_matches('/');
            if relative(path) && literals.len() < 1000 && unique.insert(path.to_owned()) {
                literals.push(path.to_owned())
            }
        }
    }
    let mut args = vec![
        "ls-files".into(),
        "--others".into(),
        "--ignored".into(),
        "-z".into(),
        "--exclude-standard".into(),
    ];
    let Ok(files) = list(&args) else {
        return vec![];
    };
    let ignored: BTreeSet<_> = files
        .split_terminator('\0')
        .filter(|s| relative(s))
        .collect();
    let mut result = vec![];
    let mut seen = BTreeSet::new();
    for literal in &literals {
        for &s in ignored
            .range(literal.as_str()..)
            .take_while(|s| s.starts_with(literal.as_str()))
        {
            if !s.split('/').any(|d| d == "node_modules")
                && (s == literal.as_str() || s[literal.len()..].starts_with('/'))
                && seen.insert(s)
                && regular(&root, s, linked)
            {
                result.push(s.into())
            }
        }
    }
    if !patterns.iter().any(|s| !s.starts_with('!'))
        || patterns.iter().map(|s| s.len() + 11).sum::<usize>() > 24000
    {
        return result;
    }
    args.pop();
    args.extend(patterns.iter().map(|s| format!("--exclude={s}")));
    let Ok(matches) = list(&args) else {
        return result;
    };
    let mut count = 0;
    for s in matches.split_terminator('\0').collect::<BTreeSet<_>>() {
        if !ignored.contains(s)
            || seen.contains(s)
            || s.split('/').any(|d| d == "node_modules")
            || !regular(&root, s, linked)
        {
            continue;
        }
        result.push(s.into());
        count += 1;
        if count == 10000 {
            break;
        }
    }
    result
}

#[test]
fn literal_expansion_skips_dependencies_and_counts_unique_paths() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let dir = root.path();
    fs::create_dir_all(dir.join("lib/node_modules"))?;
    fs::write(dir.join("lib/node_modules/pkg"), "")?;
    fs::write(dir.join("last"), "")?;
    fs::write(
        dir.join(".worktreeinclude"),
        "lib\n".repeat(1000) + "last\n",
    )?;
    assert_eq!(
        includes(dir, &[], |_| Ok("lib/node_modules/pkg\0last\0".into())),
        ["last"]
    );
    Ok(())
}
#[test]
fn normalized_backslash_pattern_is_root_anchored() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    fs::write(root.path().join(".worktreeinclude"), r".\foo*")?;
    let mut anchored = false;
    includes(root.path(), &[], |args| {
        anchored |= args.iter().any(|a| a == "--exclude=/foo*");
        Ok(String::new())
    });
    assert!(anchored);
    Ok(())
}
