//! The sections of a lowered document (PROP-083 #BODY-TEXT,
//! #BLOCKS-BEFORE-CHILDREN, #UNIT-LINE-RANGES): the outline of a file becomes
//! the sections of a `SpecDoc`, every body reaches block lowering line for
//! line, and every unit records the source lines it was read from.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#BODY-TEXT");

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use specmark::spec;
use vibe_specdoc::doc::{Block, BlockNode, Section};
use vibe_specdoc::{Relation, UnitKind};

use super::enrichment::{Owner, heading_attrs};
use super::lex::Lexed;
use crate::blocks::lower_blocks_with_origins;
use crate::diagnostic::Diagnostic;
use crate::recipe::UnitOrigin;
use crate::{DialectFactOrigin, LoweredDocument, Space};
use vibe_specdoc::doc::{SpecDoc, StatusEl, Title};

/// What the edition makes of a heading that opens a unit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitHead {
    pub id: String,
    pub key: String,
    pub kind: Option<UnitKind>,
    pub label: Option<String>,
    /// The title of the section.
    pub title: String,
    /// The dialect values of the unit's row in `LOWERED.toml`
    /// (PROP-081 #LOWERED-MANIFEST-UNIT-ATTRS).
    pub attrs: BTreeMap<String, String>,
}

/// A unit that an item line opens (a scenario, a functional requirement or a
/// success criterion), with its continuation lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemUnit {
    pub head: UnitHead,
    /// Index in `Lexed::lines` of the item line.
    pub first: usize,
    /// Index in `Lexed::lines` of its last line: the item line or its last
    /// continuation line.
    pub last: usize,
    /// Its body text, one text line per source line from `first` to `last`.
    pub text: String,
    pub relations: Vec<Relation>,
    pub status: Option<StatusEl>,
}

/// What a body holds besides its text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BodyPlan {
    /// Lines of the body that are structure and reach block lowering as
    /// empty lines (#STRUCTURE-IS-CONSUMED).
    pub consumed: Vec<usize>,
    /// The item units of the body in source order; they become the first child sections of the body's section.
    pub items: Vec<ItemUnit>,
    /// Construct lines of the body (#CONSTRUCT-LINES), ascending: each is carried as a text fence and splits the body.
    pub constructs: Vec<usize>,
}

/// The parts of a document that its outline gives.
#[derive(Debug, Default)]
pub struct Assembled {
    pub preamble: Vec<BlockNode>,
    pub sections: Vec<Section>,
    /// One origin per unit, in document order (PROP-081 #UNIT-ORIGIN).
    pub units: Vec<UnitOrigin>,
    /// What block lowering reported.
    pub diagnostics: Vec<Diagnostic>,
    pub fact_origins: Vec<DialectFactOrigin>,
    structural_ids: BTreeSet<String>,
}

