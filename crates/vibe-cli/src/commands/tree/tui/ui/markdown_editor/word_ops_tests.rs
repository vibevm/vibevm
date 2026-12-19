#![deny(unsafe_code)]
use super::super::editor_chrome::contribution::*;
use super::*;
use ratatui_core::layout::Rect;
use ratatui_crossterm::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
use std::time::{Duration, Instant};
fn editor(text: &str) -> MarkdownEditor {
    MarkdownEditor::new(text, "test", UiLang::En)
}
fn action(e: &mut MarkdownEditor, id: &str) {
    assert!(
        e.execute_action(&format!("vibe.markdown.editor/{id}")),
        "{id}"
    );
}
fn key(e: &mut MarkdownEditor, k: KeyCode, m: KeyModifiers) {
    e.handle_key(KeyEvent::new(k, m));
}
#[test]
fn clear_word_selection_and_url_history() {
    let mut e = editor("**Привет** `a` ~~b~~ ||c|| __d__ *e*");
    e.cursor_col = 4;
    action(&mut e, "clear.formatting");
    assert!(e.value().starts_with("Привет `"));
    e.undo();
    key(&mut e, KeyCode::Char('a'), KeyModifiers::CONTROL);
    action(&mut e, "clear.formatting");
    assert_eq!(e.value(), "Привет a b c d e");
    action(&mut e, "select.all");
    e.handle_paste("https://example.com");
    assert_eq!(e.value(), "[Привет a b c d e](https://example.com)");
    e.undo();
    assert_eq!(e.value(), "https://example.com");
    e.undo();
    assert_eq!(e.value(), "Привет a b c d e");
}
#[test]
fn indent_task_and_quote() {
    let mut e = editor("hello");
    assert!(!e.can_indent());
    assert!(!e.execute_action("indent"));
    assert!(!e.execute_action("outdent"));
    action(&mut e, "list.bullet");
    assert_eq!(e.value(), "- hello");
    action(&mut e, "list.task");
    key(&mut e, KeyCode::Char('x'), KeyModifiers::ALT);
    assert_eq!(e.value(), "- [x] hello");
    for s in ["> hello", "- [x] hello"] {
        let mut e = editor(s);
        assert!(e.can_indent());
        key(&mut e, KeyCode::Tab, KeyModifiers::NONE);
        assert_eq!(e.value(), format!("  {s}"));
        key(&mut e, KeyCode::BackTab, KeyModifiers::SHIFT);
        assert_eq!(e.value(), s);
    }
}
#[test]
fn numbered_lists_and_ruler() {
    let mut e = editor("a\nb\nc");
    action(&mut e, "select.all");
    action(&mut e, "list.numbered");
    assert_eq!(e.value(), "1. a\n2. b\n3. c");
    e.set_cursor_line(2);
    assert!(e.apply_ruler_list_indent(2));
    assert_eq!(e.value(), "1. a\n  2. b\n2. c");
    action(&mut e, "outdent");
    assert_eq!(e.value(), "1. a\n2. b\n3. c");
    for (before, after) in [
        ("1. a\n2. b\n3. c", "1. a\n2. \n3. b\n4. c"),
        ("1. a\n1. b\n1. c", "1. a\n1. \n1. b\n1. c"),
        ("9. a\n10. b", "9. a\n10. \n11. b"),
    ] {
        let mut e = editor(before);
        e.cursor_col = 4;
        e.newline();
        assert_eq!(e.value(), after);
        e.undo();
        assert_eq!(e.value(), before);
    }
}
#[test]
fn headings_and_insertions() {
    let mut e = editor("hello");
    for c in ['4', '5', '6'] {
        key(&mut e, KeyCode::Char(c), KeyModifiers::ALT);
        assert_eq!(
            e.value(),
            format!("{} hello", "#".repeat(c.to_digit(10).unwrap() as usize))
        );
    }
    action(&mut e, "style.normal");
    assert_eq!(e.value(), "hello");
    for (id, text) in [
        ("insert.html.comment", "<!--  -->"),
        ("insert.linebreak", "\\\n"),
        ("insert.hr", "---"),
        ("insert.codeblock", "```\n\n```"),
        ("insert.symbol", "—"),
    ] {
        let mut e = editor("");
        action(&mut e, id);
        assert_eq!(e.value(), text);
        if id == "insert.html.comment" {
            e.insert("x");
            assert_eq!(e.value(), "<!-- x -->");
        }
    }
    let mut e = editor("");
    action(&mut e, "insert.date");
    assert!(chrono::NaiveDate::parse_from_str(&e.value(), "%Y-%m-%d").is_ok());
    assert!(e.insert_symbol("№"));
}
#[test]
fn tables() {
    let mut e = editor("|a|bc|\n|---|---|\n|длинно|e|");
    assert_eq!(e.active_context_kind(), Some(ContextTabKind::Table));
    assert_eq!(
        e.page_contribution()
            .context_tab(Default::default())
            .unwrap()
            .1
            .groups[0]
            .commands
            .len(),
        11
    );
    action(&mut e, "table.format");
    let formatted = e.value();
    assert!(
        formatted
            .lines()
            .all(|l| l.chars().count() == formatted.lines().next().unwrap().chars().count())
    );
    for (id, marker) in [("left", ":---"), ("center", ":---:"), ("right", "---:")] {
        action(&mut e, &format!("table.align.{id}"));
        assert!(e.line_text(1).contains(marker));
    }
    for id in ["table.row.above", "table.row.below"] {
        action(&mut e, id);
        assert_eq!(e.line_count(), 4);
        action(&mut e, "table.delete.row");
        assert_eq!(e.line_count(), 3);
        assert!(e.line_text(0).contains("bc"));
    }
    for id in ["table.col.left", "table.col.right"] {
        action(&mut e, id);
        assert_eq!(e.line_text(0).matches('|').count(), 4);
        action(&mut e, "table.delete.col");
        assert_eq!(e.line_text(0).matches('|').count(), 3);
    }
    assert!(e.apply_ruler_table_col_width(0, 20));
    assert_eq!(e.line_text(0).find("| ").unwrap(), 0);
    assert!(e.line_text(0).contains(&" ".repeat(18)));
    action(&mut e, "table.delete");
    assert_eq!(e.value(), "");
    action(&mut e, "insert.table");
    assert_eq!(e.line_count(), 3);
    assert_eq!(e.active_context_kind(), Some(ContextTabKind::Table));
}
#[test]
fn fenced_code_and_links() {
    let mut e = editor("```js\n[a](b)\nmore\n```");
    e.set_cursor_line(2);
    assert_eq!(e.active_context_kind(), Some(ContextTabKind::CodeBlock));
    action(&mut e, "codeblock.language");
    assert_eq!(
        e.take_markdown_request(),
        Some(MarkdownRequest::Language("js".into()))
    );
    assert!(e.set_codeblock_language("rust"));
    assert_eq!(e.line_text(0), "```rust");
    action(&mut e, "codeblock.copy");
    assert_eq!(e.clipboard, "[a](b)\nmore");
    action(&mut e, "codeblock.unwrap");
    assert_eq!(e.value(), e.clipboard);
    assert_eq!(e.active_context_kind(), Some(ContextTabKind::Link));
    action(&mut e, "link.edit");
    assert!(matches!(
        e.take_markdown_request(),
        Some(MarkdownRequest::EditLink(..))
    ));
    assert!(e.edit_link("Я", "path(x)"));
    action(&mut e, "link.open");
    assert_eq!(
        e.take_markdown_request(),
        Some(MarkdownRequest::Open("path(x)".into()))
    );
    action(&mut e, "link.remove");
    assert_eq!(e.value(), "Я\nmore");
}
#[test]
fn subtree_moves_and_levels() {
    let text = "# A\n## child\n```\n# hidden\n```\n# B\n1. a\n4. b\n";
    let mut e = editor(text);
    let nodes = e.page_contribution().outline();
    assert_eq!(nodes.len(), 2);
    assert_eq!(nodes[0].lines, 0..5);
    assert_eq!(nodes[0].children[0].label, "child");
    assert_eq!(nodes[1].lines, 5..9);
    e.set_cursor_line(6);
    assert_eq!(e.current_heading_index(), Some((3, 3)));
    e.cursor_col = 2;
    let mods = KeyModifiers::ALT | KeyModifiers::SHIFT;
    key(&mut e, KeyCode::Up, mods);
    assert_eq!(
        e.value(),
        "# B\n1. a\n2. b\n# A\n## child\n```\n# hidden\n```\n"
    );
    assert_eq!((e.cursor_row, e.cursor_col), (0, 2));
    e.undo();
    assert_eq!(e.value(), text);
    e.set_cursor_line(1);
    action(&mut e, "section.move.down");
    assert_eq!(e.cursor_row, 3);
    key(&mut e, KeyCode::Right, mods);
    assert!(e.value().contains("## A\n### child"));
    key(&mut e, KeyCode::Left, mods);
    assert!(e.value().contains("# A\n## child"));
    let mut e = editor("# A\n###### B");
    action(&mut e, "section.demote");
    assert_eq!(e.value(), "## A\n###### B");
    e.undo();
    action(&mut e, "section.promote");
    assert_eq!(e.value(), "# A\n##### B");
}
#[test]
fn ruler_markers() {
    let mut e = editor("  - hello\n|a|b|\n|---|---|\n\nmanual wrap\nsecond line\n# title");
    let marks = e.page_contribution().ruler_markers(Default::default());
    use RulerMarkerKind::*;
    assert_eq!(
        marks.iter().map(|m| (m.kind, m.column)).collect::<Vec<_>>(),
        vec![(ListBullet, 2), (ListText, 4), (ManualWrap, 11)]
    );
    e.set_cursor_line(2);
    let marks = e.page_contribution().ruler_markers(Default::default());
    assert_eq!(marks.iter().filter(|m| m.kind == TableColumn).count(), 3);
}
#[test]
fn mouse_words_paragraph_checkbox() {
    let now = Instant::now();
    let event = MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: 4,
        row: 1,
        modifiers: KeyModifiers::NONE,
    };
    for word in ["Привет_2", "hello"] {
        let text = format!("a {word}\nnext\n\nend");
        let mut e = editor(&text);
        e.mouse_cells.push((Rect::new(4, 1, 1, 1), 0, 3));
        e.handle_mouse_at(event, now);
        assert!(e.mouse_scrolled);
        e.handle_mouse_at(event, now + Duration::from_millis(100));
        assert_eq!(e.doc.rope().slice(e.edit_range()), word);
        e.handle_mouse_at(event, now + Duration::from_millis(200));
        assert_eq!(
            e.doc.rope().slice(e.edit_range()),
            text.split_once("\n\n").unwrap().0
        );
    }
    let mut e = editor("- [ ] task");
    e.mouse_cells.push((Rect::new(4, 1, 1, 1), 0, 0));
    e.handle_mouse_at(event, now);
    assert_eq!(e.value(), "- [x] task");
}
#[test]
fn reflow_preserves_breaks() {
    let mut e = editor("one\ntwo three  \nfour\\\nfive\n\nnext");
    e.column_width = 8;
    action(&mut e, "paragraph.reflow");
    assert_eq!(e.value(), "one two\nthree  \nfour\\\nfive\n\nnext");
}

#[test]
fn list_selection_ending_at_next_line_start() {
    let mut e = editor("one\ntwo\n");
    action(&mut e, "select.all");
    action(&mut e, "list.numbered");
    assert_eq!(e.value(), "1. one\n2. two\n");
}
