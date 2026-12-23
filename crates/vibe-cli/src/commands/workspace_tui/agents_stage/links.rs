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
pub fn at(g: &Grid, x: usize, y: usize) -> Option<String> {
    let row = g.rows.get(y)?;
    if let Some(link) = &row.cells.get(x)?.link {
        return Some(link.to_string());
    }
    let mut start = y;
    while start > 0 && g.rows[start - 1].wrapped {
        start -= 1
    }
    let mut text = String::new();
    for (i, r) in g.rows.iter().enumerate().skip(start) {
        for (j, c) in r.cells.iter().enumerate() {
            if c.continuation {
                continue;
            }
            if c.text.is_empty() || c.text.trim().is_empty() {
                if (i, j) >= (y, x) {
                    return (!text.is_empty()).then_some(text);
                }
                text.clear()
            } else {
                text.push_str(&c.text)
            }
        }
        if !r.wrapped {
            break;
        }
    }
    (!text.is_empty()).then_some(text)
}
pub fn resolve(raw: &str, cwd: &Path, root: &Path, slot: u32) -> Option<Target> {
    let s = raw.trim_matches(['"', '\'', '(', ')', '<', '>', ',', ';']);
    if s.is_empty() || s.chars().any(char::is_control) {
        return None;
    }
    if s.starts_with("https://") || s.starts_with("http://") {
        return Some(Target::Browser(s.into()));
    }
    if s.contains("://") {
        return None;
    }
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
    if !name.contains(['/', '\\', '.']) && name == s {
        return None;
    }
    let path = if let Some(p) = name.strip_prefix("a/").or_else(|| name.strip_prefix("b/"))
        && cwd.starts_with(root)
    {
        root.join(p)
    } else if name.starts_with('/') && name.as_bytes().get(2) == Some(&b':') {
        PathBuf::from(&name[1..])
    } else {
        cwd.join(name)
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
