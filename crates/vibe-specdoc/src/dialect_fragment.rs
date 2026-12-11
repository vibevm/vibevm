//! Native SpecDoc markup embedded in an edition-owned Markdown carrier.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#UNIFIED-SPECDOC-IN-DIALECTS");

use crate::doc::{Block, Relation, StatusEl, UnitKind};
use crate::md_attrs::{heading_attrs, parse_status_line, relation_line};
use progress_core::doc::{BlockKind, IssueCode, Severity};
use progress_core::parse::parse_document;
use std::collections::BTreeMap;

mod directives;
pub use directives::has_vibe_carrier_directive;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FragmentFactOrigin {
    pub id: String,
    pub local_start_line: u32,
    pub local_end_line: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FragmentIssueKind {
    InvalidId,
    DuplicateId { first_local_line: u32 },
    UnsupportedConstruct,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FragmentIssue {
    pub kind: FragmentIssueKind,
    pub local_start_line: u32,
    pub local_end_line: u32,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OwnerMetaLine {
    NotMetadata,
    Status(StatusEl),
    Relation(Relation),
    Invalid(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HeadingBraceOutcome {
    Plain,
    Parsed {
        clean_title: String,
        id: String,
        kind: Option<UnitKind>,
        key: Option<String>,
        labels: Vec<String>,
    },
    Invalid(String),
}

pub fn parse_owner_meta_line(trimmed: &str) -> OwnerMetaLine {
    match parse_status_line(trimmed, 1) {
        Ok(Some(status)) => return OwnerMetaLine::Status(status),
        Err(e) => return OwnerMetaLine::Invalid(e.message),
        Ok(None) => (),
    }
    match relation_line(trimmed, 1) {
        Ok(Some(r)) => OwnerMetaLine::Relation(r),
        Err(e) => OwnerMetaLine::Invalid(e.message),
        Ok(None) if trimmed.starts_with("<status ") => {
            OwnerMetaLine::Invalid("invalid status element".into())
        }
        Ok(None) => OwnerMetaLine::NotMetadata,
    }
}

pub fn parse_heading_brace_attrs(heading_title: &str) -> HeadingBraceOutcome {
    match heading_attrs(heading_title, 1) {
        Ok(Some((range, attrs))) => HeadingBraceOutcome::Parsed {
            clean_title: heading_title[..range.start].trim_end().into(),
            id: attrs.id,
            kind: attrs.kind,
            key: attrs.key,
            labels: attrs.label,
        },
        Ok(None) => HeadingBraceOutcome::Plain,
        Err(e) => HeadingBraceOutcome::Invalid(e.message),
    }
}

fn line(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

fn issue(kind: FragmentIssueKind, at: usize, message: impl Into<String>) -> FragmentIssue {
    FragmentIssue {
        kind,
        local_start_line: line(at),
        local_end_line: line(at),
        message: message.into(),
    }
}

/// Lower one carrier. Fence line numbers, like carrier origins, are inclusive and
/// relative to the carrier's first line. Fence content has already been decoded
/// by the edition's Markdown parser; never reinterpret it as markup.
pub fn lower_vibe_carrier(
    carrier_markdown: &str,
    following_fence: Option<(Option<&str>, &str, (u32, u32))>,
) -> Result<(Vec<Block>, bool, Vec<FragmentFactOrigin>), Vec<FragmentIssue>> {
    // Only the *kind* of the adjacent block participates in core's binding law.
    let carrier = directives::table_with_outer_pipes(carrier_markdown);
    let input = match following_fence {
        Some(_) => std::borrow::Cow::Owned(format!("{carrier}\n\n```\n```")),
        None => carrier,
    };
    let parsed = parse_document("", &input);
    let mut issues = Vec::new();
    let mut first = BTreeMap::new();
    let mut origins = Vec::new();
    let mut bound = None;
    for block in &parsed.blocks {
        if block.kind == BlockKind::MarkerOnly {
            issues.push(issue(
                FragmentIssueKind::InvalidId,
                block.line_start,
                "standalone status has no fact owner",
            ));
        }
        for f in &block.facts {
            directives::scan(block, f, |_, error| {
                if let Some(err) = error {
                    issues.push(err);
                }
            });
            let Some(id) = &f.id else { continue };
            if let Some(&first_local_line) = first.get(id) {
                issues.push(issue(
                    FragmentIssueKind::DuplicateId { first_local_line },
                    f.line,
                    format!("duplicate fact `{id}`"),
                ));
            } else {
                first.insert(id, line(f.line));
            }
            let mut end =
                line(f.line + block.source_text[f.span.0..f.span.1].matches('\n').count());
            if let (Some(_), Some((_, _, range))) = (f.covers, following_fence) {
                end = range.1;
                bound = Some(id.clone());
            }
            origins.push(FragmentFactOrigin {
                id: id.clone(),
                local_start_line: line(f.line),
                local_end_line: end,
            });
        }
    }
    for i in &parsed.issues {
        if i.severity != Severity::Error || i.code == IssueCode::DuplicateId {
            continue;
        }
        let kind = match i.code {
            IssueCode::MissingAnchor | IssueCode::SwallowedAnchor => FragmentIssueKind::InvalidId,
            _ => FragmentIssueKind::UnsupportedConstruct,
        };
        issues.push(issue(kind, i.line, &i.message));
    }
    if !issues.is_empty() {
        return Err(issues);
    }
    let mut out = crate::md_in::carrier_blocks(&input, &parsed).map_err(|e| {
        vec![issue(
            FragmentIssueKind::UnsupportedConstruct,
            e.line.max(1),
            e.message,
        )]
    })?;
    let consumed = bound.is_some();
    if let (Some(id), Some((lang, text, _))) = (bound, following_fence) {
        if out.last().and_then(crate::xml_support::last_unit_fact_id) != Some(&id) {
            let at = origins.last().map_or(1, |o| o.local_start_line);
            return Err(vec![issue(
                FragmentIssueKind::UnsupportedConstruct,
                at as usize,
                "this carrier cannot bind a fence in SpecDoc XML",
            )]);
        }
        out.push(Block::Fence {
            lang: lang.map(str::to_owned),
            fact: Some(id),
            text: text.into(),
        });
    }
    Ok((out, consumed, origins))
}
