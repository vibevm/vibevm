//! Bounded declaration grammars; tokens borrow the original bytes, including quoted names.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-F-KIRO-AND-SCHEMAS");
use super::{ImportPreview, Source};
use serde_json::json;
use std::collections::BTreeSet;

fn lex(mut s: &str, sql: bool) -> Vec<&str> {
    let mut tokens = Vec::new();
    while !s.trim_start().is_empty() {
        s = s.trim_start();
        if s.starts_with(if sql { "--" } else { "//" }) {
            s = s.split_once('\n').map_or("", |(_, rest)| rest);
            continue;
        }
        if let Some(comment) = s.strip_prefix("/*") {
            if let Some((_, rest)) = comment.split_once("*/") {
                s = rest;
                continue;
            }
            tokens.push(s);
            break;
        }
        let mut chars = s.char_indices();
        let Some((_, c)) = chars.next() else { break };
        let end = if matches!(c, '\'' | '"') {
            let mut end = s.len();
            while let Some((i, next)) = chars.next() {
                if !sql && next == '\\' {
                    chars.next();
                } else if next == c {
                    if sql && chars.clone().next().is_some_and(|(_, x)| x == c) {
                        chars.next();
                    } else {
                        end = i + 1;
                        break;
                    }
                }
            }
            end
        } else if c.is_ascii_alphanumeric() || c == '_' {
            chars
                .find(|(_, x)| !(x.is_ascii_alphanumeric() || *x == '_'))
                .map_or(s.len(), |(i, _)| i)
        } else {
            c.len_utf8()
        };
        let (token, rest) = s.split_at(end);
        tokens.push(token);
        s = rest;
    }
    tokens
}
fn ident(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}
fn sql_name(s: &str) -> bool {
    ident(s) || s.len() > 2 && s.starts_with('"') && s.ends_with('"')
}
// Return the first top-level terminator, never delimiters inside literals or nested groups.
fn split_at(t: &[&str], ends: &[&str]) -> Option<usize> {
    let mut stack = Vec::new();
    for (i, &v) in t.iter().enumerate() {
        match v {
            "(" => stack.push(")"),
            "{" => stack.push("}"),
            ")" | "}" if stack.pop() != Some(v) => return None,
            _ => (),
        }
        if stack.is_empty() && ends.contains(&v) {
            return Some(i);
        }
    }
    None
}
impl<'a> Source<'a> {
    fn span(&self, tokens: &[&str]) -> &'a str {
        let (Some(first), Some(last)) = (tokens.first(), tokens.last()) else {
            return &self.text[..0];
        };
        let offset = |s: &str| s.as_ptr() as usize - self.text.as_ptr() as usize;
        &self.text[offset(first)..offset(last) + last.len()]
    }
}
fn group<'a, 's>(t: &mut &'a [&'s str]) -> Option<&'a [&'s str]> {
    if t.first() != Some(&"(") {
        return None;
    }
    let end = split_at(t, &[")"])?;
    let body = &t[1..end];
    *t = &t[end + 1..];
    Some(body)
}
fn names(t: &[&str]) -> bool {
    !t.len().is_multiple_of(2)
        && t.iter()
            .enumerate()
            .all(|(i, s)| if i % 2 == 0 { sql_name(s) } else { *s == "," })
}
fn eat(t: &mut &[&str], words: &[&str]) -> bool {
    if t.len() < words.len() || !t.iter().zip(words).all(|(a, b)| a.eq_ignore_ascii_case(b)) {
        return false;
    }
    *t = &t[words.len()..];
    true
}
// Return one constraint and, for REFERENCES, the exact unverified reference span.
fn constraint<'a, 's>(
    t: &mut &'a [&'s str],
    table: bool,
) -> Option<(&'static str, Option<&'a [&'s str]>)> {
    let kind = if eat(t, &["PRIMARY", "KEY"]) {
        "primary key"
    } else if eat(t, &["UNIQUE"]) {
        "unique"
    } else if table && eat(t, &["FOREIGN", "KEY"]) {
        "foreign key"
    } else if eat(t, &["CHECK"]) {
        return (!group(t)?.is_empty()).then_some(("check", None));
    } else if !table && eat(t, &["NOT", "NULL"]) {
        return Some(("not null", None));
    } else if !table && eat(t, &["NULL"]) {
        return Some(("null", None));
    } else if !table
        && t.first()
            .is_some_and(|v| v.eq_ignore_ascii_case("references"))
    {
        "foreign key"
    } else {
        return None;
    };
    if table && !names(group(t)?) {
        return None;
    }
    if kind != "foreign key" {
        return Some((kind, None));
    }
    let start = *t;
    if !eat(t, &["REFERENCES"]) {
        return None;
    }
    let (name, rest) = t.split_first()?;
    if !sql_name(name) {
        return None;
    }
    *t = rest;
    if t.first() == Some(&"(") && !names(group(t)?) {
        return None;
    }
    Some((kind, Some(&start[..start.len() - t.len()])))
}
fn column(src: &Source, out: &mut ImportPreview, table: &str, part: &[&str]) -> Option<()> {
    let mut tail = part;
    let named = eat(&mut tail, &["CONSTRAINT"]);
    if named {
        let (name, rest) = tail.split_first()?;
        if !sql_name(name) {
            return None;
        }
        tail = rest;
    }
    let is_constraint = tail.first().is_some_and(|v| {
        ["PRIMARY", "FOREIGN", "UNIQUE", "CHECK"]
            .iter()
            .any(|k| v.eq_ignore_ascii_case(k))
    });
    let mut decl = json!({"table":table});
    let id = if is_constraint {
        table.to_owned()
    } else {
        let [name, ty, rest @ ..] = tail else {
            return None;
        };
        if named || !sql_name(name) || !ident(ty) {
            return None;
        }
        tail = rest;
        if tail.first() == Some(&"(") {
            let params = group(&mut tail)?;
            if !matches!(params,[a] if a.parse::<u32>().is_ok())
                && !matches!(params,[a,",",b] if a.parse::<u32>().is_ok() && b.parse::<u32>().is_ok())
            {
                return None;
            }
        }
        decl["column"] = json!(name);
        decl["type"] = json!(src.span(&part[1..part.len() - tail.len()]));
        format!("{table}.{name}")
    };
    let mut constraints = Vec::new();
    let mut refs = Vec::new();
    while !tail.is_empty() {
        let before = tail;
        let (kind, reference) = constraint(&mut tail, is_constraint)?;
        if is_constraint && !tail.is_empty() {
            return None;
        }
        constraints.push(json!({"kind":kind,"body":src.span(&before[..before.len()-tail.len()])}));
        refs.extend(reference);
    }
    decl["constraints"] = json!(constraints);
    src.boundary(out, src.span(part), &id, decl);
    for r in refs {
        src.unknown(out, src.span(r), "unresolved reference");
    }
    Some(())
}
fn sql(src: &Source, out: &mut ImportPreview, mut t: &[&str]) -> Option<()> {
    let header = t.get(..3)?;
    if !eat(&mut t, &["CREATE", "TABLE"]) {
        return None;
    }
    let (table, mut tail) = t.split_first()?;
    let mut body = group(&mut tail)?;
    if !sql_name(table) || tail != [";"] || body.is_empty() {
        return None;
    }
    src.boundary(out, src.span(header), table, json!({"table":table}));
    loop {
        let n = split_at(body, &[","]).unwrap_or(body.len());
        if n == 0 {
            return None;
        }
        if column(src, out, table, &body[..n]).is_none() {
            src.unknown(out, src.span(&body[..n]), "unsupported table declaration");
        }
        if n == body.len() {
            break;
        }
        body = &body[n + 1..];
    }
    Some(())
}
fn proto(src: &Source, out: &mut ImportPreview, t: &[&str], known: &BTreeSet<&str>) -> Option<()> {
    if matches!(t, ["syntax", "=", "\"proto3\"" | "\"proto2\"", ";"]) {
        return Some(());
    }
    let [
        kind @ ("message" | "service"),
        owner,
        "{",
        mut_body @ ..,
        "}",
    ] = t
    else {
        return None;
    };
    if !ident(owner) {
        return None;
    }
    src.boundary(out, src.span(&t[..2]), owner, json!({*kind:owner}));
    let mut body = mut_body;
    while !body.is_empty() {
        let n = split_at(body, &[";", "}"]).map_or(body.len(), |i| i + 1);
        let (part, rest) = body.split_at(n);
        body = rest;
        let (name, decl, refs) = match (*kind, part) {
            ("message", [ty, name, "=", num, ";"])
                if ident(ty) && ident(name) && num.parse::<u32>().is_ok_and(|n| n > 0) =>
            {
                (
                    *name,
                    json!({"message":owner,"field":name,"type":ty,"number":num.parse::<u32>().ok()}),
                    vec![*ty],
                )
            }
            ("service", ["rpc", name, "(", req, ")", "returns", "(", ret, ")", ";"])
                if ident(name) && ident(req) && ident(ret) =>
            {
                (
                    *name,
                    json!({"service":owner,"rpc":name,"request":req,"return":ret}),
                    vec![*req, *ret],
                )
            }
            _ => {
                src.unknown(out, src.span(part), "unsupported protobuf declaration");
                continue;
            }
        };
        src.boundary(out, src.span(part), &format!("{owner}.{name}"), decl);
        for r in refs.into_iter().filter(|r| !known.contains(r)) {
            src.unknown(out, r, "unresolved reference");
        }
    }
    Some(())
}
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-F-KIRO-AND-SCHEMAS"
)]
pub(super) fn read(src: &Source, out: &mut ImportPreview) {
    let is_sql = src.path.ends_with(".sql");
    let first = (out.candidates.len(), out.diagnostics.len());
    let tokens = lex(src.text, is_sql);
    let mut t = tokens.as_slice();
    let mut declarations = Vec::new();
    while !t.is_empty() {
        let ends: &[_] = if is_sql { &[";"] } else { &[";", "}"] };
        // A SQL statement ends at the unquoted semicolon, even if its parentheses are broken.
        let end = if is_sql {
            t.iter().position(|v| *v == ";")
        } else {
            split_at(t, ends)
        };
        let Some(i) = end else {
            let start = t[0].as_ptr() as usize - src.text.as_ptr() as usize;
            src.unknown(out, &src.text[start..], "unclosed or malformed declaration");
            break;
        };
        let (part, rest) = t.split_at(i + 1);
        declarations.push(part);
        t = rest;
    }
    let known = declarations.iter().filter_map(|t| match *t {["message",name,"{",..,"}"] if ident(name) => Some(*name), _=>None})
        .chain("double float int32 int64 uint32 uint64 sint32 sint64 fixed32 fixed64 sfixed32 sfixed64 bool string bytes".split_whitespace()).collect();
    for part in declarations {
        let checkpoint = (out.candidates.len(), out.diagnostics.len());
        if (if is_sql {
            sql(src, out, part)
        } else {
            proto(src, out, part, &known)
        })
        .is_none()
        {
            out.candidates.truncate(checkpoint.0);
            out.diagnostics.truncate(checkpoint.1);
            src.unknown(out, src.span(part), "unsupported or malformed declaration");
        }
    }
    let beginnings: Vec<_> = std::iter::once(0)
        .chain(src.text.match_indices('\n').map(|(i, _)| i + 1))
        .collect();
    for row in out.candidates[first.0..]
        .iter_mut()
        .chain(&mut out.diagnostics[first.1..])
    {
        if let Some((lo, hi)) = row["locator"]
            .as_str()
            .and_then(|s| s.rsplit_once(":B"))
            .and_then(|(_, s)| s.split_once("-B"))
            && let (Ok(lo), Ok(hi)) = (lo.parse::<usize>(), hi.parse::<usize>())
        {
            row["start_line"] = json!(beginnings.partition_point(|&n| n <= lo));
            row["end_line"] = json!(beginnings.partition_point(|&n| n < hi));
        }
    }
}
