#![deny(unsafe_code)]
use super::*;
use crate::commands::tg_i18n::UiLang;

fn text(projection: tokens::Projection) -> String {
    projection
        .spans
        .into_iter()
        .map(|span| span.content.into_owned())
        .collect()
}

fn screen(buf: &Buffer) -> String {
    (buf.area.y..buf.area.bottom())
        .map(|y| {
            (buf.area.x..buf.area.right())
                .map(|x| buf[(x, y)].symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn only_the_touched_token_expands_on_focused_line() {
    let theme = Theme::default();
    let source = "Привет **жирный** и [ссылка](https://example.com) `код`";
    let byte = source.find("жирный").unwrap();
    let expanded = text(tokens::project(source, Some(byte), false, &theme));
    assert!(expanded.contains("**жирный**"));
    assert!(expanded.contains("ссылка"));
    assert!(!expanded.contains("https://"));
    assert!(!expanded.contains('`'));
    let byte = source.find("https://").unwrap();
    let expanded = text(tokens::project(source, Some(byte), false, &theme));
    assert!(expanded.contains("[ссылка](https://example.com)"));
    assert!(!expanded.contains("**"));
}

#[test]
fn heading_prefix_and_inline_focus_are_independent() {
    let theme = Theme::default();
    let source = "# Заголовок **текст**";
    assert_eq!(
        text(tokens::project(source, None, false, &theme)),
        "Заголовок текст"
    );
    assert_eq!(
        text(tokens::project(source, Some(0), false, &theme)),
        "# Заголовок текст"
    );
    let inside = source.find("текст").unwrap();
    assert_eq!(
        text(tokens::project(source, Some(inside), false, &theme)),
        "Заголовок **текст**"
    );
}

#[test]
fn all_inline_styles_have_collapsed_and_expanded_forms() {
    let theme = Theme::default();
    for (source, rendered, modifier) in [
        ("**bold**", "bold", Modifier::BOLD),
        ("*italic*", "italic", Modifier::ITALIC),
        ("_italic_", "italic", Modifier::ITALIC),
        ("__underline__", "underline", Modifier::UNDERLINED),
        ("~~strike~~", "strike", Modifier::CROSSED_OUT),
    ] {
        let projection = tokens::project(source, None, false, &theme);
        assert!(
            projection
                .spans
                .iter()
                .any(|span| span.style.add_modifier.contains(modifier))
        );
        assert_eq!(text(projection), rendered);
        assert_eq!(
            text(tokens::project(source, Some(1), false, &theme)),
            source
        );
    }
    assert_eq!(
        text(tokens::project("||секрет||", None, false, &theme)),
        "▒▒▒▒▒▒"
    );
    assert_eq!(
        text(tokens::project("||секрет||", Some(3), false, &theme)),
        "||секрет||"
    );
    assert_eq!(text(tokens::project("`код`", None, false, &theme)), "код");
}

#[test]
fn source_is_lossless_and_character_map_counts_display_cells() {
    let theme = Theme::default();
    let source = "界я😀 **да** [нет](url)";
    assert_eq!(text(tokens::project(source, None, true, &theme)), source);
    let projection = tokens::project(source, None, false, &theme);
    assert_eq!(&projection.map[..5], &[0, 2, 3, 5, 6]);
    assert_eq!(projection.map.len(), source.chars().count() + 1);
    let end = projection.map[source.chars().count()];
    assert_eq!(end, Line::from(projection.spans).width());
}

#[test]
fn emoji_graphemes_map_to_the_same_visual_cell() {
    let theme = Theme::default();
    let source = "👩‍💻я";
    let projection = tokens::project(source, None, false, &theme);
    assert_eq!(&projection.map[..3], &[0, 0, 0]);
    assert_eq!(projection.map[3], 2);
    assert_eq!(projection.map[4], 3);
}

#[test]
fn prefix_tasks_quotes_rules_and_fences_are_recognized() {
    let theme = Theme::default();
    for (source, expected) in [
        ("- [x] да", "✓ да"),
        ("- [ ] нет", "☐ нет"),
        ("- пункт", "• пункт"),
        ("> цитата", "▎ цитата"),
        (">! скрыто", "▸▎ скрыто"),
        ("**> скрыто", "▸▎ скрыто"),
    ] {
        assert_eq!(text(tokens::project(source, None, false, &theme)), expected);
        assert_eq!(
            text(tokens::project(source, Some(0), false, &theme)),
            source
        );
    }
    assert!(blocks::is_rule("---"));
    assert!(!blocks::is_rule("- item"));
    assert_eq!(blocks::next_fence(None, "```rust"), Some(('`', 3)));
    assert_eq!(blocks::next_fence(Some(('`', 3)), "````"), None);
    assert_eq!(blocks::next_fence(Some(('`', 3)), "~~~"), Some(('`', 3)));
}

#[test]
fn wrapped_rows_and_cursor_scroll_use_visual_not_source_rows() {
    let theme = Theme::default();
    let mut editor = MarkdownEditor::new(format!("{}\nя😀", "word ".repeat(12)), "", UiLang::En);
    editor.mode = PreviewMode::Live;
    editor.cursor_row = 1;
    editor.cursor_col = 2;
    let area = Rect::new(0, 0, 10, 3);
    let mut buf = Buffer::empty(area);
    draw(&mut editor, area, &mut buf, &theme);
    assert!(editor.scroll_row > editor.cursor_row);
    assert!(screen(&buf).contains("я😀"));
    assert!(
        buf.content
            .iter()
            .any(|cell| cell.modifier.contains(Modifier::REVERSED))
    );
    editor.mode = PreviewMode::Reading;
    editor.preview_scroll = usize::MAX;
    draw(&mut editor, area, &mut buf, &theme);
    assert!(editor.preview_scroll < usize::MAX);
    assert!(screen(&buf).contains("я😀"));
}

#[test]
fn source_numbers_and_live_link_projection_render_headlessly() {
    let theme = Theme::default();
    let mut editor =
        MarkdownEditor::new("[Клик](https://example.com) **текст**\nend", "", UiLang::En);
    editor.mode = PreviewMode::Live;
    editor.cursor_row = 1;
    let area = Rect::new(0, 0, 60, 6);
    let mut buf = Buffer::empty(area);
    draw(&mut editor, area, &mut buf, &theme);
    assert!(screen(&buf).contains("Клик текст"));
    assert!(!screen(&buf).contains("https://"));
    editor.cursor_row = 0;
    editor.cursor_col = 2;
    draw(&mut editor, area, &mut buf, &theme);
    assert!(screen(&buf).contains("[Клик](https://example.com) текст"));
    editor.mode = PreviewMode::Source;
    draw(&mut editor, area, &mut buf, &theme);
    let rendered = screen(&buf);
    assert!(rendered.contains("[Клик](https://example.com) **текст**"));
    assert!(
        rendered
            .lines()
            .next()
            .unwrap()
            .trim_start()
            .starts_with('1')
    );
}

#[test]
fn narrow_areas_and_wide_cells_never_escape_the_buffer() {
    let theme = Theme::default();
    for width in 0..8 {
        let mut editor = MarkdownEditor::new("界😀\n```rs\n界😀\n```\n| a | б |", "", UiLang::En);
        for mode in [PreviewMode::Live, PreviewMode::Source, PreviewMode::Reading] {
            editor.mode = mode;
            let area = Rect::new(4, 3, width, 8);
            let mut buf = Buffer::empty(area);
            draw(&mut editor, area, &mut buf, &theme);
        }
    }
}
