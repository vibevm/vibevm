//! The sections of a lowered document (PROP-083 #BODY-TEXT,
//! #BLOCKS-BEFORE-CHILDREN, #UNIT-LINE-RANGES): the outline of a file becomes
//! the sections of a `SpecDoc`, every body reaches block lowering line for
//! line, and every unit records the source lines it was read from.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#BODY-TEXT");

use std::collections::BTreeMap;
use std::ops::Range;

use specmark::spec;
use vibe_specdoc::UnitKind;
use vibe_specdoc::doc::{Block, BlockNode, Section};

use super::lex::Lexed;
use crate::blocks::lower_blocks;
use crate::diagnostic::Diagnostic;
use crate::recipe::UnitOrigin;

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

/// What a body holds besides its text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BodyPlan {
    /// Lines of the body that are structure and reach block lowering as
    /// empty lines (#STRUCTURE-IS-CONSUMED).
    pub consumed: Vec<usize>,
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
    let (blocks, found) = body_blocks(file, lexed, lexed.body(None), plans.first());
    out.preamble.extend(blocks);
    out.diagnostics.extend(found);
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
                label: head.label.clone(),
                ..Section::default()
            }
        }
        None => Section {
            title: heading.text.clone(),
            ..Section::default()
        },
    };
    let (blocks, found) = body_blocks(file, lexed, lexed.body(Some(index)), plans.get(index + 1));
    section.blocks = blocks;
    out.diagnostics.extend(found);
    for (child, candidate) in lexed.headings.iter().enumerate() {
        if candidate.parent == Some(index) {
            let child_section = build(file, lexed, heads, plans, child, out);
            section.sections.push(child_section);
        }
    }
    section
}

/// Lower the body `range` line for line (#BODY-TEXT): the title line, the
/// separator lines, the lines of a front matter and the lines the plan
/// consumes reach block lowering as empty lines, so line k of the text is
/// source line s + k - 1.
fn body_blocks(
    file: &str,
    lexed: &Lexed,
    range: Range<usize>,
    plan: Option<&BodyPlan>,
) -> (Vec<BlockNode>, Vec<Diagnostic>) {
    if range.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let Some(first) = lexed.lines.get(range.start) else {
        return (Vec::new(), Vec::new());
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
    lower_blocks(&text.join("\n"), file, first.number)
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
