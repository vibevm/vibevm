//! One requirement block of the edition openspec/2.2 read into a req unit with its scenario units (PROP-082 section 3); capability specs and ADDED or MODIFIED delta sections both use it.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#REQUIREMENT-BODY");

use crate::diagnostic::{AMBIGUOUS_KEY, Diagnostic, INVALID_KEY, Severity, UNSUPPORTED_CONSTRUCT};
use crate::openspec::enrichment::owner_body;
use crate::openspec::{
    diagnostic,
    lex::{Lexed, LineRole, has_text, is_blank, line_number, lines_to_blocks, scenario_key},
};
use crate::{DialectFactOrigin, UnitOrigin};
use std::{collections::BTreeSet, ops::Range};
use vibe_specdoc::{
    doc::{Relation, RelationVerb, Section, UnitKind},
    names::child_id,
};

/// The requirement text, scenario count and source span used by edition checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequirementFacts {
    pub key: String,
    pub text: String,
    pub scenarios: usize,
    pub start_line: u32,
    pub end_line: u32,
}

/// The lowered requirement and the source of each unit in document order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequirementUnit {
    pub section: Section,
    pub origins: Vec<UnitOrigin>,
    pub facts: RequirementFacts,
    pub fact_origins: Vec<DialectFactOrigin>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RelationLine {
    NotRelation,
    Relation(Relation),
    Malformed,
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#RELATION-LINES")]
pub fn relation_line(line: &str) -> RelationLine {
    for (prefix, verb) in [
        ("**Refines**:", RelationVerb::Refines),
        ("**References**:", RelationVerb::References),
        ("**Supersedes**:", RelationVerb::Supersedes),
        ("**Serves**:", RelationVerb::Serves),
    ] {
        if let Some(rest) = line.strip_prefix(prefix) {
            let target = rest.trim();
            return if is_relation_target(target) {
                RelationLine::Relation(Relation {
                    verb,
                    target: target.into(),
                })
            } else {
                RelationLine::Malformed
            };
        }
    }
    RelationLine::NotRelation
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#RELATION-LINES")]
pub fn is_relation_target(value: &str) -> bool {
    let Some((path, anchor)) = value
        .strip_prefix("spec://")
        .and_then(|v| v.split_once('#'))
    else {
        return false;
    };
    if path.contains('~') || value.contains(char::is_whitespace) {
        return false;
    }
    let Some((authority, tail)) = path.split_once('/') else {
        return false;
    };
    if authority.is_empty() || tail.split('/').any(str::is_empty) {
        return false;
    }
    if authority.contains('.') && (!tail.contains('/') || tail.starts_with('@')) {
        return false;
    }
    anchor.split('.').all(|segment| {
        let mut bytes = segment.bytes();
        bytes.next().is_some_and(|c| c.is_ascii_alphabetic())
            && bytes.all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
    })
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#METADATA-LINES")]
pub fn is_metadata_line(line: &str) -> bool {
    line.strip_prefix("**")
        .and_then(|s| s.split_once('*'))
        .is_some_and(|(key, rest)| !key.is_empty() && rest.starts_with("*:"))
}

pub fn last_text_line(lexed: &Lexed, range: Range<usize>) -> Option<usize> {
    (range.start..range.end.min(lexed.len()))
        .rev()
        .find(|&i| !is_blank(&lexed.lines[i]))
}

pub fn stray_heading_end(lexed: &Lexed, index: usize, end: usize) -> usize {
    let stop = (index.saturating_add(1)..end.min(lexed.len()))
        .find(|&i| {
            lexed.is_scenario_header(i)
                || lexed.requirement_header(i).is_some()
                || lexed.is_boundary(i)
        })
        .unwrap_or(end);
    last_text_line(lexed, index..stop).unwrap_or(index)
}

pub fn is_stray_heading(lexed: &Lexed, index: usize) -> bool {
    lexed.heading(index).is_some_and(|h| h.level == 3) && lexed.requirement_header(index).is_none()
}

fn span(lexed: &Lexed, range: Range<usize>) -> (u32, u32) {
    let start = range.start;
    (
        line_number(start),
        line_number(last_text_line(lexed, range).unwrap_or(start)),
    )
}

fn origin(id: &str, (start_line, end_line): (u32, u32)) -> UnitOrigin {
    UnitOrigin {
        id: id.into(),
        start_line,
        end_line,
        attrs: Default::default(),
    }
}

/// Read a block whose requirement key and id have already been checked by the caller.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#REQUIREMENT-BODY")]
pub fn read_requirement(
    lexed: &Lexed,
    file: &str,
    block: Range<usize>,
    key: &str,
    id: &str,
) -> (RequirementUnit, Vec<Diagnostic>) {
    let end = block.end.min(lexed.len());
    let start = block.start.saturating_add(1).min(end);
    let body_end = (start..end)
        .find(|&i| lexed.heading(i).is_some() || lexed.is_scenario_header(i))
        .unwrap_or(end);
    let (start_line, end_line) = span(lexed, block.start..end);
    let mut origins = vec![origin(id, (start_line, end_line))];
    let mut section = Section {
        id: Some(id.into()),
        title: key.into(),
        key: Some(key.into()),
        kind: Some(UnitKind::Req),
        ..Default::default()
    };
    let mut diagnostics = Vec::new();
    let mut roles = vec![LineRole::Markdown; end - start];
    let mut text = Vec::new();
    let body = owner_body(lexed, file, start..body_end, &mut section, &mut diagnostics);
    let mut fact_origins = Vec::new();
    let mut child_facts = Vec::new();
    for i in body.clone() {
        if lexed.masked.get(i) != Some(&false) {
            continue;
        }
        let line = lexed.lines[i].as_str();
        if !is_blank(line) {
            text.push(line);
        }
        match relation_line(line) {
            RelationLine::Relation(r) => { section.relations.push(r); roles[i-start] = LineRole::Omit; }
            RelationLine::Malformed => diagnostics.push(diagnostic(Severity::Warning, UNSUPPORTED_CONSTRUCT, "this line starts like a relation but does not name one spec:// address with an anchor; it is kept as text and gives no relation".into(), file, Some((line_number(i),line_number(i))))),
            RelationLine::NotRelation => {}
        }
    }
    if text.iter().any(|line| !is_metadata_line(line)) {
        text.retain(|line| !is_metadata_line(line));
    }
    let (body, notes) = lines_to_blocks(lexed, file, body, &mut fact_origins, |i| roles[i - start]);
    section.blocks = body;
    diagnostics.extend(notes);

    let mut keys = BTreeSet::new();
    let mut i = body_end;
    while i < end {
        let line = lexed.lines[i].trim_end();
        if lexed.is_scenario_header(i) {
            let stop = (i + 1..end)
                .find(|&j| lexed.ends_scenario_body(j))
                .unwrap_or(end);
            let body = i + 1..stop;
            let scenario = scenario_key(&lexed.lines[i]);
            let lines = span(lexed, i..stop);
            let issue = if !lexed.lines[body.clone()].iter().any(|s| has_text(s)) {
                Some((
                    Severity::Warning,
                    UNSUPPORTED_CONSTRUCT,
                    format!(
                        "the scenario header `{line}` has no body, so it is not a scenario; it is kept as text of the requirement"
                    ),
                    (lines.0, lines.0),
                ))
            } else {
                match child_id(id, &scenario) {
                    Err(_) => Some((
                        Severity::Error,
                        INVALID_KEY,
                        format!(
                            "scenario name `{scenario}` gives no id under the title policy, so it is not a scenario; its lines are kept as text of the requirement"
                        ),
                        lines,
                    )),
                    Ok(_) if !keys.insert(scenario.clone()) => Some((
                        Severity::Error,
                        AMBIGUOUS_KEY,
                        format!(
                            "requirement `{key}` has two scenarios named `{scenario}`; the later one is not read as a scenario"
                        ),
                        lines,
                    )),
                    Ok(child) => {
                        origins.push(origin(&child, lines));
                        let mut child_section = Section {
                            id: Some(child),
                            kind: Some(UnitKind::Scenario),
                            title: scenario.clone(),
                            key: Some(scenario),
                            ..Default::default()
                        };
                        let body =
                            owner_body(lexed, file, body, &mut child_section, &mut diagnostics);
                        let (blocks, notes) =
                            lines_to_blocks(lexed, file, body, &mut child_facts, |_| {
                                LineRole::Markdown
                            });
                        child_section.blocks = blocks;
                        diagnostics.extend(notes);
                        section.sections.push(child_section);
                        roles[i - start..stop - start].fill(LineRole::Omit);
                        None
                    }
                }
            };
            if let Some((severity, code, message, lines)) = issue {
                diagnostics.push(diagnostic(severity, code, message, file, Some(lines)));
                roles[i - start] = LineRole::Text;
            }
            i = stop;
        } else {
            if is_stray_heading(lexed, i) {
                let lines = (
                    line_number(i),
                    line_number(stray_heading_end(lexed, i, end)),
                );
                diagnostics.push(diagnostic(Severity::Warning, UNSUPPORTED_CONSTRUCT, format!("`{line}` is not a requirement header, so it adds no requirement; it and the lines after it are kept as text"), file,Some(lines)));
                roles[i - start] = LineRole::Text;
            }
            i += 1;
        }
    }
    let (extra, notes) = lines_to_blocks(lexed, file, body_end..end, &mut fact_origins, |i| {
        roles[i - start]
    });
    section.blocks.extend(extra);
    diagnostics.extend(notes);
    fact_origins.extend(child_facts);
    let facts = RequirementFacts {
        key: key.into(),
        text: text.join("\n"),
        scenarios: section.sections.len(),
        start_line,
        end_line,
    };
    (
        RequirementUnit {
            section,
            origins,
            fact_origins,
            facts,
        },
        diagnostics,
    )
}