impl Assembled {
    /// Resolve identities once all sections and carriers have been collected.
    pub(super) fn finish(
        mut self,
        title: Title,
        path: &str,
        file: &str,
        feature: Option<&str>,
        lexed: &Lexed,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> LoweredDocument {
        self.structural_ids.extend(title.id.iter().cloned());
        let mut doc = SpecDoc {
            title: Some(title),
            preamble: self.preamble,
            sections: self.sections,
            ..Default::default()
        };
        diagnostics.extend(self.diagnostics);
        crate::vibe_ledger::validate_document_namespace(
            &mut doc,
            file,
            lexed.title.map(|i| line_number(lexed, i)),
            &self.structural_ids,
            &mut self.units,
            &mut self.fact_origins,
            diagnostics,
        );
        LoweredDocument {
            doc,
            path: path.into(),
            source: file.into(),
            space: if feature.is_some() {
                Space::Change
            } else {
                Space::Baseline
            },
            change: feature.map(str::to_owned),
            units: self.units,
            fact_origins: self.fact_origins,
        }
    }

    fn lower(&mut self, text: &str, file: &str, first: u32) -> Vec<BlockNode> {
        let result = lower_blocks_with_origins(text, file, first);
        self.diagnostics.extend(result.diagnostics);
        self.fact_origins.extend(result.fact_origins);
        result.blocks
    }
}

/// Build the preamble and the sections of a document from its outline.
/// `heads[h]` is the unit that heading `h` opens, if any; `plans[0]` is the
/// plan of the preamble and `plans[h + 1]` the plan of the body of heading `h`.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-083#BODY-TEXT")]
pub fn assemble(
    file: &str,
    lexed: &Lexed,
    heads: &[Option<UnitHead>],
    plans: &[BodyPlan],
) -> Assembled {
    let mut out = Assembled::default();
    if let Some(front) = &lexed.front_matter {
        out.preamble.push(BlockNode::plain(Block::Fence {
            lang: Some("yaml".to_string()),
            fact: None,
            text: front.yaml.clone(),
        }));
    }
    let blocks = body_blocks(file, lexed, lexed.body(None), plans.first(), &mut out);
    out.preamble.extend(blocks);
    for (index, heading) in lexed.headings.iter().enumerate() {
        if heading.parent.is_none() {
            let section = build(file, lexed, heads, plans, index, &mut out);
            out.sections.push(section);
        }
    }
    out
}

/// The section of heading `index`, its blocks first and its child sections
/// after them (#BLOCKS-BEFORE-CHILDREN); pushes the origins of its units in
/// document order.
fn build(
    file: &str,
    lexed: &Lexed,
    heads: &[Option<UnitHead>],
    plans: &[BodyPlan],
    index: usize,
    out: &mut Assembled,
) -> Section {
    let Some(heading) = lexed.headings.get(index) else {
        return Section::default();
    };
    let mut section = match heads.get(index).and_then(Option::as_ref) {
        Some(head) => {
            out.structural_ids.insert(head.id.clone());
            out.units.push(UnitOrigin {
                id: head.id.clone(),
                start_line: line_number(lexed, heading.line),
                end_line: last_text_line(lexed, heading.line..heading.end),
                attrs: head.attrs.clone(),
            });
            Section {
                id: Some(head.id.clone()),
                title: head.title.clone(),
                kind: head.kind,
                key: Some(head.key.clone()),
                label: head.label.iter().cloned().collect(),
                ..Section::default()
            }
        }
        None => Section {
            title: heading.edition_title().into(),
            ..Section::default()
        },
    };
    heading_attrs(
        heading,
        &mut section,
        file,
        line_number(lexed, heading.line),
        last_text_line(lexed, heading.line..heading.end),
        &mut out.units,
        &mut out.diagnostics,
    );
    let mut range = lexed.body(Some(index));
    let (skip, owner) = Owner::read(
        lexed.lines[range.clone()].iter().map(|line| {
            if line.separator {
                ""
            } else {
                line.text.as_str()
            }
        }),
        file,
        line_number(lexed, range.start),
        section.id.is_some(),
        &mut out.diagnostics,
    );
    section.status = owner.status;
    section.relations = owner.relations;
    range.start += skip;
    section.blocks = body_blocks(file, lexed, range, plans.get(index + 1), out);
    if let Some(plan) = plans.get(index + 1) {
        for item in &plan.items {
            section.sections.push(item_section(file, lexed, item, out));
        }
    }
    for (child, candidate) in lexed.headings.iter().enumerate() {
        if candidate.parent == Some(index) {
            let child_section = build(file, lexed, heads, plans, child, out);
            section.sections.push(child_section);
        }
    }
    section
}

/// Lower the body `range` (#BODY-TEXT): its construct lines are carried as
/// `text` fences, and the lines before and after each are lowered on their
/// own (#CONSTRUCT-LINES).
fn body_blocks(
    file: &str,
    lexed: &Lexed,
    range: Range<usize>,
    plan: Option<&BodyPlan>,
    out: &mut Assembled,
) -> Vec<BlockNode> {
    let mut constructs: Vec<usize> = plan
        .map(|plan| {
            plan.constructs
                .iter()
                .copied()
                .filter(|index| range.contains(index))
                .collect()
        })
        .unwrap_or_default();
    constructs.sort_unstable();
    let mut blocks = Vec::new();
    let mut start = range.start;
    for construct in constructs {
        blocks.extend(part_blocks(file, lexed, start..construct, plan, out));
        if let Some(line) = lexed.lines.get(construct) {
            blocks.push(BlockNode::plain(Block::Fence {
                lang: Some("text".to_string()),
                fact: None,
                text: line.text.clone(),
            }));
        }
        start = construct + 1;
    }
    blocks.extend(part_blocks(file, lexed, start..range.end, plan, out));
    blocks
}

/// Lower the body `range` line for line (#BODY-TEXT): the title line, the
/// separator lines, the lines of a front matter and the lines the plan
/// consumes reach block lowering as empty lines, so line k of the text is
/// source line s + k - 1.
fn part_blocks(
    file: &str,
    lexed: &Lexed,
    range: Range<usize>,
    plan: Option<&BodyPlan>,
    out: &mut Assembled,
) -> Vec<BlockNode> {
    if range.is_empty() {
        return Vec::new();
    }
    let Some(first) = lexed.lines.get(range.start) else {
        return Vec::new();
    };
    let text: Vec<&str> = range
        .filter_map(|index| {
            let line = lexed.lines.get(index)?;
            Some(if consumed(lexed, plan, index) {
                ""
            } else {
                line.text.as_str()
            })
        })
        .collect();
    out.lower(&text.join("\n"), file, first.number)
}

/// Whether line `index` reaches block lowering as an empty line.
fn consumed(lexed: &Lexed, plan: Option<&BodyPlan>, index: usize) -> bool {
    lexed.lines.get(index).is_some_and(|line| line.separator)
        || lexed.title == Some(index)
        || lexed
            .front_matter
            .as_ref()
            .is_some_and(|front| index <= front.end)
        || plan.is_some_and(|plan| plan.consumed.contains(&index))
        || plan.is_some_and(|plan| {
            plan.items
                .iter()
                .any(|item| (item.first..=item.last).contains(&index))
        })
}

/// The number of line `index`.
fn line_number(lexed: &Lexed, index: usize) -> u32 {
    lexed.lines.get(index).map_or(0, |line| line.number)
}

/// The number of the last line of `range` that is neither blank nor a
/// separator line (#UNIT-LINE-RANGES).
fn last_text_line(lexed: &Lexed, range: Range<usize>) -> u32 {
    range
        .rev()
        .filter_map(|index| lexed.lines.get(index))
        .find(|line| !line.is_blank() && !line.separator)
        .map_or(0, |line| line.number)
}

/// The section of an item unit, lowered from its own body text; pushes its origin.
fn item_section(file: &str, lexed: &Lexed, item: &ItemUnit, out: &mut Assembled) -> Section {
    let first = line_number(lexed, item.first);
    out.units.push(UnitOrigin {
        id: item.head.id.clone(),
        start_line: first,
        end_line: line_number(lexed, item.last),
        attrs: item.head.attrs.clone(),
    });
    out.structural_ids.insert(item.head.id.clone());
    let blocks = out.lower(&item.text, file, first);
    Section {
        id: Some(item.head.id.clone()),
        title: item.head.title.clone(),
        kind: item.head.kind,
        key: Some(item.head.key.clone()),
        label: item.head.label.iter().cloned().collect(),
        status: item.status.clone(),
        relations: item.relations.clone(),
        blocks,
        ..Section::default()
    }
}
