//! Paragraphs, fences and opaque blocks of a unit body (PROP-081 §5).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#BLOCK-LOWERING");

use vibe_dialect::blocks::lower_blocks;
use vibe_dialect::{Diagnostic, Severity};
use vibe_specdoc::doc::{Block, BlockNode, Section, SpecDoc, Unit};

const FILE: &str = "specs/session/spec.md";

fn paragraph(text: &str) -> Block {
    Block::Paragraph(Unit {
        fact: None,
        text: text.to_string(),
    })
}

fn fence(lang: &str, text: &str) -> Block {
    Block::Fence {
        lang: Some(lang.to_string()),
        fact: None,
        text: text.to_string(),
    }
}

fn opaque(message: &str, start: u32, end: u32) -> Diagnostic {
    Diagnostic {
        severity: Severity::Info,
        code: "opaque-block",
        message: message.to_string(),
        file: Some(FILE.to_string()),
        start_line: Some(start),
        end_line: Some(end),
        address: None,
        fix: None,
    }
}

fn blocks_of(nodes: &[BlockNode]) -> Vec<Block> {
    assert!(nodes.iter().all(|node| node.when.is_none()));
    nodes.iter().map(|node| node.block.clone()).collect()
}

const PLAIN: &str = "The system SHALL end a session\n  after 15 minutes without activity.\n\n```toml \nkey = \"value\"\n```\n\nSecond paragraph with *emphasis* and `code`.\n";

const OTHERS: &str = "Intro.\n\n<div>\nraw\n</div>\n\n### Notes\n\n    indented code\n\n---\n";

#[test]
fn paragraphs_and_fences_map_to_pivot_blocks() {
    let (nodes, diagnostics) = lower_blocks(PLAIN, FILE, 1);
    assert_eq!(
        blocks_of(&nodes),
        vec![
            paragraph("The system SHALL end a session\nafter 15 minutes without activity."),
            fence("toml", "key = \"value\""),
            paragraph("Second paragraph with *emphasis* and `code`."),
        ]
    );
    assert!(diagnostics.is_empty());
}

#[test]
fn other_blocks_are_carried_verbatim_with_a_diagnostic() {
    let (nodes, diagnostics) = lower_blocks(OTHERS, FILE, 10);
    assert_eq!(
        blocks_of(&nodes),
        vec![
            paragraph("Intro."),
            fence("text", "<div>\nraw\n</div>"),
            fence("text", "### Notes"),
            fence("text", "    indented code"),
            fence("text", "---"),
        ]
    );
    assert_eq!(
        diagnostics,
        vec![
            opaque("an HTML block is kept verbatim as text", 12, 14),
            opaque(
                "a heading inside the body of a unit is kept verbatim as text",
                16,
                16
            ),
            opaque(
                "a block that the lowered model cannot hold is kept verbatim as text",
                18,
                18
            ),
            opaque(
                "a block that the lowered model cannot hold is kept verbatim as text",
                20,
                20
            ),
        ]
    );
}

#[test]
fn a_paragraph_that_begins_like_a_fact_is_opaque() {
    let fact = "a block that begins like a Vibe fact is kept verbatim as text, so that no reader mints a fact from it";
    let (nodes, diagnostics) = lower_blocks(
        "@fact:X claims something.\n\nPlain.\n\nText\n##Anchor line\n\n  @status:spec/done here\n",
        FILE,
        1,
    );
    assert_eq!(
        blocks_of(&nodes),
        vec![
            fence("text", "@fact:X claims something."),
            paragraph("Plain."),
            fence("text", "Text\n##Anchor line"),
            fence("text", "  @status:spec/done here"),
        ]
    );
    assert_eq!(
        diagnostics,
        vec![opaque(fact, 1, 1), opaque(fact, 5, 6), opaque(fact, 8, 8)]
    );
}

#[test]
fn lowered_blocks_survive_the_xml_round_trip() {
    let mut blocks = lower_blocks(PLAIN, FILE, 1).0;
    blocks.extend(lower_blocks(OTHERS, FILE, 10).0);
    let doc = SpecDoc {
        sections: vec![Section {
            id: Some("Unit".to_string()),
            title: "Unit".to_string(),
            blocks,
            ..Default::default()
        }],
        ..Default::default()
    };
    let xml = vibe_specdoc::to_xml(&doc);
    assert_eq!(vibe_specdoc::from_xml(&xml).unwrap(), doc);
}
