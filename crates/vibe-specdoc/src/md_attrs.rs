specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-090#HEADING-BRACE-BLOCK-GRAMMAR");

use crate::doc::{Relation, RelationVerb, Section, StatusEl};
use crate::{Error, Result, UnitKind, is_unit_key, is_unit_label};
use progress_core::element::{decode_attrs, lex_element};
use progress_core::model::{Stage, State};
use specmark::spec;
use std::ops::Range;

fn is_preprocessor_directive(line: &str) -> bool {
    ["#embed", "#use", "#source"].iter().any(|kw| {
        line.strip_prefix(kw)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace))
    })
}

#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-090#STATUS-RELATES-PLACEMENT")]
pub(crate) fn escape_prefix(line: &str) -> bool {
    let tail = line.trim_start_matches('\\');
    (tail.starts_with('#') && !is_preprocessor_directive(tail))
        || tail.starts_with("@status:")
        || tail.starts_with("@relates:")
        || (tail.len() != line.len() && tail.starts_with('@'))
}

#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-090#STATUS-RELATES-PLACEMENT")]
pub(crate) fn literal_prefix(line: &str) -> bool {
    line.strip_prefix('\\').is_some_and(escape_prefix)
}

#[derive(Default)]
pub(crate) struct HeadingAttrs {
    pub(crate) id: String,
    pub(crate) kind: Option<UnitKind>,
    pub(crate) key: Option<String>,
    pub(crate) label: Vec<String>,
}

#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-090#HEADING-BRACE-BLOCK-GRAMMAR")]
pub(crate) fn heading_suffix(s: &Section) -> String {
    let Some(id) = &s.id else {
        return String::new();
    };
    let mut out = format!(" {{#{id}");
    if let Some(kind) = s.kind {
        out.push_str(&format!(" kind={kind}"));
    }
    if let Some(key) = &s.key {
        out.push_str(" key=\"");
        for c in key.chars() {
            if matches!(c, '"' | '\\') {
                out.push('\\');
            }
            out.push(c);
        }
        out.push('"');
    }
    for label in &s.label {
        out.push_str(&format!(" label=\"{label}\""));
    }
    out.push('}');
    out
}

/// The first unquoted closing brace terminates this candidate, even if a
/// later brace block follows. An escaped quote does not close a string.
fn closing_brace(body: &str) -> Option<usize> {
    let mut chars = body.char_indices();
    let mut quoted = false;
    while let Some((i, c)) = chars.next() {
        match c {
            '"' => quoted = !quoted,
            '\\' if quoted => {
                chars.next();
            }
            '}' if !quoted => return Some(i),
            _ => {}
        }
    }
    None
}

#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-090#HEADING-BRACE-BLOCK-GRAMMAR")]
pub(crate) fn heading_attrs(
    line: &str,
    number: usize,
) -> Result<Option<(Range<usize>, HeadingAttrs)>> {
    let line = line.trim_end();
    for (open, _) in line.match_indices('{') {
        let tail = &line[open + 1..];
        let first = tail.split([' ', '}']).next().unwrap_or_default();
        if !tail.starts_with('#') && !first.contains('=') {
            continue;
        }
        let close = closing_brace(tail);
        if close.is_some_and(|i| i + 1 != tail.len()) {
            continue;
        }
        let body = &tail[..close.unwrap_or(tail.len())];
        let (anchor, rest) = body.split_at(body.find(char::is_whitespace).unwrap_or(body.len()));
        let Some(id) = anchor.strip_prefix('#').filter(|id| !id.is_empty()) else {
            let title = line[..open].trim_start().trim_start_matches('#').trim();
            return Err(Error::at(
                number,
                format!(
                    "the brace block of the heading `{title}` must begin with `#` followed by the id"
                ),
            ));
        };
        if close.is_none() {
            return Err(malformed(number, id));
        }
        let mut attrs = HeadingAttrs {
            id: id.into(),
            ..Default::default()
        };
        attributes(rest, number, &mut attrs)?;
        return Ok(Some((open..line.len(), attrs)));
    }
    Ok(None)
}

fn malformed(number: usize, id: &str) -> Error {
    Error::at(
        number,
        format!("malformed brace block of the heading `{id}`"),
    )
}

#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-090#HEADING-ATTRIBUTE-ERRORS")]
fn attributes(mut rest: &str, number: usize, attrs: &mut HeadingAttrs) -> Result<()> {
    let id = &attrs.id;
    while !rest.is_empty() {
        let (name, value) = rest
            .strip_prefix(' ')
            .and_then(|s| s.split_once('='))
            .filter(|(name, _)| !name.is_empty() && !name.contains(char::is_whitespace))
            .ok_or_else(|| malformed(number, id))?;
        if (name == "kind" && attrs.kind.is_some()) || (name == "key" && attrs.key.is_some()) {
            return Err(Error::at(
                number,
                format!("the heading `{id}` repeats the brace-block attribute `{name}`"),
            ));
        }
        match name {
            "kind" => {
                let (value, after) = value.split_at(value.find(' ').unwrap_or(value.len()));
                if value.contains('"') {
                    return Err(malformed(number, id));
                }
                attrs.kind = Some(UnitKind::parse(value).ok_or_else(|| Error::at(number, format!("the `kind` attribute of the heading `{id}` has the unknown value `{value}` — the kinds are req, scenario, principle, prop, design, guide")))?);
                rest = after;
            }
            "key" | "label" => {
                let (value, after) = quoted_value(value, name, number, id)?;
                if name == "key" {
                    if !is_unit_key(&value) {
                        return Err(Error::at(
                            number,
                            format!(
                                "the `key` attribute of the heading `{id}` must be non-empty text without control characters and without surrounding whitespace"
                            ),
                        ));
                    }
                    attrs.key = Some(value);
                } else if is_unit_label(&value) {
                    attrs.label.push(value);
                } else {
                    return Err(Error::at(
                        number,
                        format!(
                            "the `label` attribute of the heading `{id}` must look like `dialect:word` in lowercase, got `{value}`"
                        ),
                    ));
                }
                rest = after;
            }
            _ => {
                return Err(Error::at(
                    number,
                    format!(
                        "the heading `{id}` has the unknown brace-block attribute `{name}` — the attributes are kind, key and label"
                    ),
                ));
            }
        }
    }
    Ok(())
}

