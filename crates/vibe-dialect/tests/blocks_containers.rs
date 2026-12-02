//! Lists, tables and block quotes of a unit body (PROP-081 #BLOCK-MAPPING, #OPAQUE-BLOCKS).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#BLOCK-MAPPING");

use vibe_dialect::blocks::lower_blocks;
use vibe_dialect::{Diagnostic, Severity};
use vibe_specdoc::doc::{Block, BlockNode, Section, SpecDoc, Unit};

const FILE: &str = "specs/session/spec.md";
const OTHER: &str = "a block that the lowered model cannot hold is kept verbatim as text";
const FACT: &str = "a block that begins like a Vibe fact is kept verbatim as text, so that no reader mints a fact from it";

fn unit(text: &str) -> Unit {
    Unit {
        fact: None,
        text: text.to_string(),
    }
}

fn fence(text: &str) -> Block {
    Block::Fence {
        lang: Some("text".to_string()),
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
    nodes.iter().map(|node| node.block.clone()).collect()
}

const CONTAINERS: &str = "- **WHEN** a request arrives\n- **THEN** the session\n  stays open\n\n1. first\n2. second\n\n| Name | Value |\n| ---- | ----- |\n| a    | `x`   |\n\n> Quoted line\n> continues here.\n";

#[test]
fn lists_tables_and_quotes_map_to_pivot_blocks() {
    let (nodes, diagnostics) = lower_blocks(CONTAINERS, FILE, 1);
    assert_eq!(
        blocks_of(&nodes),
        vec![
            Block::List {
                ordered: false,
                items: vec![
                    unit("**WHEN** a request arrives"),
                    unit("**THEN** the session\nstays open"),
                ],
            },
            Block::List {
                ordered: true,
                items: vec![unit("first"), unit("second")],
            },
            Block::Table {
                rows: vec![
                    vec![unit("Name"), unit("Value")],
                    vec![unit("a"), unit("`x`")],
                ],
            },
            Block::Quote(unit("Quoted line\ncontinues here.")),
        ]
    );
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
}

#[test]
fn containers_the_model_cannot_hold_are_opaque() {
    let (nodes, diagnostics) = lower_blocks(
        "3. starts at three\n4. four\n\n- outer\n  - nested\n\n> # Heading in a quote\n\n| A |\n| - |\n| x \\| y |\n",
        FILE,
        1,
    );
    assert_eq!(
        blocks_of(&nodes),
        vec![
            fence("3. starts at three\n4. four"),
            fence("- outer\n  - nested"),
            fence("> # Heading in a quote"),
            fence("| A |\n| - |\n| x \\| y |"),
        ]
    );
    assert_eq!(
        diagnostics,
        vec![
            opaque(OTHER, 1, 2),
            opaque(OTHER, 4, 5),
            opaque(OTHER, 7, 7),
            opaque(OTHER, 9, 11),
        ]
    );
}

#[test]
fn containers_with_fact_tokens_are_opaque() {
    let (nodes, diagnostics) = lower_blocks(
        "- plain item\n- @status:impl/done claimed\n\n| Cell |\n| ---- |\n| ##Anchor |\n\n> quoted\n> @requires: x\n",
        FILE,
        1,
    );
    assert_eq!(
        blocks_of(&nodes),
        vec![
            fence("- plain item\n- @status:impl/done claimed"),
            fence("| Cell |\n| ---- |\n| ##Anchor |"),
            fence("> quoted\n> @requires: x"),
        ]
    );
    assert_eq!(
        diagnostics,
        vec![opaque(FACT, 1, 2), opaque(FACT, 4, 6), opaque(FACT, 8, 9)]
    );
}

#[test]
fn mapped_containers_survive_the_xml_round_trip() {
    let doc = SpecDoc {
        sections: vec![Section {
            id: Some("Unit".to_string()),
            title: "Unit".to_string(),
            blocks: lower_blocks(CONTAINERS, FILE, 1).0,
            ..Default::default()
        }],
        ..Default::default()
    };
    let xml = vibe_specdoc::to_xml(&doc);
    assert_eq!(vibe_specdoc::from_xml(&xml).unwrap(), doc);
}
