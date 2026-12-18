use crate::commands::tree::tui::{
    theme::{PaletteName, Role, SyntaxToken, Theme, Tier},
    ui::editor::syntax::{LanguageRegistry, SyntaxSession},
    ui::editor::{OpenClass, TextDocument},
};
use crate::commands::workspace_tui::{EditorPrefs, UiLang, source_editor::SourceEditor};
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyEvent, KeyModifiers as M};
use std::time::{Duration, Instant};

fn wait_source(ed: &mut SourceEditor) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while ed.has_pending_syntax() {
        assert!(Instant::now() < deadline, "syntax worker timed out");
        ed.poll_syntax();
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn wait_session(session: &mut SyntaxSession) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while session.has_pending() {
        assert!(Instant::now() < deadline, "syntax session timed out");
        session.poll_replies();
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn caret_stays_accent_on_keyword_and_comment() {
    let src = "pub fn demo() -> bool {\n    // comment line\n    true\n}\n";
    let mut ed = SourceEditor::from_text(src, "demo.rs", UiLang::En, EditorPrefs::default(), false);
    let theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let area = Rect::new(0, 0, 120, 20);
    let mut buf = Buffer::empty(area);
    ed.render(area, &mut buf, &theme);
    wait_source(&mut ed);
    ed.render(area, &mut buf, &theme);

    let accent = theme.color(Role::Accent);
    let base = theme.color(Role::Base);
    let mut found = false;
    for y in ed.last_body_rect.y..ed.last_body_rect.bottom() {
        for x in ed.last_body_rect.x..ed.last_minimap_rect.x {
            let cell = &buf[(x, y)];
            if cell.symbol() == "p" && cell.bg == accent && cell.fg == base {
                found = true;
            }
        }
    }
    assert!(
        found,
        "caret on `pub` keyword must use UI Accent bg and Base fg, not syntax token color"
    );
}

#[test]
fn search_highlights_visible_matches_with_stronger_active_over_syntax() {
    let src = "fn alpha() {\n    let shell = \"shell\";\n    let next = shell;\n}\n";
    let mut ed = SourceEditor::from_text(src, "find.rs", UiLang::En, EditorPrefs::default(), false);
    let theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let area = Rect::new(0, 0, 120, 20);
    let mut buf = Buffer::empty(area);
    ed.render(area, &mut buf, &theme);
    wait_source(&mut ed);

    ed.handle_key(KeyEvent::new(K::Char('f'), M::CONTROL));
    for c in "shell".chars() {
        ed.handle_key(KeyEvent::new(K::Char(c), M::NONE));
    }
    ed.render(area, &mut buf, &theme);

    let mut active_cells = 0usize;
    let mut secondary_cells = 0usize;
    let surface0 = theme.color(Role::Surface0);
    let surface1 = theme.color(Role::Surface1);
    let accent = theme.color(Role::Accent);
    for y in ed.last_body_rect.y..ed.last_body_rect.bottom() {
        for x in ed.last_body_rect.x..ed.last_minimap_rect.x {
            let cell = &buf[(x, y)];
            if cell.bg == accent {
                active_cells += 1;
            } else if cell.bg != surface0
                && cell.bg != surface1
                && cell.bg != ratatui_core::style::Color::Reset
            {
                secondary_cells += 1;
            }
        }
    }
    assert!(
        active_cells >= 5,
        "active match `shell` (5 chars) must be strongly highlighted; got {active_cells}"
    );
    assert!(
        secondary_cells >= 10,
        "other visible `shell` matches (2 x 5 chars) must be highlighted; got {secondary_cells}"
    );
}

#[test]
fn rust_and_go_query_refinements_cover_types_operators_and_brackets() {
    let rust = "fn f(k: KeyCode) -> Option<u8> {\n    let a = Some(KeyCode::Char('x'));\n    let b = Ok(KeyCode::F(9));\n    if a == b && true || false { match k { _ => () } }\n}\n";
    let doc = TextDocument::from_str(rust, Some("check.rs".into()));
    let mut s = SyntaxSession::new(LanguageRegistry::builtin_core());
    s.attach(&doc, OpenClass::Full, rust.len(), 0..10);
    wait_session(&mut s);

    // Line 1: `    let a = Some(KeyCode::Char('x'));`
    assert_eq!(
        s.token_at(1, 10),
        Some(SyntaxToken::Operator),
        "`=` must be Operator"
    );
    assert_eq!(
        s.token_at(1, 12),
        Some(SyntaxToken::Type),
        "`Some` call must be Type"
    );
    assert_eq!(
        s.token_at(1, 26),
        Some(SyntaxToken::Type),
        "`KeyCode::Char` must be Type"
    );
    // Line 2: `    let b = Ok(KeyCode::F(9));`
    assert_eq!(
        s.token_at(2, 12),
        Some(SyntaxToken::Type),
        "`Ok` call must be Type"
    );
    assert_eq!(
        s.token_at(2, 24),
        Some(SyntaxToken::Type),
        "`KeyCode::F` must be Type, not Constant"
    );
    // Line 3: `    if a == b && true || false { match k { _ => () } }`
    assert_eq!(
        s.token_at(3, 9),
        Some(SyntaxToken::Operator),
        "`==` must be Operator"
    );
    assert_eq!(
        s.token_at(3, 14),
        Some(SyntaxToken::Operator),
        "`&&` must be Operator"
    );
    assert_eq!(
        s.token_at(3, 22),
        Some(SyntaxToken::Operator),
        "`||` must be Operator"
    );
    assert_eq!(
        s.token_at(3, 45),
        Some(SyntaxToken::Operator),
        "`=>` must be Operator"
    );

    let go = "package p\nfunc f(a []int) { _ = a[0] }\n";
    let gdoc = TextDocument::from_str(go, Some("check.go".into()));
    let mut gs = SyntaxSession::new(LanguageRegistry::builtin_core());
    gs.attach(&gdoc, OpenClass::Full, go.len(), 0..5);
    wait_session(&mut gs);
    // Line 1: `func f(a []int) { _ = a[0] }`
    assert_eq!(
        gs.token_at(1, 6),
        Some(SyntaxToken::Punctuation),
        "Go `(` must be Punctuation"
    );
    assert_eq!(
        gs.token_at(1, 9),
        Some(SyntaxToken::Punctuation),
        "Go `[` must be Punctuation"
    );
    assert_eq!(
        gs.token_at(1, 16),
        Some(SyntaxToken::Punctuation),
        "Go `{{` must be Punctuation"
    );
}

#[test]
fn minimap_uses_per_segment_colors_beyond_viewport_and_refreshes_on_block_comment_cascade() {
    let mut lines = String::from("/\n");
    for i in 0..400 {
        lines.push_str(&format!(
            "pub fn item_{i}(x: usize) -> &'static str {{ \"hello_{i}\" }}\n"
        ));
    }
    let mut ed = SourceEditor::from_text(
        &lines,
        "map.rs",
        UiLang::En,
        EditorPrefs {
            minimap_visible: true,
            ..Default::default()
        },
        false,
    );
    let theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let area = Rect::new(0, 0, 120, 36);
    let mut buf = Buffer::empty(area);
    ed.render(area, &mut buf, &theme);
    wait_source(&mut ed);
    ed.render(area, &mut buf, &theme);

    let map = ed.last_minimap_rect;
    assert!(map.width >= 6);
    // Beyond viewport (bottom half of minimap): horizontal cells on a single row must not all be identical.
    let mut distinct_horizontal = std::collections::HashSet::new();
    for y in (map.y + map.height / 2)..map.bottom() {
        for x in map.x..map.right() {
            if buf[(x, y)].symbol() != " " {
                distinct_horizontal.insert(buf[(x, y)].fg);
            }
        }
    }
    assert!(
        distinct_horizontal.len() >= 3,
        "minimap outside viewport must reflect per-segment tokens (>=3 distinct colors), got {}",
        distinct_horizontal.len()
    );

    // Open a block comment `/*` on line 0 and confirm bottom half of minimap turns Comment color.
    ed.handle_key(KeyEvent::new(K::End, M::NONE));
    ed.handle_key(KeyEvent::new(K::Char('*'), M::NONE));
    wait_source(&mut ed);
    ed.render(area, &mut buf, &theme);
    let comment_fg = theme.syntax_style(SyntaxToken::Comment).fg.unwrap();
    let mut comment_cells = 0usize;
    let mut non_blank = 0usize;
    for y in (map.y + map.height / 2)..map.bottom() {
        for x in map.x..map.right() {
            if buf[(x, y)].symbol() != " " {
                non_blank += 1;
                if buf[(x, y)].fg == comment_fg {
                    comment_cells += 1;
                }
            }
        }
    }
    assert!(
        non_blank > 0 && comment_cells * 10 >= non_blank * 8,
        "block-comment cascade must refresh minimap samples: {comment_cells}/{non_blank} comment cells"
    );
}