#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-090#KEY-STRING-ESCAPING")]
fn quoted_value<'a>(
    input: &'a str,
    name: &str,
    number: usize,
    id: &str,
) -> Result<(String, &'a str)> {
    let mut chars = input
        .strip_prefix('"')
        .ok_or_else(|| malformed(number, id))?
        .chars();
    let mut out = String::new();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Ok((out, chars.as_str())),
            '\\' if name == "key" => match chars.next() {
                Some(c @ ('\\' | '"')) => out.push(c),
                Some(c) => {
                    return Err(Error::at(
                        number,
                        format!(
                            "the `key` attribute of the heading `{id}` has a backslash before `{c}`, where only a quote or a backslash may follow a backslash"
                        ),
                    ));
                }
                None => break,
            },
            c => out.push(c),
        }
    }
    Err(malformed(number, id))
}

#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-090#STATUS-THREE-SPELLINGS")]
pub(crate) fn metadata_status(st: &StatusEl) -> String {
    if st.action.is_some()
        || st.actionstage.is_some()
        || !st.audience.is_empty()
        || st.comment.is_some()
    {
        return status_element_md(st);
    }
    let mut line = format!("@status:{}/{}", st.stage, st.state);
    if let Some(target) = &st.r#ref {
        line.push_str(&format!(" ref=\"{target}\""));
    }
    line
}

#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-090#STATUS-THREE-SPELLINGS")]
pub(crate) fn parse_status_line(line: &str, n: usize) -> Result<Option<StatusEl>> {
    let line = line.trim();
    let invalid = || Error::at(n, "invalid status line");
    if let Some(body) = line.strip_prefix("@status:") {
        let (token, tail) = body.split_at(body.find(char::is_whitespace).unwrap_or(body.len()));
        let (stage, state) = token.split_once('/').ok_or_else(invalid)?;
        let target = if tail.is_empty() {
            None
        } else {
            Some(
                tail.strip_prefix(" ref=\"")
                    .and_then(|v| v.strip_suffix('"'))
                    .filter(|v| !v.contains(['"', '\n', '\r']))
                    .ok_or_else(invalid)?
                    .to_owned(),
            )
        };
        return Ok(Some(StatusEl {
            stage: Stage::parse(stage).ok_or_else(invalid)?,
            state: State::parse(state).ok_or_else(invalid)?,
            r#ref: target,
            action: None,
            actionstage: None,
            audience: Vec::new(),
            comment: None,
        }));
    }
    let Some(el) = lex_element(line, 0).filter(|el| el.self_closing && el.tag_len == line.len())
    else {
        return Ok(None);
    };
    let d = decode_attrs(&el.attrs);
    if !el.errors.is_empty() || !d.violations.is_empty() {
        return Err(invalid());
    }
    Ok(Some(StatusEl {
        stage: d.stage.ok_or_else(invalid)?,
        state: d.state.ok_or_else(invalid)?,
        action: d.action,
        actionstage: d.actionstage,
        audience: d.audience,
        comment: d.comment,
        r#ref: d.r#ref,
    }))
}

#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-090#RELATES-LINE-GRAMMAR")]
pub(crate) fn relation_line(line: &str, n: usize) -> Result<Option<Relation>> {
    let Some(body) = line.strip_prefix("@relates:") else {
        return Ok(None);
    };
    let (verb, target) = body
        .split_once(' ')
        .filter(|(v, t)| !v.is_empty() && !t.is_empty() && !t.contains(char::is_whitespace))
        .ok_or_else(|| Error::at(n, "a relation line requires a verb and one target"))?;
    let verb = RelationVerb::parse(verb)
        .ok_or_else(|| Error::at(n, format!("unknown relation verb `{verb}`")))?;
    if !crate::xml_support::is_relation_ref(target) {
        return Err(Error::at(
            n,
            format!("a relation target must be a spec:// address with an anchor, got `{target}`"),
        ));
    }
    Ok(Some(Relation {
        verb,
        target: target.into(),
    }))
}

#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-090#RELATES-LINE-GRAMMAR")]
pub(crate) fn render_relation(r: &Relation) -> String {
    format!("@relates:{} {}", r.verb.as_str(), r.target)
}

/// The `<status …/>` point element, MD spelling (the attribute order
/// matches the XML backend's canonical order).
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-090#STATUS-THREE-SPELLINGS")]
pub(crate) fn status_element_md(s: &StatusEl) -> String {
    let mut out = format!("<status stage=\"{}\" state=\"{}\"", s.stage, s.state);
    if let Some(a) = s.action {
        out.push_str(&format!(" action=\"{a}\""));
    }
    if let Some(a) = s.actionstage {
        out.push_str(&format!(" actionstage=\"{a}\""));
    }
    if !s.audience.is_empty() {
        let joined = s
            .audience
            .iter()
            .map(|a| a.to_string())
            .collect::<Vec<_>>()
            .join(",");
        out.push_str(&format!(" audience=\"{joined}\""));
    }
    if let Some(c) = &s.comment {
        out.push_str(&format!(" comment=\"{c}\""));
    }
    if let Some(r) = &s.r#ref {
        out.push_str(&format!(" ref=\"{r}\""));
    }
    out.push_str("/>");
    out
}
