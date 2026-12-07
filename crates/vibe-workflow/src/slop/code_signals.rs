//! Lexical Rust observations; literals and comments cannot supply syntax.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-OBSERVATIONAL-TELEMETRY");
use super::*;
fn ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}
fn tokens(mut s: &str) -> Option<Vec<&str>> {
    let mut out = vec![];
    let mut stack = vec![];
    while !s.is_empty() {
        let c = s.chars().next()?;
        let n = if c.is_whitespace() {
            c.len_utf8()
        } else if s.starts_with("//") {
            s.find('\n').unwrap_or(s.len())
        } else if s.starts_with("/*") {
            let (mut depth, mut i) = (1, 2);
            while depth > 0 {
                let t = s.get(i..)?;
                if t.starts_with("/*") {
                    depth += 1;
                    i += 2
                } else if t.starts_with("*/") {
                    depth -= 1;
                    i += 2
                } else {
                    i += t.chars().next()?.len_utf8()
                }
            }
            i
        } else {
            let raw = s
                .strip_prefix("br")
                .or_else(|| s.strip_prefix('r'))
                .and_then(|t| {
                    let h = t.len() - t.trim_start_matches('#').len();
                    t[h..]
                        .starts_with('"')
                        .then_some((s.len() - t.len() + h + 1, h))
                });
            let n = if let Some((start, h)) = raw {
                let end = format!("\"{}", "#".repeat(h));
                start + s[start..].find(&end)? + end.len()
            } else if c == '"' || c == '\'' {
                let mut it = s.char_indices().skip(1);
                let mut escaped = false;
                if c == '\''
                    && s[1..].starts_with(ident)
                    && !s[1..].trim_start_matches(ident).starts_with('\'')
                {
                    1
                } else {
                    it.find_map(|(i, k)| {
                        if escaped {
                            escaped = false;
                            None
                        } else if k == '\\' {
                            escaped = true;
                            None
                        } else {
                            (k == c).then_some(i + 1)
                        }
                    })?
                }
            } else if ident(c) {
                s.len() - s.trim_start_matches(ident).len()
            } else {
                c.len_utf8()
            };
            match c {
                '(' => stack.push(')'),
                '{' => stack.push('}'),
                '[' => stack.push(']'),
                ')' | '}' | ']' if stack.pop() != Some(c) => return None,
                _ => (),
            }
            out.push(&s[..n]);
            n
        };
        s = &s[n..];
    }
    stack.is_empty().then_some(out)
}
struct Function {
    hit: Hit,
    test: bool,
    ignored: bool,
    forward: bool,
    mock_only: bool,
}
fn scan(path: &str, src: &str, out: &mut Vec<Function>) -> Option<()> {
    let t = tokens(src)?;
    let mut start = 0;
    for (i, &word) in t.iter().enumerate() {
        if matches!(word, ";" | "{" | "}") {
            start = i + 1
        }
        if word != "fn" {
            continue;
        }
        let name = *t.get(i + 1)?;
        if !name.starts_with(ident) {
            return None;
        }
        let open = i + t[i..].iter().position(|k| matches!(*k, "{" | ";"))?;
        if t[open] == ";" {
            continue;
        }
        let mut depth = 1;
        let end = open
            + 1
            + t[open + 1..].iter().position(|k| {
                match *k {
                    "{" => depth += 1,
                    "}" => depth -= 1,
                    _ => (),
                }
                depth == 0
            })?;
        let attr = |key| {
            t[start..i]
                .windows(4)
                .any(|w| w == ["#", "[", key, "]"] || w == ["#", "[", key, "="])
        };
        let offset = |s: &str| s.as_ptr() as usize - src.as_ptr() as usize;
        let body = &src[offset(t[open])..offset(t[end]) + 1];
        let expr = &t[open + 1..end];
        let forward = expr
            .first()
            .is_some_and(|s| s.starts_with(ident) && *s != name)
            && expr.get(1) == Some(&"(")
            && expr.last() == Some(&")")
            && expr[2..expr.len() - 1]
                .iter()
                .all(|s| *s == "," || s.chars().all(ident));
        let is_test = attr("test");
        out.push(Function {
            hit: Hit::new(
                path,
                offset(body),
                body,
                name,
                &format!("{path}:{name}@{}", offset(name)),
            ),
            test: is_test,
            ignored: attr("ignore"),
            forward,
            mock_only: is_test && super::test_signals::mock_only(expr),
        });
    }
    Some(())
}
pub(super) fn measure(out: &mut Output<'_>, files: Option<&Files>) {
    let mut inventory = vec![];
    let ok = files.and_then(|fs| {
        if fs.keys().any(|p| {
            matches!(
                p.rsplit_once('.').map(|(_, ext)| ext),
                Some("ts" | "js" | "py" | "go" | "java" | "c" | "cpp")
            )
        }) {
            return None;
        }
        for (p, s) in fs {
            if p.rsplit_once('.').map(|(_, ext)| ext) == Some("rs") {
                scan(p, s, &mut inventory)?;
            }
        }
        Some(())
    });
    for (metric, test) in [
        ("identical-functions", false),
        ("forwarding-functions", false),
        ("duplicate-test-bodies", true),
        ("ignored-tests", true),
        ("mock-only-tests", true),
    ] {
        let all: Vec<_> = inventory.iter().filter(|f| f.test == test).collect();
        let duplicate = matches!(metric, "identical-functions" | "duplicate-test-bodies");
        let groups = duplicate.then(|| {
            let mut g = BTreeMap::new();
            for f in &all {
                *g.entry(&f.hit.passage).or_insert(0usize) += 1;
            }
            g
        });
        let mut seen = BTreeSet::new();
        let mut hits = vec![];
        let mut n = 0;
        for f in &all {
            if match metric {
                "forwarding-functions" => f.forward,
                "ignored-tests" => f.ignored,
                "mock-only-tests" => f.mock_only,
                _ => groups
                    .as_ref()
                    .and_then(|g| g.get(&f.hit.passage))
                    .is_some_and(|c| *c > 1),
            } {
                hits.push(f.hit.clone());
                n += usize::from(!duplicate || !seen.insert(&f.hit.passage));
            }
        }
        out.add(
            metric,
            out.scope,
            if test { "all-tests" } else { "all-functions" },
            if test { "tests" } else { "functions" },
            ok.map(|()| (n, all.len(), hits)),
            "incomplete inventory or inapplicable source syntax",
        );
    }
}
