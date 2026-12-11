//! OpenSpec owners contribute metadata and source positions to the unified SpecDoc.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#OPENSPEC-VIBESPECDOC-ENRICHMENT");

use super::{
    diagnostic,
    lex::{Lexed, line_number},
};
use crate::{
    Diagnostic, DialectFactOrigin, Severity, UnitOrigin,
    diagnostic::{INVALID_KEY, UNSUPPORTED_CONSTRUCT},
    vibe_ledger::{mark_authored_section, validate_document_namespace},
};
use std::{collections::BTreeSet, ops::Range};
use vibe_specdoc::{
    dialect_fragment::{
        HeadingBraceOutcome, OwnerMetaLine, parse_heading_brace_attrs, parse_owner_meta_line,
    },
    doc::{Section, SpecDoc},
};

/// The unconsumed suffix still indexes the original file. Never filter or
/// renumber lines: a fact after metadata must point into the editable source.
pub(super) fn owner_body(
    lexed: &Lexed,
    file: &str,
    body: Range<usize>,
    section: &mut Section,
    diagnostics: &mut Vec<Diagnostic>,
) -> Range<usize> {
    for i in body.clone() {
        let line = lexed.lines[i].trim();
        if line.is_empty() {
            continue;
        }
        if lexed.masked[i] {
            return i..body.end;
        }
        let message = match parse_owner_meta_line(line) {
            OwnerMetaLine::NotMetadata => return i..body.end,
            OwnerMetaLine::Status(status) if section.status.is_none() => {
                section.status = Some(status);
                continue;
            }
            OwnerMetaLine::Status(_) => "the owner already has a status".into(),
            OwnerMetaLine::Relation(relation) if section.id.is_some() => {
                section.relations.push(relation);
                continue;
            }
            OwnerMetaLine::Relation(_) => {
                "an owner relation requires a section id; give this heading a {#id}".into()
            }
            OwnerMetaLine::Invalid(message) => message,
        };
        let line = line_number(i);
        diagnostics.push(diagnostic(
            Severity::Error,
            UNSUPPORTED_CONSTRUCT,
            message,
            file,
            Some((line, line)),
        ));
    }
    body.end..body.end
}

pub(super) fn extra_heading(
    section: &mut Section,
    (start_line, end_line): (u32, u32),
    file: &str,
    units: &mut Vec<UnitOrigin>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let (code, message) = match parse_heading_brace_attrs(&section.title) {
        HeadingBraceOutcome::Plain => return,
        HeadingBraceOutcome::Invalid(message) => (UNSUPPORTED_CONSTRUCT, message),
        HeadingBraceOutcome::Parsed {
            clean_title,
            id,
            kind,
            key,
            labels,
        } => {
            if matches!(id.as_str(), "Purpose" | "Requirements")
                || ["Purpose", "Requirements"]
                    .iter()
                    .any(|name| clean_title.eq_ignore_ascii_case(name))
            {
                (
                    INVALID_KEY,
                    "Purpose and Requirements are reserved OpenSpec sections".into(),
                )
            } else {
                section.title = clean_title;
                section.id = Some(id.clone());
                section.kind = kind;
                section.key = key;
                section.label = labels;
                let mut origin = UnitOrigin {
                    id,
                    start_line,
                    end_line,
                    attrs: Default::default(),
                };
                mark_authored_section(&mut origin);
                units.push(origin);
                return;
            }
        }
    };
    diagnostics.push(diagnostic(
        Severity::Error,
        code,
        message,
        file,
        Some((start_line, start_line)),
    ));
}

pub(super) fn validate_namespace(
    doc: &mut SpecDoc,
    file: &str,
    title_line: Option<usize>,
    units: &mut Vec<UnitOrigin>,
    facts: &mut Vec<DialectFactOrigin>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    // Edition-created origins are bare; brace-authored ones carry the
    // ledger's temporary marker until validation consumes it.
    let mut ids: BTreeSet<_> = units
        .iter()
        .filter(|u| u.attrs.is_empty())
        .map(|u| u.id.clone())
        .collect();
    ids.extend(["Purpose".into(), "Requirements".into()]);
    ids.extend(doc.title.iter().filter_map(|t| t.id.clone()));
    validate_document_namespace(
        doc,
        file,
        title_line.map(line_number),
        &ids,
        units,
        facts,
        diagnostics,
    );
}
