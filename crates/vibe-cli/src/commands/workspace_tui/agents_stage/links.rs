#![deny(unsafe_code)]
use std::path::{Path, PathBuf};
use vibe_agents::term::Grid;
#[derive(Debug, PartialEq)]
pub enum Target {
    Browser(String),
    Editor {
        path: PathBuf,
        line: usize,
        column: usize,
        return_slot: u32,
    },
}
use vibe_agents::term::links::{Target as Link, file, scanner, url};

#[cfg(test)]
pub fn at(g: &Grid, x: usize, y: usize) -> Option<String> {
    at_in(g, x, y, Path::new(""), Path::new(""))
}

pub(super) fn at_in(g: &Grid, mut x: usize, y: usize, cwd: &Path, root: &Path) -> Option<String> {
    let root = if root.as_os_str().is_empty() {
        cwd
    } else {
        root
    };
    let cells = &g.rows.get(y)?.cells;
    while cells.get(x)?.continuation {
        x = x.checked_sub(1)?;
    }
    let cell = &cells[x];
    // Keep explicit mail diagnostics and let the host ask about network shares.
    if let Some(uri) = &cell.link
        && (is_mail(uri) || uri.starts_with(r"\\") || uri.starts_with("//"))
    {
        return Some(uri.to_string());
    }
    let pos = (y, x);
    for link in scanner::scan(g, &Default::default()) {
        if !(link.start..=link.end).contains(&pos) {
            continue;
        }
        // Inclusive grid spans also cover the padding and borders between rows.
        if link.start.0 != link.end.0 && cell.link.is_none() {
            let is_frame = |i: usize| matches!(cells[i].text.as_str(), "│" | "┃" | "|");
            let nonblank = |c: &vibe_agents::term::Cell| !c.text.trim().is_empty();
            let left = cells.iter().position(nonblank)?;
            let right = cells.iter().rposition(nonblank)?;
            if x < left
                || x > right
                || (is_frame(left)
                    && is_frame(right)
                    && (cells[left + 1..x + 1].iter().all(|c| !nonblank(c))
                        || cells[x..right].iter().all(|c| !nonblank(c))))
            {
                return None;
            }
        }
        match link.target {
            Link::Web(u) | Link::Mail(u) => return Some(u),
            Link::File(f) => {
                let mut raw = f.path;
                // The file parser can interpret a rejected scheme as a diagnostic
                // prefix and emit the remaining //authority as a network path.
                let (row, col) = link.start;
                if raw.starts_with("//")
                    && g.rows[row].cells[col].text != "/"
                    && cell.link.is_none()
                {
                    continue;
                }
                match f.origin {
                    // Keep the repository origin across the string-based menu boundary.
                    file::Origin::Repository => raw = root.join(raw).to_str()?.to_owned(),
                    file::Origin::WorkingDirectory => {
                        if raw.starts_with(['/', '\\'])
                            || !contained(root, &cwd.join(&raw)).is_some_and(|p| p.is_file())
                        {
                            continue;
                        }
                    }
                    file::Origin::Direct => (),
                }
                if let Some(n) = f.line {
                    raw.push_str(&format!(":{n}"));
                    if let Some(c) = f.column {
                        raw.push_str(&format!(":{c}"));
                    }
                }
                return Some(raw);
            }
        }
    }
    None
}

// A folded key locates an alternative spelling; it never grants access to a
// distinct existing sibling. Rebase onto the trusted spelling before inspection.
fn rebase(root: &Path, path: &Path) -> Option<PathBuf> {
    if path.starts_with(root) {
        return Some(path.into());
    }
    let mut parts = path.components();
    let mut prefix = PathBuf::new();
    for expected in root.components() {
        let actual = parts.next()?;
        if actual != expected
            && vibe_safefs::identity_key(actual.as_os_str().to_str()?)
                != vibe_safefs::identity_key(expected.as_os_str().to_str()?)
        {
            return None;
        }
        prefix.push(actual);
    }
    match prefix.symlink_metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        Ok(_) if prefix.canonicalize().ok()? == root.canonicalize().ok()? => (),
        _ => return None,
    }
    Some(root.join(parts.as_path()))
}

pub(super) fn contained(root: &Path, path: &Path) -> Option<PathBuf> {
    let path = rebase(root, path)?;
    file::contained(
        root,
        root,
        path.strip_prefix(root).ok()?.to_str()?,
        str::to_owned,
    )
}

