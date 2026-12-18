use super::*;
use crate::commands::tree::tui::{
    theme::{PaletteName, SyntaxToken, Theme, Tier},
    ui::editor::{
        OpenClass, TextDocument,
        syntax::{LanguageRegistry, SyntaxSession},
    },
};
use std::time::{Duration, Instant};

#[test]
fn settings_rust_preview_matches_live_tree_sitter_parse_token_for_token() {
    let lines = preview_sample_lines();
    assert_eq!(lines.len(), 6, "preview sample must have exactly 6 lines");

    let mut source = String::new();
    for line in lines {
        for &(text, _) in *line {
            source.push_str(text);
        }
        source.push('\n');
    }

    let doc = TextDocument::from_str(&source, Some("preview.rs".into()));
    let mut session = SyntaxSession::new(LanguageRegistry::builtin_core());
    session.attach(&doc, OpenClass::Full, source.len(), 0..6);
    let deadline = Instant::now() + Duration::from_secs(10);
    while session.has_pending() {
        assert!(Instant::now() < deadline, "syntax session timed out");
        session.poll_replies();
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(session.parse_count() > 0);

    for (row, line) in lines.iter().enumerate() {
        let mut col = 0usize;
        for &(text, expected_tok) in *line {
            for ch in text.chars() {
                if !ch.is_whitespace() {
                    let actual = session.token_at(row, col);
                    assert_eq!(
                        expected_tok, actual,
                        "Settings preview token mismatch at row {row} col {col} ({ch:?} in {text:?}): preview={expected_tok:?}, tree-sitter={actual:?}"
                    );
                }
                col += 1;
            }
        }
    }

    // Explicitly verify #[derive(Debug)] decomposes just like the live Rust editor on line 1.
    assert_eq!(session.token_at(1, 0), Some(SyntaxToken::Attribute));
    assert_eq!(session.token_at(1, 1), Some(SyntaxToken::Punctuation));
    assert_eq!(session.token_at(1, 2), Some(SyntaxToken::Attribute));
    assert_eq!(session.token_at(1, 8), Some(SyntaxToken::Punctuation));
    assert_eq!(session.token_at(1, 9), Some(SyntaxToken::Type));
    assert_eq!(session.token_at(1, 14), Some(SyntaxToken::Punctuation));
    assert_eq!(session.token_at(1, 15), Some(SyntaxToken::Punctuation));

    // Render smoke check at T3.
    let theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let area = Rect::new(0, 0, 60, 7);
    let mut buf = Buffer::empty(area);
    let mut hits = HitMap::default();
    Page::Syntax.render_pinned(area, &mut buf, &theme, UiLang::En, &mut hits);
    assert_eq!(buf[(1, 1)].symbol(), "[");
    assert_eq!(
        buf[(1, 1)].fg,
        theme.syntax_style(SyntaxToken::Punctuation).fg.unwrap()
    );
    assert_eq!(buf[(2, 1)].symbol(), "d");
    assert_eq!(
        buf[(2, 1)].fg,
        theme.syntax_style(SyntaxToken::Attribute).fg.unwrap()
    );
    assert_eq!(buf[(9, 1)].symbol(), "D");
    assert_eq!(
        buf[(9, 1)].fg,
        theme.syntax_style(SyntaxToken::Type).fg.unwrap()
    );
}
