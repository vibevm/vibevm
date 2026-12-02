//! Unit tests of the lexer of `speckit/1.4` (PROP-083 section 3).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#LEXING-NORMALISATION");

use super::lex::{Lexed, Outline, lex};
use crate::diagnostic::{Diagnostic, Severity};

fn texts(text: &str) -> Vec<String> {
    lex("specs/f/plan.md", text, Outline::Plain)
        .lines
        .into_iter()
        .map(|line| line.text)
        .collect()
}

fn masked(lexed: &Lexed) -> Vec<u32> {
    lexed
        .lines
        .iter()
        .filter(|line| line.masked)
        .map(|line| line.number)
        .collect()
}

fn separators(lexed: &Lexed) -> Vec<u32> {
    lexed
        .lines
        .iter()
        .filter(|line| line.separator)
        .map(|line| line.number)
        .collect()
}

/// (line number, level, text, parent, end index) of every heading.
fn headings(lexed: &Lexed) -> Vec<(u32, usize, &str, Option<usize>, usize)> {
    lexed
        .headings
        .iter()
        .map(|h| {
            (
                lexed.lines[h.line].number,
                h.level,
                h.text.as_str(),
                h.parent,
                h.end,
            )
        })
        .collect()
}

fn unclosed(message: &str, start: u32, end: u32) -> Diagnostic {
    Diagnostic {
        severity: Severity::Warning,
        code: "unsupported-construct",
        message: message.to_string(),
        file: Some("specs/f/spec.md".to_string()),
        start_line: Some(start),
        end_line: Some(end),
        address: None,
        fix: None,
    }
}

#[test]
fn normalisation_numbers_lines_and_strips_trailing_blanks() {
    let lexed = lex(
        "f.md",
        "\u{feff}# Title  \r\nA\tB \t\r\n\r\nlast\rline",
        Outline::Plain,
    );
    let lines: Vec<(u32, &str)> = lexed
        .lines
        .iter()
        .map(|line| (line.number, line.text.as_str()))
        .collect();
    assert_eq!(
        lines,
        vec![(1, "# Title"), (2, "A\tB"), (3, ""), (4, "last\rline")]
    );
    assert!(texts("").is_empty());
    assert_eq!(texts("\n"), vec![String::new()]);
    assert_eq!(texts("a\n"), vec!["a".to_string()]);
    assert_eq!(texts("a\n\n"), vec!["a".to_string(), String::new()]);
    assert_eq!(texts("  lead\r\r\n"), vec!["  lead\r".to_string()]);
}

#[test]
fn fences_mask_their_lines() {
    let text = "## A\n```text\n## not a heading\n```\n~~~~\n## also not\n~~~\n~~~~~\n## B\n``` x ` y\n## C\n  ```\n## in an indented fence\n  ```\n";
    let lexed = lex("specs/f/spec.md", text, Outline::Spec);
    assert_eq!(masked(&lexed), vec![2, 3, 4, 5, 6, 7, 8, 12, 13, 14]);
    assert_eq!(
        headings(&lexed),
        vec![
            (1, 2, "A", None, 8),
            (9, 2, "B", None, 10),
            (11, 2, "C", None, 14)
        ]
    );
    assert!(lexed.diagnostics.is_empty());
}

#[test]
fn comments_mask_their_lines_in_one_pass_with_fences() {
    let text = "<!-- one line -->\n## A\n  <!--\n## hidden\n```\n-->\n```\n<!--\n```\n## B\ntext <!-- no opening\n## C\n";
    let lexed = lex("specs/f/spec.md", text, Outline::Spec);
    assert_eq!(masked(&lexed), vec![1, 3, 4, 5, 6, 7, 8, 9]);
    let found: Vec<(u32, &str)> = headings(&lexed).into_iter().map(|h| (h.0, h.2)).collect();
    assert_eq!(found, vec![(2, "A"), (10, "B"), (12, "C")]);
    assert!(lexed.diagnostics.is_empty());
}

