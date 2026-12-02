//! Shared authored-fact traversal and package adoption counts.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-046#laws");

use vibe_specdoc::UnitKind;
use vibe_specdoc::doc::{Block, BlockNode, Section, SpecDoc, Unit};

use crate::{FactOrigin, FactStatus, Registry};

/// One authored fact extracted from a materialised package document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthoredFact {
    pub address: String,
    pub requirements: Option<progress_core::model::ArtifactRequirements>,
    pub status: Option<FactStatus>,
    /// `Some` when the status state of the fact, or of the kinded section
    /// the row stands for, is `void`: the address is a tombstone, with the
    /// full address of its heir when the status names one (PROP-078
    /// ##UNITS-REPORT-RELATION-STATE).
    pub tombstone: Option<crate::Tombstone>,
}

/// Consumer adoption counts for one source package.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AdoptionCounts {
    pub adopted: usize,
    pub indeterminate: usize,
    pub total_authored: usize,
}

/// Extract every addressed fact through the PROP-045 pivot IR.
/// Both `adopt` and `report` call this traversal, so nested sections and
/// compound blocks cannot drift between the two CLI surfaces.
/// Every section of kind `req` or `principle` that has an id adds one row of its own
/// (PROP-078 ##REQUIREMENT-ROWS-FOR-KINDED-SECTIONS).
pub fn authored_facts(doc: &SpecDoc, address_prefix: &str) -> Vec<AuthoredFact> {
    let mut out = Vec::new();
    collect_blocks(&doc.preamble, address_prefix, &mut out);
    for section in &doc.sections {
        collect_section(section, address_prefix, &mut out);
    }
    out
}

/// Join consumer registry state with the authored addresses found in a slot.
pub fn adoption_counts(
    registry: &Registry,
    package: &str,
    authored: &[AuthoredFact],
) -> AdoptionCounts {
    let mut counts = AdoptionCounts {
        total_authored: authored.len(),
        ..AdoptionCounts::default()
    };
    for entry in registry.entries().filter(|entry| {
        entry.origin == FactOrigin::Package && entry.package.as_deref() == Some(package)
    }) {
        if entry.status.is_some() {
            counts.adopted += 1;
        } else {
            counts.indeterminate += 1;
        }
    }
    counts
}

/// The row of one section of kind `req` or `principle` that has an id
/// (PROP-078 ##REQUIREMENT-ROWS-FOR-KINDED-SECTIONS).
fn kinded_row(section: &Section, prefix: &str) -> Option<AuthoredFact> {
    let id = section.id.as_deref()?;
    if !matches!(section.kind, Some(UnitKind::Req | UnitKind::Principle)) {
        return None;
    }
    let address = format!("{prefix}{id}");
    let tombstone = crate::Tombstone::of(section.status.as_ref(), &address);
    Some(AuthoredFact {
        address,
        requirements: None,
        status: section
            .status
            .as_ref()
            .map(|status| FactStatus::new(status.stage, status.state)),
        tombstone,
    })
}

/// Only the rows of kinded sections, in document order — what a scan
/// that took its fact rows from the Markdown projection adds from the
/// directly read XML (PROP-078 ##KINDED-SECTIONS-READ-XML-DIRECTLY).
pub(crate) fn kinded_section_rows(doc: &SpecDoc, address_prefix: &str) -> Vec<AuthoredFact> {
    fn walk(section: &Section, prefix: &str, out: &mut Vec<AuthoredFact>) {
        out.extend(kinded_row(section, prefix));
        for child in &section.sections {
            walk(child, prefix, out);
        }
    }
    let mut out = Vec::new();
    for section in &doc.sections {
        walk(section, address_prefix, &mut out);
    }
    out
}

fn collect_section(section: &Section, prefix: &str, out: &mut Vec<AuthoredFact>) {
    out.extend(kinded_row(section, prefix));
    collect_blocks(&section.blocks, prefix, out);
    for child in &section.sections {
        collect_section(child, prefix, out);
    }
}

fn collect_blocks(blocks: &[BlockNode], prefix: &str, out: &mut Vec<AuthoredFact>) {
    for node in blocks {
        match &node.block {
            Block::Paragraph(unit) | Block::Quote(unit) => collect_unit(unit, prefix, out),
            Block::List { items, .. } => {
                for unit in items {
                    collect_unit(unit, prefix, out);
                }
            }
            Block::Table { rows } => {
                for unit in rows.iter().flatten() {
                    collect_unit(unit, prefix, out);
                }
            }
            Block::Fence { .. } => {}
            // The documentation genre's own units: a `note` body and a
            // `figure` caption are units like any other, so an anchor on
            // one is an authored fact. The rest carry no unit.
            Block::Note { body, .. } => collect_unit(body, prefix, out),
            Block::Figure { caption, .. } => collect_unit(caption, prefix, out),
            Block::Example { .. }
            | Block::ExampleRef { .. }
            | Block::Rule { .. }
            | Block::Derived { .. }
            | Block::Prompt { .. } => {}
        }
    }
}

fn collect_unit(unit: &Unit, prefix: &str, out: &mut Vec<AuthoredFact>) {
    let Some(fact) = unit.fact.as_ref() else {
        return;
    };
    let Some(id) = fact.id.as_deref() else {
        return;
    };
    let status = fact
        .status
        .as_ref()
        .map(|status| FactStatus::new(status.stage, status.state));
    let address = format!("{prefix}{id}");
    let tombstone = crate::Tombstone::of(fact.status.as_ref(), &address);
    out.push(AuthoredFact {
        address,
        requirements: fact.requirements.clone(),
        status,
        tombstone,
    });
}
