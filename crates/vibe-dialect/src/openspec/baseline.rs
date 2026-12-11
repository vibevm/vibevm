//! Capability specs of the edition openspec/2.2: the baseline (PROP-082 section 3).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#REQUIREMENT-BODY");

pub mod requirement;

use std::{collections::BTreeSet, ops::Range};

use super::{
    diagnostic,
    enrichment::{extra_heading, owner_body, validate_namespace},
    lex::{
        Lexed, LineRole, heading_title, is_boundary_line, line_number, lines_to_blocks,
        starts_with_ignore_ascii_case,
    },
};
use crate::diagnostic::{DUPLICATE_KEY, Diagnostic, INVALID_KEY, Severity, UNSUPPORTED_CONSTRUCT};
use crate::recipe::UnitOrigin;
use requirement::{
    RequirementFacts, is_stray_heading, last_text_line, read_requirement, stray_heading_end,
};
use vibe_specdoc::{
    doc::{BlockNode, Section, SpecDoc, Title},
    names::encode_title,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PurposeFacts {
    pub start_line: u32,
    pub end_line: u32,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapabilitySpec {
    pub doc: SpecDoc,
    pub units: Vec<UnitOrigin>,
    pub fact_origins: Vec<crate::DialectFactOrigin>,
    pub purpose: Option<PurposeFacts>,
    pub requirements_lines: Option<(u32, u32)>,
    pub requirements: Vec<RequirementFacts>,
}

pub const DELTA_TITLES: [&str; 4] = [
    "ADDED Requirements",
    "MODIFIED Requirements",
    "REMOVED Requirements",
    "RENAMED Requirements",
];

pub fn section_title(line: &str) -> String {
    heading_title(line.strip_prefix("##").unwrap_or(line).trim_start())
}

pub fn is_named_boundary(line: &str, name: &str) -> bool {
    if !is_boundary_line(line) {
        return false;
    }
    let title = line[2..].trim_start();
    if !starts_with_ignore_ascii_case(title, name) {
        return false;
    }
    let tail = &title[name.len()..];
    if tail.trim().is_empty() {
        return true;
    }
    let hashes = tail.trim_start_matches([' ', '\t']);
    hashes.len() < tail.len()
        && hashes.starts_with('#')
        && hashes.trim_start_matches('#').trim().is_empty()
}

fn source_span(lexed: &Lexed, range: Range<usize>) -> (u32, u32) {
    let start = range.start;
    (
        line_number(start),
        line_number(last_text_line(lexed, range).unwrap_or(start)),
    )
}

/// Lower a range whose verbatim headings carry structural diagnostics rather than opaque-block notes.
fn marked_blocks(
    lexed: &Lexed,
    file: &str,
    range: Range<usize>,
    fact_origins: &mut Vec<crate::DialectFactOrigin>,
    diagnostics: &mut Vec<Diagnostic>,
    mut role: impl FnMut(usize, &mut Vec<Diagnostic>) -> LineRole,
) -> Vec<BlockNode> {
    let start = range.start;
    let roles: Vec<_> = range.clone().map(|i| role(i, diagnostics)).collect();
    let (blocks, notes) = lines_to_blocks(lexed, file, range, fact_origins, |i| roles[i - start]);
    diagnostics.extend(notes);
    blocks
}

#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-082#REQUIREMENT-OUTSIDE-SECTION"
)]
fn ordinary_blocks(
    lexed: &Lexed,
    file: &str,
    range: Range<usize>,
    title: Option<usize>,
    fact_origins: &mut Vec<crate::DialectFactOrigin>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<BlockNode> {
    marked_blocks(lexed, file, range, fact_origins, diagnostics, |i, notes| {
        if Some(i) == title {
            return LineRole::Omit;
        }
        if lexed.requirement_header(i).is_some() {
            let line = lexed.lines[i].trim_end();
            notes.push(diagnostic(Severity::Error, UNSUPPORTED_CONSTRUCT,format!("`{line}` lies outside the Requirements section, so it gives no requirement; it is kept as text"),file,Some((line_number(i),line_number(i)))));
            LineRole::Text
        } else {
            LineRole::Markdown
        }
    })
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#REQUIREMENT-KEY")]
fn requirement_id(
    key: &str,
    seen: &mut BTreeSet<String>,
) -> Result<String, (&'static str, String)> {
    if matches!(key, "Purpose" | "Requirements") {
        return Err((
            INVALID_KEY,
            format!(
                "requirement name `{key}` is the id of a section of this document, so it gives no requirement; its block is kept as text"
            ),
        ));
    }
    let id = encode_title(key).map_err(|_| (INVALID_KEY,format!("requirement name `{key}` gives no id under the title policy, so it gives no requirement; its block is kept as text")))?;
    if !seen.insert(key.to_owned()) {
        return Err((
            DUPLICATE_KEY,
            format!(
                "requirement `{key}` appears twice in this capability spec; the later block is not read as a requirement"
            ),
        ));
    }
    Ok(id)
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#REQUIREMENT-HEADER")]
fn read_requirements(
    lexed: &Lexed,
    file: &str,
    body: Range<usize>,
    section: &mut Section,
    spec: &mut CapabilitySpec,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let mut headers = body
        .clone()
        .filter_map(|i| lexed.requirement_header(i).map(|key| (i, key)))
        .peekable();
    let first = headers.peek().map_or(body.end, |(i, _)| *i);
    section.blocks = marked_blocks(
        lexed,
        file,
        body.start..first,
        &mut spec.fact_origins,
        diagnostics,
        |i, notes| {
            if !is_stray_heading(lexed, i) {
                return LineRole::Markdown;
            }
            let line = lexed.lines[i].trim_end();
            let end = stray_heading_end(lexed, i, body.end);
            notes.push(diagnostic(Severity::Warning,UNSUPPORTED_CONSTRUCT, format!("`{line}` is not a requirement header, so it adds no requirement; it and the lines after it are kept as text"),file,Some((line_number(i),line_number(end)))));
            LineRole::Text
        },
    );
    let mut child_facts = Vec::new();
    let mut seen = BTreeSet::new();
    while let Some((i, key)) = headers.next() {
        let block = i..headers.peek().map_or(body.end, |(next, _)| *next);
        match requirement_id(&key, &mut seen) {
            Ok(id) => {
                let (unit, notes) = read_requirement(lexed, file, block, &key, &id);
                section.sections.push(unit.section);
                spec.units.extend(unit.origins);
                child_facts.extend(unit.fact_origins);
                spec.requirements.push(unit.facts);
                diagnostics.extend(notes);
            }
            Err((code, message)) => {
                diagnostics.push(diagnostic(
                    Severity::Error,
                    code,
                    message,
                    file,
                    Some(source_span(lexed, block.clone())),
                ));
                let (blocks, notes) =
                    lines_to_blocks(lexed, file, block, &mut spec.fact_origins, |j| {
                        if j == i {
                            LineRole::Text
                        } else {
                            LineRole::Markdown
                        }
                    });
                section.blocks.extend(blocks);
                diagnostics.extend(notes);
            }
        }
    }
    spec.fact_origins.extend(child_facts);
}

/// Lower one capability file, retaining unrecognised content in its source section.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#BASELINE-TITLE")]
pub fn lower_capability_spec(
    lexed: &Lexed,
    file: &str,
    capability: &str,
) -> (CapabilitySpec, Vec<Diagnostic>) {
    let n = lexed.len();
    let mut boundaries = (0..n).filter(|&i| lexed.is_boundary(i)).peekable();
    let first = boundaries.peek().copied().unwrap_or(n);
    let title = (0..first).find_map(|i| {
        lexed
            .heading(i)
            .filter(|h| h.level == 1)
            .map(|h| (i, h.title))
    });
    let title_line = title.as_ref().map(|(i, _)| *i);
    let text = title
        .map(|(_, text)| text)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            capability
                .rsplit('/')
                .next()
                .unwrap_or(capability)
                .to_owned()
        });
    let mut diagnostics = Vec::new();
    let mut fact_origins = Vec::new();
    let mut spec = CapabilitySpec {
        doc: SpecDoc {
            title: Some(Title { text, id: None }),
            preamble: ordinary_blocks(
                lexed,
                file,
                0..first,
                title_line,
                &mut fact_origins,
                &mut diagnostics,
            ),
            ..Default::default()
        },
        fact_origins,
        units: Vec::new(),
        purpose: None,
        requirements_lines: None,
        requirements: Vec::new(),
    };
    while let Some(b) = boundaries.next() {
        let end = boundaries.peek().copied().unwrap_or(n);
        let body = b + 1..end;
        let line = &lexed.lines[b];
        let purpose = is_named_boundary(line, "Purpose");
        let requirements = is_named_boundary(line, "Requirements");
        let mut section = Section {
            title: section_title(line),
            ..Default::default()
        };
        let id = if purpose && spec.purpose.is_none() {
            Some("Purpose")
        } else if requirements && spec.requirements_lines.is_none() {
            Some("Requirements")
        } else {
            None
        };
        if let Some(id) = id {
            let (start_line, end_line) = source_span(lexed, b..end);
            section.id = Some(id.to_owned());
            spec.units.push(UnitOrigin {
                id: id.to_owned(),
                start_line,
                end_line,
                attrs: Default::default(),
            });
            if requirements {
                spec.requirements_lines = Some((start_line, end_line));
                read_requirements(lexed, file, body, &mut section, &mut spec, &mut diagnostics);
            } else {
                section.label = vec!["openspec:purpose".into()];
                let body = owner_body(lexed, file, body, &mut section, &mut diagnostics);
                spec.purpose = Some(PurposeFacts {
                    start_line,
                    end_line,
                    text: lexed.lines[body.clone()].join("\n").trim().to_owned(),
                });
                section.blocks = ordinary_blocks(
                    lexed,
                    file,
                    body,
                    None,
                    &mut spec.fact_origins,
                    &mut diagnostics,
                );
            }
        } else {
            let reason = if purpose || requirements {
                Some("repeats a section this capability spec already has")
            } else if DELTA_TITLES
                .iter()
                .any(|t| t.eq_ignore_ascii_case(&section.title))
            {
                Some("is a delta section, which belongs in a change")
            } else {
                None
            };
            if let Some(reason) = reason {
                diagnostics.push(diagnostic(
                    Severity::Error,
                    UNSUPPORTED_CONSTRUCT,
                    format!(
                        "`{}` {reason}, so it is read as a plain section",
                        line.trim_end()
                    ),
                    file,
                    Some((line_number(b), line_number(b))),
                ));
            }
            let body = if reason.is_none() {
                extra_heading(
                    &mut section,
                    source_span(lexed, b..end),
                    file,
                    &mut spec.units,
                    &mut diagnostics,
                );
                owner_body(lexed, file, body, &mut section, &mut diagnostics)
            } else {
                body
            };
            section.blocks = ordinary_blocks(
                lexed,
                file,
                body,
                None,
                &mut spec.fact_origins,
                &mut diagnostics,
            );
        }
        spec.doc.sections.push(section);
    }
    validate_namespace(
        &mut spec.doc,
        file,
        title_line,
        &mut spec.units,
        &mut spec.fact_origins,
        &mut diagnostics,
    );
    (spec, diagnostics)
}

/// The nonhidden capability directory containing `spec.md`, relative to the given specs root.
pub fn capability_path<'a>(path: &'a str, specs_dir: &str) -> Option<&'a str> {
    let path = path
        .strip_prefix(specs_dir)?
        .strip_prefix('/')?
        .strip_suffix("/spec.md")?;
    path.split('/')
        .all(|s| !s.is_empty() && !s.starts_with('.'))
        .then_some(path)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BaselineDocument {
    pub capability: String,
    pub source: String,
    pub spec: CapabilitySpec,
}

/// Discover baseline sources and lower each usable file independently.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#BASELINE-DISCOVERY")]
pub fn lower_baseline(
    files: &[&crate::recipe::SourceFile],
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<BaselineDocument> {
    let mut documents = Vec::new();
    for file in files {
        let Some(capability) = capability_path(&file.path, "specs") else {
            continue;
        };
        if !super::is_document_path(capability) {
            diagnostics.push(diagnostic(Severity::Error, UNSUPPORTED_CONSTRUCT, format!("the capability path `{capability}` cannot be a document path, so this file is not lowered"), &file.path, None));
            continue;
        }
        let Some(lexed) = super::lex::lex(&file.bytes) else {
            diagnostics.push(diagnostic(
                Severity::Error,
                UNSUPPORTED_CONSTRUCT,
                "this file is not valid UTF-8, so it is not lowered".into(),
                &file.path,
                None,
            ));
            continue;
        };
        let (spec, notes) = lower_capability_spec(&lexed, &file.path, capability);
        diagnostics.extend(notes);
        documents.push(BaselineDocument {
            capability: capability.into(),
            source: file.path.clone(),
            spec,
        });
    }
    documents
}

#[cfg(test)]
mod capability_tests;
#[cfg(test)]
mod requirement_tests;