#[test]
fn unclosed_regions_mask_to_the_end_and_are_reported() {
    let fence = lex("specs/f/spec.md", "## A\n```\n## B\n", Outline::Spec);
    assert_eq!(masked(&fence), vec![2, 3]);
    assert_eq!(headings(&fence), vec![(1, 2, "A", None, 3)]);
    assert_eq!(
        fence.diagnostics,
        vec![unclosed(
            "the fence opened at line 2 is never closed; every later line of the file is its content",
            2,
            3
        )]
    );
    let comment = lex("specs/f/spec.md", "# T\n<!--\n## A\n", Outline::Spec);
    assert_eq!(masked(&comment), vec![2, 3]);
    assert!(comment.headings.is_empty());
    assert_eq!(
        comment.diagnostics,
        vec![unclosed(
            "the comment opened at line 2 is never closed; every later line of the file is its content",
            2,
            3
        )]
    );
}

#[test]
fn front_matter_is_masked_and_kept_as_yaml() {
    let text = "---\ndescription: \"Task list\"\nkind: tasks\n---\n# Tasks\n---\n\n---\n";
    let lexed = lex("specs/f/tasks.md", text, Outline::Plain);
    let front = lexed.front_matter.clone().expect("a front matter");
    assert_eq!(front.end, 3);
    assert_eq!(front.yaml, "description: \"Task list\"\nkind: tasks");
    assert_eq!(masked(&lexed), vec![1, 2, 3, 4]);
    assert_eq!(lexed.title, Some(4));
    assert_eq!(separators(&lexed), vec![6, 8]);
    let without = lex("specs/f/plan.md", "---\ntext\n", Outline::Plain);
    assert_eq!(without.front_matter, None);
    assert!(masked(&without).is_empty());
    assert_eq!(separators(&without), vec![1]);
}

#[test]
fn separator_lines_follow_blank_title_or_heading_lines() {
    let text = "## A\n---\ntext\n---\n\n---\n```\n\n---\n```\n";
    let lexed = lex("specs/f/spec.md", text, Outline::Spec);
    assert_eq!(separators(&lexed), vec![2, 6]);
}

#[test]
fn the_outline_has_two_levels_in_spec_and_five_in_plain_files() {
    let text = "# Title\n## A\n### B\n#### four\n## C\n##### five\n##x\n## \n";
    let spec = lex("specs/f/spec.md", text, Outline::Spec);
    assert_eq!(spec.title, Some(0));
    assert_eq!(
        headings(&spec),
        vec![
            (2, 2, "A", None, 4),
            (3, 3, "B", Some(0), 4),
            (5, 2, "C", None, 8)
        ]
    );
    assert_eq!(spec.body(None), 0..1);
    assert_eq!(spec.body(Some(0)), 2..2);
    assert_eq!(spec.body(Some(1)), 3..4);
    assert_eq!(spec.body(Some(2)), 5..8);
    let plain = lex("specs/f/plan.md", text, Outline::Plain);
    assert_eq!(
        headings(&plain),
        vec![
            (2, 2, "A", None, 4),
            (3, 3, "B", Some(0), 4),
            (4, 4, "four", Some(1), 4),
            (5, 2, "C", None, 8),
            (6, 5, "five", Some(3), 8)
        ]
    );
    assert_eq!(plain.body(Some(1)), 3..3);
    assert_eq!(plain.body(Some(2)), 4..4);
    assert_eq!(plain.body(Some(4)), 6..8);
}

#[test]
fn the_title_line_is_the_first_hash_line_outside_masks() {
    let lexed = lex(
        "specs/f/spec.md",
        "```\n# Not the title\n```\n#  Spaced\n# Later\n",
        Outline::Spec,
    );
    assert_eq!(lexed.title, Some(3));
    assert_eq!(lexed.lines[3].text, "#  Spaced");
    assert_eq!(
        lex("specs/f/spec.md", "#\n# \n#x\n", Outline::Spec).title,
        None
    );
}
