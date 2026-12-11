//! The lexer of the edition openspec/2.2 (PROP-082 section 2).
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#LEXING-NORMALISATION");

use super::lex::*;
use vibe_specdoc::doc::{Block, BlockNode, Unit};

#[test]
fn normalisation_numbers_lines() {
    assert_eq!(
        lex(b"\xEF\xBB\xBF# T\r\nA\rB\nC\n").unwrap().lines,
        ["# T", "A\rB", "C"]
    );
    assert!(lex(b"").unwrap().is_empty());
    assert_eq!(lex(b"\n").unwrap().lines, [""]);
    assert_eq!(lex(b"a").unwrap().lines, ["a"]);
    assert!(lex(&[0xff]).is_none());
    assert_eq!(line_number(0), 1);
    assert_eq!(line_number(usize::MAX), u32::MAX);
    assert!(is_blank(" \t"));
    assert!(!is_blank("\u{a0}"));
    assert!(!has_text("\u{a0}"));
}

#[test]
fn fences_mask_their_lines() {
    let lines: Vec<String> = [
        "Intro",
        "```markdown",
        "## Requirements",
        "```",
        "## Purpose",
        "~~~~",
        "### Requirement: Hidden",
        "~~~",
        "#### Scenario: Hidden",
        "~~~~~",
        "After",
        "``` not `a fence`",
        "## Visible",
        "    ````",
        "```",
        "still masked",
        "````  ",
        "end",
    ]
    .iter()
    .map(|line| line.to_string())
    .collect();
    assert_eq!(
        mask_fences(&lines),
        [
            false, true, true, true, false, true, true, true, true, true, false, false, false,
            true, true, true, true, false
        ]
    );
    assert_eq!(lex(b"~~~\n```\n~~~ trailing\nx").unwrap().masked, [true; 4]);
}

#[test]
fn headings_and_titles() {
    assert_eq!(
        heading("## Purpose"),
        Some(Heading {
            level: 2,
            title: "Purpose".into()
        })
    );
    assert_eq!(heading("###### Six").unwrap().level, 6);
    assert_eq!(heading("##\tTab").unwrap().title, "Tab");
    for line in ["#x", "####### x", " # x", "## "] {
        assert_eq!(heading(line), None, "{line:?}");
    }
    assert_eq!(
        heading("##  "),
        Some(Heading {
            level: 2,
            title: String::new()
        })
    );
    for (input, expected) in [
        ("C#", "C#"),
        ("Login ##", "Login"),
        ("Login ## ", "Login"),
        ("Login\t#", "Login"),
        ("##", "##"),
        ("Login #x", "Login #x"),
        ("Purpose # #", "Purpose #"),
    ] {
        assert_eq!(heading_title(input), expected);
    }
    for line in ["## x", "##\tx", "## "] {
        assert!(is_boundary_line(line));
    }
    for line in ["### x", "##x", "##"] {
        assert!(!is_boundary_line(line));
    }
}

#[test]
fn requirement_and_scenario_headers() {
    for (line, key) in [
        ("### Requirement: Idle timeout", "Idle timeout"),
        ("###Requirement: X", "X"),
        ("### requirement: X", "X"),
        ("### REQUIREMENT:X", "X"),
        ("### Requirement: ", ""),
        ("### Requirement: C#", "C#"),
        ("### Requirement: Login ##", "Login"),
        ("###  Requirement:  Spaced  name  ", "Spaced  name"),
    ] {
        assert_eq!(requirement_header_key(line).as_deref(), Some(key));
    }
    for line in ["#### Requirement: X", "### Requirement:", "### Notes"] {
        assert!(requirement_header_key(line).is_none());
    }
    for line in ["#### Scenario: Active session is kept", "#### "] {
        assert!(is_scenario_header_line(line));
    }
    for line in ["####x", "##### x"] {
        assert!(!is_scenario_header_line(line));
    }
    for (line, key) in [
        (
            "#### Scenario: Active session is kept",
            "Active session is kept",
        ),
        ("#### scenario:x", "x"),
        ("#### Plain name ##", "Plain name"),
        ("#### Scenario:", ""),
    ] {
        assert_eq!(scenario_key(line), key);
    }
    for line in ["# x", "### x", "#### x", "## "] {
        assert!(ends_scenario_body_line(line));
    }
    for line in ["##### x", "#x"] {
        assert!(!ends_scenario_body_line(line));
    }
}

#[test]
fn masked_lines_are_never_structure() {
    let lexed = lex(b"## Purpose\n```\n## Requirements\n### Requirement: Hidden\n#### Scenario: Hidden\n```\n#### Scenario: Seen\n").unwrap();
    assert!(lexed.is_boundary(0));
    assert!(!lexed.is_boundary(2));
    assert_eq!(lexed.heading(2), None);
    assert_eq!(lexed.requirement_header(3), None);
    assert!(!lexed.is_scenario_header(4));
    assert!(lexed.is_scenario_header(6));
    assert!(lexed.ends_scenario_body(6));
    assert!(!lexed.ends_scenario_body(4));
    assert_eq!(lexed.heading(99), None);
}

fn paragraph(s: &str) -> BlockNode {
    BlockNode::plain(Block::Paragraph(Unit {
        fact: None,
        text: s.into(),
    }))
}
fn text_fence(s: &str) -> BlockNode {
    BlockNode::plain(Block::Fence {
        lang: Some("text".into()),
        fact: None,
        text: s.into(),
    })
}

#[test]
fn lines_to_blocks_carries_text_and_omits_lines() {
    let lexed = lex(b"First paragraph\n\n### Notes\nSecond\n**Refines**: spec://org.acme/x/common/A#B\nThird\n   \n").unwrap();
    let role = |i| match i {
        2 => LineRole::Text,
        4 => LineRole::Omit,
        _ => LineRole::Markdown,
    };
    let (blocks, diagnostics) = lines_to_blocks(
        &lexed,
        "specs/s/spec.md",
        0..lexed.len(),
        &mut Vec::new(),
        role,
    );
    assert!(diagnostics.is_empty());
    assert_eq!(
        blocks,
        [
            paragraph("First paragraph"),
            text_fence("### Notes"),
            paragraph("Second"),
            paragraph("Third")
        ]
    );
}

#[test]
fn lines_to_blocks_numbers_diagnostics_from_the_run() {
    let lexed = lex(b"skip\nskip\ntext\n\n##### Deep\n").unwrap();
    let (blocks, diagnostics) = lines_to_blocks(&lexed, "f.md", 2..5, &mut Vec::new(), |_| {
        LineRole::Markdown
    });
    assert_eq!(blocks, [paragraph("text"), text_fence("##### Deep")]);
    assert_eq!(diagnostics.len(), 1);
    let diag = &diagnostics[0];
    assert_eq!(diag.code, "opaque-block");
    assert_eq!(diag.file.as_deref(), Some("f.md"));
    assert_eq!(diag.start_line, Some(5));
    assert_eq!(diag.end_line, Some(5));
}
