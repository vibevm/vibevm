use super::super::*;
use crate::commands::tree::tui::theme::{PaletteName, SyntaxTheme, SyntaxToken, Theme, Tier};
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::time::{Duration, Instant};

fn editor(text: &str) -> MarkdownEditor {
    MarkdownEditor::new(text, "Doc.md", UiLang::En)
}

fn wait_fences(ed: &mut MarkdownEditor) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while ed.has_pending_syntax() {
        assert!(
            Instant::now() < deadline,
            "markdown fence syntax worker timed out"
        );
        ed.poll_syntax();
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn find_fg(buf: &Buffer, area: Rect, word: &str) -> Option<ratatui_core::style::Color> {
    for y in area.y..area.bottom() {
        let row: String = (area.x..area.right())
            .map(|x| buf[(x, y)].symbol())
            .collect();
        if let Some(byte) = row.find(word) {
            let col = row[..byte].chars().count() as u16;
            return Some(buf[(area.x + col, y)].fg);
        }
    }
    None
}

#[test]
fn markdown_fences_highlight_rust_in_live_source_split_and_reading_while_host_stays_ui_themed() {
    let md = concat!(
        "# Heading\n",
        "\n",
        "```rust\n",
        "pub fn demo() -> &'static str { \"hello\" }\n",
        "```\n",
        "\n",
        "```unknownlang\n",
        "pub fn plain_code() {}\n",
        "```\n",
    );
    let mut ed = editor(md);
    wait_fences(&mut ed);
    assert!(
        ed.fence_parse_count() > 0,
        "closed rust fence must be parsed"
    );

    let theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let kw_fg = theme.syntax_style(SyntaxToken::Keyword).fg.unwrap();
    let str_fg = theme.syntax_style(SyntaxToken::String).fg.unwrap();
    let code_fg = theme.code().fg.unwrap();

    let area = Rect::new(0, 0, 120, 24);
    // Live mode
    let mut live_buf = Buffer::empty(area);
    ed.render(area, &mut live_buf, &theme);
    assert_eq!(
        find_fg(&live_buf, area, "pub"),
        Some(kw_fg),
        "Live rust fence keyword"
    );
    assert_eq!(
        find_fg(&live_buf, area, "\"hello\""),
        Some(str_fg),
        "Live rust fence string"
    );
    assert_eq!(
        find_fg(&live_buf, area, "plain_code"),
        Some(code_fg),
        "unknown fence stays plain code"
    );

    // Source mode (Ctrl+E once from Live)
    ed.handle_key(KeyEvent::new(KeyCode::Char('e'), KeyModifiers::CONTROL));
    assert_eq!(ed.mode(), PreviewMode::Source);
    let mut src_buf = Buffer::empty(area);
    ed.render(area, &mut src_buf, &theme);
    assert_eq!(
        find_fg(&src_buf, area, "pub"),
        Some(kw_fg),
        "Source rust fence keyword"
    );

    // Reading mode (Ctrl+E again)
    ed.handle_key(KeyEvent::new(KeyCode::Char('e'), KeyModifiers::CONTROL));
    assert_eq!(ed.preview_mode(), PreviewMode::Reading);
    let mut read_buf = Buffer::empty(area);
    ed.render(area, &mut read_buf, &theme);
    assert_eq!(
        find_fg(&read_buf, area, "pub"),
        Some(kw_fg),
        "Reading rust fence keyword"
    );

    // Split mode (F4)
    ed.handle_key(KeyEvent::new(KeyCode::F(4), KeyModifiers::NONE));
    assert_eq!(ed.mode(), PreviewMode::Split);
    let mut split_buf = Buffer::empty(area);
    ed.render(area, &mut split_buf, &theme);
    let left = Rect::new(0, 0, area.width / 2, area.height);
    let right = Rect::new(area.width / 2, 0, area.width - area.width / 2, area.height);
    assert_eq!(
        find_fg(&split_buf, left, "pub"),
        Some(kw_fg),
        "Split left rust keyword"
    );
    assert_eq!(
        find_fg(&split_buf, right, "pub"),
        Some(kw_fg),
        "Split right rust keyword"
    );

    // Theme switch must recolor with zero reparses.
    let parses_before = ed.fence_parse_count();
    let super_theme = Theme::new_with_syntax(
        PaletteName::MisanthropicDark,
        SyntaxTheme::SuperVibrant,
        Tier::T3,
    );
    let mut super_buf = Buffer::empty(area);
    ed.render(area, &mut super_buf, &super_theme);
    assert_eq!(
        ed.fence_parse_count(),
        parses_before,
        "theme switch must not reparse fences"
    );
    assert_eq!(
        find_fg(&super_buf, area, "pub"),
        super_theme.syntax_style(SyntaxToken::Keyword).fg,
        "theme switch must immediately recolor fence tokens"
    );
}

#[test]
fn markdown_fence_info_edit_invalidates_and_reparses_isolated_body() {
    let md = "```rust\nfunction run() { const x = \"ok\"; }\n```\n";
    let mut ed = editor(md);
    wait_fences(&mut ed);
    let parses_before = ed.fence_parse_count();

    // Edit opener info from `rust` to `js` (same fence marker state, info-only edit).
    ed.handle_key(KeyEvent::new(KeyCode::End, KeyModifiers::NONE));
    for _ in 0..4 {
        ed.handle_key(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
    }
    for c in "js".chars() {
        ed.handle_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
    }
    wait_fences(&mut ed);
    assert!(
        ed.fence_parse_count() > parses_before,
        "changing fence info rust->js must invalidate and reparse"
    );
    let theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let area = Rect::new(0, 0, 80, 12);
    let mut buf = Buffer::empty(area);
    ed.render(area, &mut buf, &theme);
    assert_eq!(
        find_fg(&buf, area, "function"),
        theme.syntax_style(SyntaxToken::Keyword).fg,
        "`function` must highlight as JS keyword after info-only edit rust->js"
    );
}
