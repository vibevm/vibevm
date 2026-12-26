#![deny(unsafe_code)]
use anyhow::{Result, ensure};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};
pub fn name_ok(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && !name.starts_with('-')
        && name
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
}
/// Validate raw selectors before discovery or any disk access.
pub fn validate_uninstall(names: &[String]) -> Result<()> {
    ensure!(
        (1..=512).contains(&names.len()),
        "skill uninstall requires 1 to 512 --skill targets"
    );
    let mut seen = BTreeSet::new();
    for name in names {
        ensure!(name_ok(name), "invalid skill uninstall target: {name:?}");
        ensure!(seen.insert(name), "duplicate uninstall target: {name}");
    }
    Ok(())
}

/// Resolve the trusted anchor (which may itself be a symlink), but never
/// accept redirects below it, even at a provider loader or file alias.
pub(crate) fn uninstall_placement(anchor: &Path, root: &Path, name: &str) -> Result<PathBuf> {
    ensure!(name_ok(name), "unsafe skill name");
    let target = root.join(name);
    vibe_safefs::ensure_no_follow_walk(anchor, &target.join("SKILL.md"), true)?;
    let real = fs::canonicalize(anchor)?.join(target.strip_prefix(anchor)?);
    match fs::canonicalize(&target) {
        Ok(actual) => ensure!(actual == real, "skill placement escaped loader root"),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        Err(e) => return Err(e.into()),
    }
    Ok(real)
}

#[test]
fn uninstall_batch_bounds_and_identity() {
    let mut batch: Vec<_> = (0..512).map(|i| format!("skill-{i}")).collect();
    assert!(validate_uninstall(&[]).is_err());
    assert!(validate_uninstall(&batch).is_ok());
    batch.push("extra".into());
    assert!(validate_uninstall(&batch).is_err());
    assert!(validate_uninstall(&["demo".into(), "demo".into()]).is_err());
    assert!(validate_uninstall(&["../demo".into()]).is_err());
}

#[cfg(unix)]
#[test]
fn uninstall_allows_linked_home_but_not_loader_or_file_redirects() -> Result<()> {
    use std::os::unix::fs::symlink;
    let temp = tempfile::tempdir()?;
    let home = temp.path().join("home");
    symlink(temp.path(), &home)?;
    let root = home.join("skills");
    fs::create_dir_all(root.join("demo"))?;
    assert_eq!(
        uninstall_placement(&home, &root, "demo")?,
        fs::canonicalize(root.join("demo"))?
    );
    symlink("/outside", root.join("demo/SKILL.md"))?;
    assert!(uninstall_placement(&home, &root, "demo").is_err());
    symlink(&root, home.join("alias"))?;
    assert!(uninstall_placement(&home, &home.join("alias"), "other").is_err());
    Ok(())
}