impl super::Session {
    pub(super) fn link_root(&self) -> &Path {
        if self.root.as_os_str().is_empty() {
            &self.cwd
        } else {
            &self.root
        }
    }
}

// Files opens the parent and focuses the leaf. Do not follow a refused leaf.
pub(super) fn reveal_path(root: &Path, path: &Path) -> Option<PathBuf> {
    let path = contained(root, path)?;
    let parent = path.parent()?.canonicalize().ok()?;
    if !parent.starts_with(root.canonicalize().ok()?) || !parent.is_dir() {
        return None;
    }
    Some(parent.join(path.file_name()?))
}

pub fn resolve(raw: &str, cwd: &Path, root: &Path, slot: u32) -> Option<Target> {
    if url::scheme(raw) {
        let (span, target) = url::scan(raw).into_iter().next()?;
        return (span.start == 0).then_some(Target::Browser(target));
    }
    let s = raw.trim_matches(['"', '\'', '(', ')', '<', '>', ',', ';']);
    if is_mail(s) {
        return valid_mail(s).then(|| Target::Browser(format!("mailto:{}", &s[7..])));
    }
    if s.is_empty() || s.chars().any(char::is_control) {
        return None;
    }
    if url::scheme(s) {
        return resolve(s, cwd, root, slot);
    }
    if s.contains("://") {
        return None;
    }
    let root = if root.as_os_str().is_empty() {
        cwd
    } else {
        root
    };
    let number = |s: &str| s.parse::<usize>().ok().filter(|n| *n > 0);
    let (mut name, mut line, mut column) = (s, 1, 1);
    if let Some((a, n)) = s.rsplit_once(':')
        && let Some(last) = number(n)
    {
        name = a;
        line = last;
        if let Some((b, n)) = a.rsplit_once(':')
            && let Some(first) = number(n)
        {
            name = b;
            line = first;
            column = last
        }
    }
    if !name.contains(['/', '\\', '.']) && name == s && file::parse(name).is_none() {
        return None;
    }
    let path = if let Some(p) = name.strip_prefix("a/").or_else(|| name.strip_prefix("b/"))
        && contained(root, cwd).is_some()
    {
        root.join(p)
    } else if name.starts_with('/') && name.as_bytes().get(2) == Some(&b':') {
        PathBuf::from(&name[1..])
    } else {
        cwd.join(name)
    };
    let path = if name.starts_with(r"\\") || name.starts_with("//") {
        path
    } else {
        rebase(root, &path).unwrap_or(path)
    };
    Some(Target::Editor {
        path,
        line,
        column,
        return_slot: slot,
    })
}
#[test]
fn navigation() {
    assert_eq!(
        resolve(
            "a/src/test.rs:88:5",
            Path::new("/repo/sub"),
            Path::new("/repo"),
            2
        ),
        Some(Target::Editor {
            path: "/repo/src/test.rs".into(),
            line: 88,
            column: 5,
            return_slot: 2
        })
    );
    assert!(resolve("javascript://bad", Path::new("/"), Path::new("/"), 1).is_none())
}

