#![deny(unsafe_code)]
use std::ops::Range;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Direct,
    WorkingDirectory,
    Repository,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Location {
    pub path: String,
    pub line: Option<u32>,
    pub column: Option<u32>,
    pub origin: Origin,
}
use Origin::*;
fn number(s: &str) -> Option<u32> {
    s.trim_start()
        .split(|c: char| !c.is_ascii_digit())
        .next()?
        .parse()
        .ok()
        .filter(|n| *n > 0)
}
fn decode(s: &str) -> Option<String> {
    let mut b = vec![];
    let mut it = s.bytes();
    while let Some(x) = it.next() {
        if x == b'%' {
            b.push(
                ((it.next()? as char).to_digit(16)? * 16 + (it.next()? as char).to_digit(16)?)
                    as u8,
            )
        } else {
            b.push(x)
        }
    }
    String::from_utf8(b)
        .ok()
        .filter(|s| !s.chars().any(char::is_control))
}
pub fn parse(raw: &str) -> Option<Location> {
    let mut token = raw.trim_matches(['"', '\'', '`', '<', '>', ',', ';']);
    let uri = token.starts_with("file:");
    if uri {
        let full = token;
        token = token.strip_prefix("file:/")?;
        token = if let Some(local) = token.strip_prefix("/localhost/") {
            &token[token.len() - local.len() - 1..]
        } else if token.starts_with("//") {
            &token[1..]
        } else {
            &full[5..]
        };
    }
    let mut line = None;
    let mut column = None;
    if !uri
        && let Some((program, rest)) = token.split_once(':')
        && program.len() > 1
        && !program.contains(['.', '/', '\\'])
        && !rest.starts_with(':')
        && (rest.contains('.') || rest.contains('/'))
    {
        token = rest
    }
    for (i, c) in token.char_indices() {
        if i == 0 || !matches!(c, ':' | '(' | '[') {
            continue;
        }
        let rest = &token[i + 1..];
        if rest.starts_with(':') {
            token = &token[..i];
            break;
        }
        if let Some(n) = number(rest) {
            line = Some(n);
            column = rest
                .split_once([':', ',', '.'])
                .and_then(|(_, v)| number(v));
            token = &token[..i];
            break;
        }
    }
    token = token.trim_end_matches(['*', '@', ':', ')', ']', ',']);
    if token.is_empty()
        || token.chars().all(|c| "./\\".contains(c) || c.is_numeric())
        || token.contains("://")
        || token.chars().any(char::is_control)
    {
        return None;
    }
    if !token.contains(['/', '\\']) {
        let n = token.chars().count();
        if !matches!(
            token,
            "Makefile"
                | "Dockerfile"
                | "LICENSE"
                | "README"
                | "Cargo.lock"
                | "Justfile"
                | "Gemfile"
        ) && (!(2..=120).contains(&n)
            || !token.contains('.')
            || token.ends_with('.')
            || token.contains(['@', ':'])
            || token
                .trim_start_matches('.')
                .split('.')
                .next()?
                .chars()
                .count()
                > 100)
        {
            return None;
        }
    }
    Some(Location {
        path: if uri { decode(token)? } else { token.into() },
        line,
        column,
        origin: if token.starts_with(['$', '@']) {
            WorkingDirectory
        } else {
            Direct
        },
    })
}
/// Normalization is supplied by the host; containment is component-based.
pub fn contained(
    root: &std::path::Path,
    cwd: &std::path::Path,
    path: &str,
    fold: impl Fn(&str) -> String,
) -> Option<std::path::PathBuf> {
    use std::path::Component;
    let mut out = root.to_owned();
    let joined = cwd.join(fold(path));
    for c in joined.strip_prefix(root).ok()?.components() {
        match c {
            Component::Normal(x) => out.push(x),
            Component::CurDir => (),
            Component::ParentDir if out != root => {
                out.pop();
            }
            _ => return None,
        }
    }
    Some(out)
}
pub fn candidates(s: &str, mask: &mut [bool]) -> Vec<(Range<usize>, Location)> {
    let mut out = vec![];
    let mut repo = |p: &str, path: String| {
        if let Some(mut f) = parse(&path) {
            f.origin = Repository;
            let i = p.as_ptr() as usize - s.as_ptr() as usize;
            out.push((i..i + p.len(), f))
        }
    };
    if let Some((a, b)) = s
        .strip_prefix("Binary files a/")
        .and_then(|v| v.strip_suffix(" differ"))
        .and_then(|v| v.split_once(" and b/"))
    {
        repo(a, a.into());
        repo(b, b.into());
        return out;
    }
    for prefix in [
        "rename from ",
        "rename to ",
        "copy from ",
        "copy to ",
        "--- a/",
        "+++ b/",
    ] {
        if let Some(p) = s.strip_prefix(prefix) {
            repo(p, p.into());
            return out;
        }
    }
    if let Some((a, b)) = s
        .strip_prefix("diff --git a/")
        .and_then(|s| s.split_once(" b/"))
    {
        repo(a, a.into());
        repo(b, b.into());
        return out;
    }
    if let Some((pre, t)) = s.split_once('{')
        && let Some((inside, post)) = t.split_once('}')
        && let Some((a, b)) = inside.split_once(" => ")
    {
        for x in [a, b] {
            repo(x, format!("{pre}{x}{post}"))
        }
        return out;
    }
    for (start, stop) in [("(<file:", ">"), ("(file:", ")"), ("\"", "\""), ("'", "'")] {
        let mut cursor = 0;
        while let Some(idx) = s[cursor..].find(start) {
            let i = cursor + idx + if start.starts_with("(<") { 2 } else { 1 };
            let Some(n) = s[i..].find(stop) else { break };
            let j = i + n;
            cursor = j + 1;
            if mask[i..j].contains(&true) {
                continue;
            }
            let text = &s[i..j];
            mask[i..j].fill(true);
            if text.contains('@') && text.contains(':') || start == "(file:" && text.contains(' ') {
                continue;
            }
            if let Some(mut f) = parse(text) {
                if let Some(n) = s[cursor..]
                    .strip_prefix(", line ")
                    .or_else(|| s[cursor..].strip_prefix(", lineno "))
                    .and_then(number)
                {
                    f.line = Some(n)
                }
                out.push((i..j, f))
            }
        }
    }
    for explicit in [true, false] {
        for word in s.split_whitespace() {
            let mut w = word.trim_start_matches(['(', '<', '"', '\'', '`']);
            if w.is_empty() {
                continue;
            }
            if let Some((_, tail)) = w.split_once('@')
                && let Some((h, p)) = tail.rsplit_once(':')
            {
                if matches!(h, "workspace" | "link" | "portal" | "patch" | "file") {
                    w = p
                } else if p.starts_with("~/") && p.ends_with('$') {
                    w = p.trim_end_matches('$')
                } else {
                    continue;
                }
            }
            let i = w.as_ptr() as usize - s.as_ptr() as usize;
            let mut j = i + w.len();
            if mask[i..j].contains(&true) {
                continue;
            }
            if w.ends_with(',')
                && w.contains(['[', '('])
                && let Some(k) = s[j..].find([']', ')'])
                && k < 12
            {
                j += k + 1;
                w = &s[i..j]
            }
            if explicit != w.contains(['/', '\\']) {
                continue;
            }
            let Some(f) = parse(w) else { continue };
            if w.contains("::") && !w.starts_with("\\") {
                j = i + w.find("::").unwrap()
            }
            mask[i..j].fill(true);
            if explicit
                && !w.starts_with("file:")
                && let Some(next) = s[j..].split_whitespace().next()
                && next.contains('.')
                && !next.contains("://")
            {
                let end = next.as_ptr() as usize - s.as_ptr() as usize + next.len();
                let mut guess = f.clone();
                guess.path = s[i..end].into();
                guess.origin = WorkingDirectory;
                out.push((i..end, guess))
            }
            if let Some((k, _)) = w
                .char_indices()
                .find(|(_, c)| ('\u{4e00}'..='\u{9fff}').contains(c))
                && let Some(mut cut) = parse(&w[..k])
            {
                cut.origin = WorkingDirectory;
                out.push((i..i + k, cut))
            }
            out.push((i..j, f));
        }
    }
    out
}
#[test]
fn tools() {
    for (s, p, l, c) in [
        ("psql:seed.sql:3:", "seed.sql", 3, None),
        ("file:/tmp/a.ts:4", "/tmp/a.ts", 4, None),
        ("src/a.ts[12, 5]:", "src/a.ts", 12, Some(5)),
        ("/tmp/a.py(5)main()", "/tmp/a.py", 5, None),
        ("x.rs:2.4:", "x.rs", 2, Some(4)),
    ] {
        let f = parse(s).unwrap();
        assert_eq!((f.path.as_str(), f.line, f.column), (p, Some(l), c))
    }
}
#[test]
fn exclusions() {
    for s in [
        ". ..",
        "std::vector<int>",
        "scp user@build_host:/etc/hosts",
        r#"scp "user@[::1]:/tmp/my app.log" ."#,
        "[x](file:///tmp/my docs/a.md)",
    ] {
        assert!(candidates(s, &mut vec![false; s.len()]).is_empty(), "{s}")
    }
    for (s, p) in [
        ("[x](<file:///tmp/my docs/a.md>)", "/tmp/my docs/a.md"),
        ("test.py::Case", "test.py"),
        ("pkg@workspace:packages/pkg", "packages/pkg"),
        ("Binary files a/a.png and b/b.png differ", "a.png"),
    ] {
        assert_eq!(candidates(s, &mut vec![false; s.len()])[0].1.path, p)
    }
}