pub fn validate(
    name: &str,
    size: u64,
    digests: [&str; 2],
    providers: usize,
    paths: &[String],
) -> Result<()> {
    ensure!(
        name_ok(name)
            && size <= 41943040
            && providers <= 64
            && digests
                .iter()
                .all(|d| d.len() == 64 && d.bytes().all(|b| b.is_ascii_hexdigit()))
    );
    validate_paths(paths)
}
pub fn validate_paths(paths: &[String]) -> Result<()> {
    let mut files = BTreeSet::new();
    let mut dirs = BTreeMap::new();
    for path in paths {
        let mut prefix = String::new();
        let mut parts = path.split('/').peekable();
        while let Some(component) = parts.next() {
            ensure!(
                !component.is_empty()
                    && !component.ends_with(['.', ' '])
                    && !component.contains(['\\', ':', '\0'])
                    && !component.chars().any(char::is_control),
                "invalid path"
            );
            if !prefix.is_empty() {
                prefix.push('/')
            }
            prefix.push_str(component);
            let key = prefix.to_lowercase();
            ensure!(!files.contains(&key), "path collision");
            if parts.peek().is_some() {
                ensure!(
                    dirs.entry(key).or_insert_with(|| prefix.clone()) == &prefix,
                    "path collision"
                )
            } else {
                ensure!(!dirs.contains_key(&key), "path collision");
                files.insert(key);
            }
        }
    }
    Ok(())
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub enum State {
    Missing,
    Unchanged,
    CleanUpdate,
    Modified,
    Unowned,
    ExternalLink,
    NameCollision,
}
pub fn preview(
    existing: Option<&str>,
    owned: Option<&str>,
    incoming: &str,
    link: bool,
    collision: bool,
) -> State {
    if collision {
        return State::NameCollision;
    }
    if link {
        return State::ExternalLink;
    }
    match (existing, owned) {
        (None, _) => State::Missing,
        (Some(_), None) => State::Unowned,
        (Some(a), Some(b)) if a != b => State::Modified,
        (Some(a), _) if a == incoming => State::Unchanged,
        _ => State::CleanUpdate,
    }
}
pub fn home(home: &Path, provider: &str, local: bool) -> Option<PathBuf> {
    let (key, default) = match provider {
        "pi" => ("PI_CODING_AGENT_DIR", ".pi/agent"),
        "hermes" => ("HERMES_HOME", ".hermes"),
        _ => return None,
    };
    let mut base = home.join(default);
    if local && let Some(p) = std::env::var_os(key) {
        let p = PathBuf::from(p);
        if p.is_absolute() {
            base = p
        } else if provider == "pi"
            && let Ok(rest) = p.strip_prefix("~")
        {
            base = home.join(rest)
        }
    }
    Some(base.join("skills"))
}
#[derive(Default, Debug)]
pub struct Metadata {
    pub name: String,
    pub description: String,
    pub manual: bool,
}
pub fn metadata(input: &str) -> Metadata {
    let normalized = input.replace("\r\n", "\n").replace('\r', "\n");
    let mut m = Metadata::default();
    let mut lines = normalized.lines().peekable();
    if lines.peek() == Some(&"---") {
        lines.next();
        while let Some(l) = lines.next() {
            if l == "---" {
                break;
            }
            let Some((key, value)) = l.split_once(':') else {
                continue;
            };
            let v = value.trim();
            let value = if v.starts_with(['>', '|']) {
                let mut block = vec![];
                while lines
                    .peek()
                    .is_some_and(|s| s.is_empty() || s.starts_with(' '))
                {
                    block.push(lines.next().unwrap().trim())
                }
                block.join(if v.starts_with('>') { " " } else { "\n" })
            } else if v.starts_with('"') {
                let mut quoted = v.to_string();
                while quoted.ends_with('\\') {
                    quoted.pop();
                    if let Some(next) = lines.next() {
                        quoted.push_str(next.trim_start())
                    } else {
                        break;
                    }
                }
                serde_json::Deserializer::from_str(&quoted)
                    .into_iter::<String>()
                    .next()
                    .and_then(Result::ok)
                    .unwrap_or_default()
            } else if v.starts_with('\'') {
                v.rsplit_once('\'')
                    .map(|(s, _)| s.trim_start_matches('\'').replace("''", "'"))
                    .unwrap_or_default()
            } else if v.starts_with(['[', '{']) {
                String::new()
            } else {
                v.split(" #").next().unwrap_or_default().trim().into()
            };
            match key.trim().to_ascii_lowercase().as_str() {
                "name" => m.name = value,
                "description" => m.description = value,
                "disable-model-invocation" => m.manual = value.eq_ignore_ascii_case("true"),
                _ => {}
            }
        }
    }
    let mut fence = None;
    let mut paragraph = vec![];
    for l in lines {
        let l = l.trim();
        if let Some(delimiter) = fence {
            if l.starts_with(delimiter) {
                fence = None
            }
            continue;
        }
        if l.starts_with("```") || l.starts_with("~~~") {
            fence = Some(&l[..3]);
            continue;
        }
        if l.starts_with('#') {
            if m.name.is_empty() {
                m.name = l.trim_start_matches('#').trim().into()
            }
            continue;
        }
        if l.is_empty() {
            if !paragraph.is_empty() {
                break;
            }
        } else {
            paragraph.push(l)
        }
    }
    if m.description.is_empty() {
        m.description = paragraph.join(" ")
    }
    m
}
/// A stopped or unknown distribution must be marked unavailable before any filesystem call.
pub fn discover(roots: &[(PathBuf, bool)]) -> BTreeMap<PathBuf, Metadata> {
    let mut result = BTreeMap::new();
    let mut todo = vec![];
    for (root, available) in roots {
        if *available && let Ok(root) = root.canonicalize() {
            todo.push((root, 0))
        }
    }
    while let Some((dir, depth)) = todo.pop() {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for e in entries.flatten() {
            let Ok(ty) = e.file_type() else { continue };
            if ty.is_dir() && depth < 5 {
                todo.push((e.path(), depth + 1))
            } else if ty.is_file()
                && e.file_name() == "SKILL.md"
                && e.metadata().is_ok_and(|m| m.len() <= 1024 * 1024)
                && let Ok(text) = fs::read_to_string(e.path())
            {
                result.insert(e.path(), metadata(&text));
            }
        }
    }
    result
}
pub const GUIDES: [(&str, &str); 2] = [
    ("mcp", "Inspect project MCP registrations"),
    ("skills", "List and review installed skills"),
];
pub fn guide(topic: &str, local_host_policy: Option<bool>) -> Option<String> {
    let mut text = match topic {
        "mcp" => "Inspect registrations with `vibe mcp --help`.",
        "skills" => "Run `vibe skill list` and `vibe skill status` before making changes.",
        _ => return None,
    }
    .to_owned();
    if local_host_policy == Some(true) && topic == "skills" {
        text.push_str("\nReview the local host policy before distributing skill packages.")
    }
    Some(text)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn collisions_and_metadata() {
        assert!(validate_paths(&["Docs".into(), "docs/a".into()]).is_err());
        assert!(validate_paths(&["docs-extra".into(), "docs/a".into()]).is_ok());
        let m = metadata(
            "---\rdescription: >-\r  first\r  second\rdisable-model-invocation: TRUE\r---\r~~~\r# bad\r~~~\r# good",
        );
        assert_eq!(m.name, "good");
        assert_eq!(m.description, "first second");
        assert!(m.manual);
    }
}
