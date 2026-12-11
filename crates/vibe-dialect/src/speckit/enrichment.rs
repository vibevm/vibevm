//! Interpret the SpecDoc annotations that belong to a SpecKit section owner.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#SPECKIT-VIBESPECDOC-ENRICHMENT");

use vibe_specdoc::dialect_fragment::{HeadingBraceOutcome, OwnerMetaLine, parse_owner_meta_line};
use vibe_specdoc::doc::{Relation, Section, StatusEl};

use super::lex::Heading;
use crate::UnitOrigin;
use crate::diagnostic::{Diagnostic, INVALID_KEY, Severity, UNSUPPORTED_CONSTRUCT};
use crate::vibe_ledger::mark_authored_section;

fn error(file: &str, line: u32, code: &'static str, message: String) -> Diagnostic {
    Diagnostic {
        severity: Severity::Error,
        code,
        message,
        file: Some(file.into()),
        start_line: Some(line),
        end_line: Some(line),
        address: None,
        fix: None,
    }
}

/// The edition has already assigned any structural identity. A brace block
/// can confirm that identity and add labels, but cannot replace it.
pub(super) fn heading_attrs(
    heading: &Heading,
    section: &mut Section,
    file: &str,
    first: u32,
    last: u32,
    units: &mut Vec<UnitOrigin>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    match &heading.brace {
        HeadingBraceOutcome::Plain => (),
        HeadingBraceOutcome::Invalid(msg) => {
            diagnostics.push(error(file, first, INVALID_KEY, msg.clone()))
        }
        HeadingBraceOutcome::Parsed {
            id,
            kind,
            key,
            labels,
            ..
        } => {
            if let Some(structural) = &section.id {
                if id != structural
                    || kind.is_some() && kind != &section.kind
                    || key.is_some() && key != &section.key
                {
                    diagnostics.push(error(
                        file,
                        first,
                        INVALID_KEY,
                        format!("brace attributes disagree with structural unit `{structural}`"),
                    ));
                } else {
                    section.label.extend_from_slice(labels);
                }
            } else {
                section.id = Some(id.clone());
                section.kind = *kind;
                section.key = key.clone();
                section.label = labels.clone();
                let mut origin = UnitOrigin {
                    id: id.clone(),
                    start_line: first,
                    end_line: last,
                    attrs: Default::default(),
                };
                mark_authored_section(&mut origin);
                units.push(origin);
            }
        }
    }
}

#[derive(Default)]
pub(super) struct Owner {
    pub status: Option<StatusEl>,
    pub relations: Vec<Relation>,
}

impl Owner {
    /// Consume only the leading metadata, never a later line of prose or a
    /// literal code block. The returned count includes intervening blank lines.
    pub fn read<'a>(
        lines: impl Iterator<Item = &'a str>,
        file: &str,
        first: u32,
        has_id: bool,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> (usize, Self) {
        let mut owner = Self::default();
        let mut consumed = 0;
        for (i, text) in lines.enumerate() {
            if text.trim().is_empty() {
                continue;
            }
            if text.starts_with("    ") || text.starts_with('\t') {
                break;
            }
            let at = first.saturating_add(u32::try_from(i).unwrap_or(u32::MAX));
            match parse_owner_meta_line(text.trim()) {
                OwnerMetaLine::NotMetadata => break,
                OwnerMetaLine::Status(s) if owner.status.is_none() => owner.status = Some(s),
                OwnerMetaLine::Relation(r) if has_id => owner.relations.push(r),
                other => {
                    let msg = match other {
                        OwnerMetaLine::Invalid(msg) => msg,
                        OwnerMetaLine::Relation(_) => {
                            "a relation requires a section with an id".into()
                        }
                        _ => "duplicate section status".into(),
                    };
                    diagnostics.push(error(file, at, UNSUPPORTED_CONSTRUCT, msg));
                }
            }
            consumed = i + 1;
        }
        (consumed, owner)
    }
}