pub fn is_mail(raw: &str) -> bool {
    raw.get(..7)
        .is_some_and(|s| s.eq_ignore_ascii_case("mailto:"))
}
pub fn valid_mail(raw: &str) -> bool {
    if !is_mail(raw) || raw.len() > 2048 {
        return false;
    }
    let mut address = &raw[7..];
    if let Some((to, query)) = address.split_once('?') {
        if query
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || "#\"'`<>\\".contains(c))
            || !query
                .split('&')
                .all(|part| matches!(part.split_once('='), Some(("subject" | "body", _))))
        {
            return false;
        }
        for (i, _) in query.match_indices('%') {
            let Some(hex) = query.get(i + 1..i + 3) else {
                return false;
            };
            if !hex.bytes().all(|b| b.is_ascii_hexdigit())
                || matches!(
                    u8::from_str_radix(hex, 16),
                    Ok(0..=31 | 34 | 39 | 60 | 62 | 92 | 96 | 127)
                )
            {
                return false;
            }
        }
        address = to;
    }
    let Some((user, domain)) = address.split_once('@') else {
        return false;
    };
    !user.is_empty()
        && !user.starts_with('.')
        && !user.ends_with('.')
        && !user.contains("..")
        && user
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._+-".contains(&b))
        && domain.split('.').all(|l| {
            !l.is_empty()
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}
#[test]
fn mail() {
    assert!(valid_mail(
        "mailto:a@b.org?subject=Hello%20world&body=reply@b.org"
    ));
    for suffix in [
        "subject=%0d",
        "body=%3C",
        "body=x#y",
        "subject=x&bcc=a@b",
        "body=%",
        "body=\"x\"",
    ] {
        assert!(!valid_mail(&format!("mailto:a@b?{suffix}")));
    }
    let p = Path::new(".");
    assert!(matches!(
        resolve("mailto:x+y@example.org", p, p, 1),
        Some(Target::Browser(_))
    ));
    for addr in [
        "mailto:bad",
        "mailto:a@b,c@d",
        "mailto:a@b?cc=x@y",
        "mailto:a%0a@b",
        "mailto:x@b\r",
        "mailto:x@@y",
    ] {
        assert!(resolve(addr, p, p, 1).is_none());
    }
    assert!(!valid_mail(&format!(
        "mailto:{}@test.org",
        "x".repeat(2048)
    )));
}

#[cfg(test)]
mod pointer {
    use super::*;
    use vibe_agents::term::Terminal;
    fn grid(text: &str) -> Grid {
        let mut term = Terminal::new(80, 32, 0);
        term.feed(text.as_bytes());
        term.grid().viewport(0).into_owned()
    }
    #[test]
    fn wrapped_and_markdown_urls() {
        let p = Path::new(".");
        let g = grid(
            "│ https://en.wikipedia.org/wiki/Rust_(programming │\r\n│ _language); │\r\n│ (note) │",
        );
        let url = "https://en.wikipedia.org/wiki/Rust_(programming_language)";
        for (x, y) in [(2, 0), (7, 1), (11, 1)] {
            let raw = at(&g, x, y).unwrap();
            assert_eq!(resolve(&raw, p, p, 0), Some(Target::Browser(url.into())));
        }
        for (x, y) in [(0, 1), (1, 1), (12, 1), (3, 2), (50, 0)] {
            assert_eq!(at(&g, x, y), None);
        }
        let g = grid("[https://[::1]:90/a_(b)](https://c/d#!z)");
        assert_eq!(at(&g, 12, 0).as_deref(), Some("https://[::1]:90/a_(b)"));
        assert_eq!(at(&g, 29, 0).as_deref(), Some("https://c/d#!z"));
        let url = format!("https://a/{}", "x".repeat(2038));
        assert_eq!(at(&grid(&format!("{url};")), 4, 12), Some(url.clone()));
        assert_eq!(at(&grid(&format!("{url}x")), 4, 12), None);
    }
    #[test]
    fn file_locations_and_repository_headers() {
        let root = Path::new("/repo");
        let cwd = root.join("sub");
        for (s, x, path, line, column) in [
            ("diff --git a/old.rs b/new.rs", 24, "new.rs", 1, 1),
            ("rename from old.rs", 13, "old.rs", 1, 1),
            ("[x](<file:///repo/a b.rs>)", 20, "a b.rs", 1, 1),
            ("File \"main.rs\", line 52", 8, "sub/main.rs", 52, 1),
            ("src/main.rs:22:4", 14, "sub/src/main.rs", 22, 4),
            ("Makefile", 2, "sub/Makefile", 1, 1),
        ] {
            let raw = at_in(&grid(s), x, 0, &cwd, root).unwrap();
            assert_eq!(
                resolve(&raw, &cwd, root, 1),
                Some(Target::Editor {
                    path: root.join(path),
                    line,
                    column,
                    return_slot: 1
                }),
                "{s}"
            );
        }
    }
    #[test]
    fn folded_worktree_never_accepts_distinct_siblings_or_traversal() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("café");
        let alternate = tmp.path().join("cafe\u{301}");
        std::fs::create_dir(&root).unwrap();
        assert_eq!(
            contained(&root, &alternate.join("src/main.rs")),
            Some(root.join("src/main.rs"))
        );
        assert!(contained(&root, &alternate.join("../out")).is_none());
        assert!(contained(&root, &tmp.path().join("café-other/src")).is_none());
        for sibling in [alternate, tmp.path().join("CAFÉ")] {
            if std::fs::create_dir(&sibling).is_ok() {
                assert!(contained(&root, &sibling.join("src")).is_none());
            }
        }
    }
}
