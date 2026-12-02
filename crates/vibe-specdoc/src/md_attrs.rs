specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-090#HEADING-BRACE-BLOCK-GRAMMAR");

use crate::doc::Section;
use crate::{Error, Result, UnitKind, is_unit_key, is_unit_label};
use specmark::spec;
use std::ops::Range;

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
