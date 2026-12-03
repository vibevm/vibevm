//! Source-linked declarations. Byte locators use half-open ranges in the original file.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-F-KIRO-AND-SCHEMAS");
#[path = "import_proto_ddl.rs"]
mod import_proto_ddl;
use super::import_dialect::ImportPreview;
use crate::state::sha256;
use serde_json::{Deserializer, Value, json};
use std::collections::BTreeSet;

pub(crate) const CHOICES: [&str; 3] = [
    "specification,implementation,verification",
    "specification,external",
    "specification",
];
pub(super) fn valid_choice(csv: &str, reference: Option<&str>) -> bool {
    CHOICES.contains(&csv)
        && if csv == "specification,external" {
            reference.is_some_and(|r| !r.trim().is_empty())
        } else {
            reference.is_none()
        }
}
pub(crate) fn supports(path: &str) -> bool {
    let Some((stem, ext)) = path.rsplit_once('.') else {
        return false;
    };
    (stem.ends_with(".openapi") && matches!(ext, "json" | "yaml" | "yml"))
        || path.ends_with(".schema.json")
        || matches!(ext, "proto" | "sql")
}
struct Source<'a> {
    path: &'a str,
    text: &'a str,
    digest: String,
}
impl Source<'_> {
    fn locator(&self, raw: &str) -> String {
        let i = raw.as_ptr() as usize - self.text.as_ptr() as usize;
        format!("{}:B{i}-B{}", self.path, i + raw.len())
    }
    fn unknown(&self, out: &mut ImportPreview, raw: &str, reason: &str) {
        out.diagnostics.push(
            json!({"code":"unknown", "reason":reason,"source_path":self.path,
            "locator":self.locator(raw),"body":raw}),
        );
    }
    fn boundary(&self, out: &mut ImportPreview, raw: &str, id: &str, declaration: Value) {
        out.candidates.push(json!({"source_path":self.path,"source_sha256":self.digest,"locator":self.locator(raw),
            "source_id":id,"origin_space":"boundary","mapping":"unresolved","title":id,"body":raw,"paragraphs":[raw.trim_end()],"declaration":declaration,
            "status":"spec/done","requires":null,"ref":null,"requires_choices":CHOICES,"target":null,
            "evidence_for":"unknown","evidence_against":"unknown","reflexion":"unknown"}));
    }
}
fn method(k: &str) -> bool {
    matches!(
        k,
        "get" | "put" | "post" | "delete" | "options" | "head" | "patch" | "trace"
    )
}
struct Member<'a> {
    key: String,
    raw: &'a str,
    value: &'a str,
}
// serde_json determines token ends (including quoted strings and nested containers).
fn members(raw: &str) -> Option<Vec<Member<'_>>> {
    let mut s = raw.trim().strip_prefix('{')?.trim_start();
    let mut rows = Vec::new();
    let mut seen = BTreeSet::new();
    while s != "}" {
        let mut keys = Deserializer::from_str(s).into_iter::<String>();
        let key = keys.next()?.ok()?;
        if !seen.insert(key.clone()) {
            return None;
        }
        let value = s[keys.byte_offset()..]
            .trim_start()
            .strip_prefix(':')?
            .trim_start();
        let mut values = Deserializer::from_str(value).into_iter::<serde::de::IgnoredAny>();
        values.next()?.ok()?;
        let (value, rest) = value.split_at(values.byte_offset());
        rows.push(Member {
            key,
            raw: &s[..s.len() - rest.len()],
            value,
        });
        s = rest.trim_start();
        if s != "}" {
            s = s.strip_prefix(',')?.trim_start();
        }
    }
    Some(rows)
}
fn read_json(src: &Source, out: &mut ImportPreview) -> Option<()> {
    let doc: Value = serde_json::from_str(src.text).ok()?;
    let root = members(src.text)?;
    if src.path.ends_with(".schema.json") {
        let required: Vec<&str> = doc
            .get("required")
            .map(serde::Deserialize::deserialize)
            .transpose()
            .ok()?
            .unwrap_or_default();
        for m in root {
            match m.key.as_str() {
                "properties" => {
                    for p in members(m.value)? {
                        let Some(fields) = members(p.value) else {
                            src.unknown(out, p.raw, "unsupported property");
                            continue;
                        };
                        let d = &doc["properties"][&p.key];
                        for f in fields {
                            match f.key.as_str() {
                                "type" if d["type"].is_string() => (),
                                "$ref" => src.unknown(out, f.raw, "unresolved reference"),
                                _ => src.unknown(out, f.raw, "unsupported member declaration"),
                            }
                        }
                        src.boundary(out,p.raw,&p.key,json!({"property":p.key,"type":d["type"],"required":required.contains(&p.key.as_str()),"constraints":d}));
                    }
                }
                "required" if required.iter().all(|k| doc["properties"].get(*k).is_some()) => (),
                "type" if m.value == "\"object\"" => (),
                _ => src.unknown(out, m.raw, "unsupported schema declaration"),
            }
        }
    } else {
        doc.get("openapi")?.as_str()?;
        for m in root {
            if m.key == "openapi" {
                continue;
            }
            if m.key != "paths" {
                src.unknown(out, m.raw, "unsupported OpenAPI declaration");
                continue;
            }
            for path in members(m.value)? {
                let Some(ops) = members(path.value).filter(|_| path.key.starts_with('/')) else {
                    src.unknown(out, path.raw, "unsupported path item");
                    continue;
                };
                for op in ops {
                    let Some(fields) = members(op.value).filter(|_| method(&op.key)) else {
                        src.unknown(out, op.raw, "unsupported operation");
                        continue;
                    };
                    let d = &doc["paths"][&path.key][&op.key];
                    for f in fields {
                        if f.key != "operationId" || !d["operationId"].is_string() {
                            src.unknown(out, f.raw, "unsupported operation declaration");
                        }
                    }
                    let id = format!("{} {}", op.key.to_uppercase(), path.key);
                    src.boundary(out,op.raw,&id,json!({"method":op.key,"path":path.key,"path_locator":src.locator(path.raw),"operationId":d["operationId"],"constraints":d}));
                }
            }
        }
    }
    Some(())
}
// Quoted tokens end only at a matching quote. Unsupported YAML syntax is never a plain token.
fn token(s: &str, key: bool) -> Option<(String, &str)> {
    if s.starts_with('"') {
        let mut iter = Deserializer::from_str(s).into_iter::<String>();
        // JSON streams require a value delimiter after a string; ':' is valid for a key.
        let value = iter.next()?.ok()?;
        return Some((value, &s[iter.byte_offset()..]));
    }
    if let Some(mut tail) = s.strip_prefix('\'') {
        let mut value = String::new();
        loop {
            let (part, rest) = tail.split_once('\'')?;
            value.push_str(part);
            if let Some(next) = rest.strip_prefix('\'') {
                value.push('\'');
                tail = next;
            } else {
                return Some((value, rest));
            }
        }
    }
    let end = s
        .char_indices()
        .find(|&(i, c)| {
            (c == '#' && (i == 0 || s[..i].ends_with(char::is_whitespace)))
                || (key && c == ':' && s[i + 1..].chars().next().is_none_or(char::is_whitespace))
        })
        .map_or(s.len(), |(i, _)| i);
    let raw = s[..end].trim_end();
    (!raw.is_empty()
        && !raw.starts_with([
            '-', '?', ':', '!', '&', '*', '[', ']', '{', '}', '|', '>', '%', '@', '`', ',', '#',
        ])
        && !raw.contains(": "))
    .then(|| (raw.into(), &s[end..]))
}
struct Line<'a> {
    indent: usize,
    key: String,
    value: Option<String>,
    raw: &'a str,
}
fn yaml_lines(text: &str) -> Option<Vec<Line<'_>>> {
    let mut rows = Vec::new();
    for raw in text.split_inclusive('\n') {
        let s = raw.trim_end_matches(['\n', '\r']).trim_start_matches(' ');
        if s.is_empty() || s.starts_with('#') {
            continue;
        }
        if s.contains('\t') {
            return None;
        }
        let (key, rest) = token(s, true)?;
        let tail = rest.trim_start().strip_prefix(':')?;
        if !tail.is_empty() && !tail.starts_with(' ') {
            return None;
        }
        let tail = tail.trim_start();
        let value = if tail.is_empty() || tail.starts_with('#') {
            None
        } else {
            let (v, rest) = token(tail, false)?;
            if !rest.trim().is_empty()
                && !(rest.starts_with(' ') && rest.trim_start().starts_with('#')
                    || !tail.starts_with(['\'', '"']) && rest.starts_with('#'))
            {
                return None;
            }
            Some(v)
        };
        rows.push(Line {
            indent: raw.len() - raw.trim_start_matches(' ').len(),
            key,
            value,
            raw,
        });
    }
    Some(rows)
}
fn read_yaml(src: &Source, out: &mut ImportPreview) -> Option<()> {
    let lines = yaml_lines(src.text)?;
    let mut stack: Vec<usize> = Vec::new();
    let mut seen = BTreeSet::new();
    let mut child_indents = std::collections::BTreeMap::new();
    let mut version = false;
    for (i, line) in lines.iter().enumerate() {
        while stack
            .last()
            .is_some_and(|&n| lines[n].indent >= line.indent)
        {
            stack.pop();
        }
        let parent = stack.last().copied();
        if parent.is_none() && line.indent != 0
            || *child_indents.entry(parent).or_insert(line.indent) != line.indent
            || !seen.insert((parent, &line.key))
        {
            return None;
        }
        match (stack.as_slice(), line.key.as_str(), &line.value) {
            ([], "openapi", Some(_)) => version = true,
            ([], "paths", None) => (),
            ([p], key, None) if lines[*p].key == "paths" && key.starts_with('/') => (),
            ([_, p], key, None) if method(key) => {
                let next = lines.get(i + 1).filter(|n| n.indent > line.indent);
                let op = next.and_then(|n| n.value.as_ref());
                let end = next.unwrap_or(line).raw;
                let start = line.raw.as_ptr() as usize - src.text.as_ptr() as usize;
                let end = end.as_ptr() as usize - src.text.as_ptr() as usize + end.len();
                let path = &lines[*p];
                src.boundary(out,&src.text[start..end],&format!("{} {}",key.to_uppercase(),path.key),json!({"method":key,"path":path.key,"path_locator":src.locator(path.raw),"operationId":op}));
            }
            ([_, _, _], "operationId", Some(_)) => (),
            _ => return None,
        }
        stack.push(i);
    }
    version.then_some(())
}
/// Extract declaration data without reading paths, resolving references or selecting a norm.
/// ```
/// let preview = vibe_workflow::tracks::import_schemas::preview(&[]);
/// assert!(preview.candidates.is_empty());
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-096#TRACK-F-KIRO-AND-SCHEMAS"
)]
pub fn preview(files: &[(String, Vec<u8>)]) -> ImportPreview {
    let mut out = ImportPreview::default();
    for (path, bytes) in files.iter().filter(|(p, _)| supports(p)) {
        let Ok(text) = std::str::from_utf8(bytes) else {
            out.diagnostics.push(json!({"source_path":path,"locator":format!("{path}:B0-B{}",bytes.len()),"code":"unknown","raw_bytes":bytes}));
            continue;
        };
        let src = Source {
            path,
            text,
            digest: sha256(bytes),
        };
        let before = (out.candidates.len(), out.diagnostics.len());
        let parsed = if path.ends_with(".sql") || path.ends_with(".proto") {
            import_proto_ddl::read(&src, &mut out);
            Some(())
        } else if path.ends_with(".json") {
            read_json(&src, &mut out)
        } else {
            read_yaml(&src, &mut out)
        };
        if parsed.is_none() {
            out.candidates.truncate(before.0);
            out.diagnostics.truncate(before.1);
            src.unknown(&mut out, text, "unsupported or malformed document");
        }
    }
    super::import_dialect::sort_rows(&mut out.candidates, "source_id");
    super::import_dialect::sort_rows(&mut out.diagnostics, "code");
    out
}
