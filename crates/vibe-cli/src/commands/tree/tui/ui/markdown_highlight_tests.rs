#![deny(unsafe_code)]
use super::*;

fn text(line: &Line<'_>) -> String {
    line.spans
        .iter()
        .map(|span| span.content.as_ref())
        .collect()
}

fn rendered(input: &str, width: u16) -> Vec<String> {
    render_markdown(input, width, &Theme::default())
        .iter()
        .map(text)
        .collect()
}

#[test]
fn source_is_lossless_for_markdown_unicode_and_incomplete_syntax() {
    let theme = Theme::default();
    let cases = [
        "",
        "# Заголовок",
        "###",
        "  ## Heading",
        "> Цитата",
        ">",
        "- пункт **жирный**",
        "12. ordered *italic*",
        "* bullet",
        "+ item",
        "[ссылка](https://example.test/a_(b))",
        "`код` и **bold** и *italic*",
        "**unfinished",
        "[unfinished](url",
        "\\*literal\\*",
        "  ```rust",
        "~~~",
        "    # not a heading",
        "e\u{301} 中文 👩‍💻",
        "\ttext\r",
    ];
    for input in cases {
        assert_eq!(text(&highlight_source(input, false, &theme)), input);
        assert_eq!(text(&highlight_source(input, true, &theme)), input);
    }
}

#[test]
fn preview_strips_markers_and_preserves_meaning() {
    assert_eq!(
        rendered("# Заголовок\n- **важно** и *курсив*\n> `код`", 60),
        ["Заголовок", "• важно и курсив", "▎ код"]
    );
    assert_eq!(rendered("12. item\n+ other", 40), ["12. item", "• other"]);
    assert_eq!(rendered("\\*literal\\*", 40), ["*literal*"]);
}

#[test]
fn inline_styles_and_link_destination_are_visible() {
    let theme = Theme::default();
    let rows = render_markdown(
        "**bold** *italic* `code` [site](https://x.test)",
        80,
        &theme,
    );
    let row = &rows[0];
    assert_eq!(text(row), "bold italic code site (https://x.test)");
    assert!(
        row.spans
            .iter()
            .any(|span| span.content == "bold" && span.style.add_modifier.contains(Modifier::BOLD))
    );
    assert!(
        row.spans
            .iter()
            .any(|span| span.content == "italic"
                && span.style.add_modifier.contains(Modifier::ITALIC))
    );
    assert!(
        row.spans
            .iter()
            .any(|span| span.content == "code" && span.style == theme.code())
    );
    assert!(row.spans.iter().any(
        |span| span.content == "site" && span.style.add_modifier.contains(Modifier::UNDERLINED)
    ));
}

#[test]
fn inline_code_is_literal_and_balanced_links_work() {
    assert_eq!(rendered("`**raw** [x](y)`", 60), ["**raw** [x](y)"]);
    assert_eq!(rendered("[x](a(b)c)", 60), ["x (a(b)c)"]);
    assert_eq!(rendered("``a ` b``", 60), ["a ` b"]);
    assert_eq!(rendered("**unfinished", 60), ["**unfinished"]);
}

#[test]
fn fences_use_matching_marker_and_minimum_length() {
    let rows = rendered("````rust\n# raw **text**\n```\n~~~\n````\n# title", 22);
    assert_eq!(rows[0], "┌────────────────────┐");
    assert_eq!(rows[1], "│ # raw **text**     │");
    assert!(rows.iter().any(|line| line.contains("```")));
    assert!(rows.iter().any(|line| line.contains("~~~")));
    assert_eq!(rows.last().map(String::as_str), Some("title"));
    assert_eq!(rendered("~~~\nx\n~~~", 5), ["┌───┐", "│ x │", "└───┘"]);
}

#[test]
fn unclosed_fences_close_visually_and_empty_documents_are_stable() {
    assert_eq!(rendered("```\na", 5), ["┌───┐", "│ a │", "└───┘"]);
    assert_eq!(rendered("", 10), [""]);
    assert_eq!(rendered("a\n", 10), ["a", ""]);
    assert!(rendered("a", 0).is_empty());
}

#[test]
fn wrapping_respects_cells_styles_and_word_boundaries() {
    assert_eq!(rendered("one two three", 8), ["one two ", "three"]);
    assert_eq!(rendered("абвгдеж", 3), ["абв", "где", "ж"]);
    assert_eq!(rendered("中文中文", 4), ["中文", "中文"]);
    assert_eq!(rendered("e\u{301}e\u{301}", 1), ["e\u{301}", "e\u{301}"]);
    let theme = Theme::default();
    let rows = render_markdown("**abcdefgh**", 3, &theme);
    assert_eq!(
        rows.iter().map(text).collect::<Vec<_>>(),
        ["abc", "def", "gh"]
    );
    assert!(
        rows.iter()
            .flat_map(|row| &row.spans)
            .all(|span| span.style.add_modifier.contains(Modifier::BOLD))
    );
}

#[test]
fn every_viewport_width_is_safe_for_wide_text_and_code_boxes() {
    let theme = Theme::default();
    let input = "# 中文 👩‍💻\n> quote **bold**\n- list\n```\n中文 and a long line\n```";
    for width in 0..30 {
        let rows = render_markdown(input, width, &theme);
        assert!(
            rows.iter().all(|row| row.width() <= usize::from(width)),
            "width={width}"
        );
    }
}

#[test]
fn headings_and_source_fences_use_semantic_styles() {
    let theme = Theme::default();
    let heading = render_markdown("# Title", 40, &theme);
    assert_eq!(
        heading[0].spans[0].style,
        super::super::system::style::SystemStyle(&theme).heading()
    );
    let fence = highlight_source("```rust", false, &theme);
    assert_eq!(fence.spans[0].style, theme.code());
    let fenced = highlight_source("**not bold**", true, &theme);
    assert_eq!(fenced.spans[0].style, theme.code());
}
