#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::{
    theme::{PaletteName, Theme, Tier},
    ui::editor::EditorPosition,
};
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyEvent, KeyModifiers as M};

fn key(code: K, modifiers: M) -> KeyEvent {
    KeyEvent::new(code, modifiers)
}

fn buf_rows(buf: &Buffer, area: Rect) -> Vec<String> {
    (0..area.height)
        .map(|y| {
            (0..area.width)
                .map(|x| buf[(x, y)].symbol())
                .collect::<String>()
        })
        .collect()
}

#[test]
fn formatting_applies_to_active_selection_for_inline_and_link() {
    let mut ed = MarkdownEditor::new("hello world again", "doc.md", UiLang::En);
    // Select "hello world" (11 chars from col 0).
    for _ in 0..11 {
        assert_eq!(ed.handle_key(key(K::Right, M::SHIFT)), EditorOutcome::Keep);
    }
    assert_eq!(
        ed.handle_key(key(K::Char('b'), M::CONTROL)),
        EditorOutcome::Keep
    );
    assert_eq!(ed.value(), "**hello world** again");

    let mut link_ed = MarkdownEditor::new("click here now", "doc.md", UiLang::En);
    for _ in 0..10 {
        assert_eq!(
            link_ed.handle_key(key(K::Right, M::SHIFT)),
            EditorOutcome::Keep
        );
    }
    assert_eq!(
        link_ed.handle_key(key(K::Char('k'), M::CONTROL)),
        EditorOutcome::Keep
    );
    assert_eq!(link_ed.value(), "[click here](https://) now");
}

#[test]
fn search_allows_save_close_blocks_replace_in_reading_and_stays_above_status() {
    let mut ed = MarkdownEditor::new("alpha beta alpha", "doc.md", UiLang::En);
    // Open Replace (Ctrl+R), type query "alpha", Tab, replacement "BETA".
    assert_eq!(
        ed.handle_key(key(K::Char('r'), M::CONTROL)),
        EditorOutcome::Keep
    );
    for ch in "alpha".chars() {
        ed.handle_key(key(K::Char(ch), M::NONE));
    }
    ed.handle_key(key(K::Tab, M::NONE));
    for ch in "BETA".chars() {
        ed.handle_key(key(K::Char(ch), M::NONE));
    }

    // D#7: F2 / Ctrl+S / F10 must work while search bar is open.
    assert!(matches!(
        ed.handle_key(key(K::F(2), M::NONE)),
        EditorOutcome::Accept(_)
    ));
    assert!(matches!(
        ed.handle_key(key(K::Char('s'), M::CONTROL)),
        EditorOutcome::Accept(_)
    ));
    assert_eq!(ed.handle_key(key(K::F(10), M::NONE)), EditorOutcome::Cancel);

    // C2: Search bar renders ABOVE status bar and does NOT hide KeyBar.
    ed.width_mode = EditorWidthMode::FitToScreen;
    let area = Rect::new(0, 0, 100, 16);
    let mut buf = Buffer::empty(area);
    let t3 = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    ed.render(area, &mut buf, &t3);
    let rows = buf_rows(&buf, area);
    let search_row = rows
        .iter()
        .position(|r| r.contains("Find:") && r.contains("[1/2]"))
        .expect("expected shared search bar with [1/2]");
    assert!(
        rows[15].contains("F2: Save") && rows[15].contains("Esc: Close"),
        "expected KeyBar on bottom row 15, got: {}",
        rows[15]
    );
    assert_eq!(
        search_row, 13,
        "search bar must sit two rows above KeyBar (directly above status bar)"
    );
    assert!(
        !rows[search_row].contains("> Find:"),
        "T3 search bar must not show '>' focus marker"
    );

    // D#21: Ordinary Reading transition (F3 -> Source -> F3 -> Reading) clears replace;
    // locked Reading mode also blocks replace even if replace bar was opened earlier.
    ed.handle_key(key(K::Esc, M::NONE));
    ed.handle_key(key(K::Char('r'), M::CONTROL));
    ed.handle_key(key(K::Esc, M::NONE));
    ed.handle_key(key(K::F(3), M::NONE)); // Source
    ed.handle_key(key(K::F(3), M::NONE)); // Reading
    assert_eq!(ed.mode(), PreviewMode::Reading);
    ed.handle_key(key(K::Char('r'), M::CONTROL));
    ed.handle_key(key(K::Char('a'), M::ALT));
    ed.handle_key(key(K::Enter, M::NONE));
    assert_eq!(ed.value(), "alpha beta alpha");
    ed.handle_key(key(K::F(3), M::NONE)); // Live
    ed.handle_key(key(K::Char('r'), M::CONTROL));
    ed.set_reading_locked(true);
    ed.handle_key(key(K::Char('a'), M::ALT));
    ed.handle_key(key(K::Enter, M::NONE));
    assert_eq!(
        ed.value(),
        "alpha beta alpha",
        "Reading mode must never execute replace even if replace bar was opened earlier"
    );
}

#[test]
fn alt_navigation_works_in_all_modes_and_records_goto_and_search_checkpoints() {
    let mut ed = MarkdownEditor::new("l1\nl2\nl3\nl4\nl5\nl6\nmatch here", "doc.md", UiLang::En);
    assert_eq!(
        ed.handle_key(key(K::Left, M::ALT)),
        EditorOutcome::NavigateBack
    );
    assert_eq!(
        ed.handle_key(key(K::Right, M::ALT)),
        EditorOutcome::NavigateForward
    );
    assert_eq!(
        ed.handle_key(key(K::Char('e'), M::ALT)),
        EditorOutcome::NavigateLastEdit
    );

    // Works in Reading mode too!
    ed.handle_key(key(K::F(3), M::NONE)); // Source
    ed.handle_key(key(K::F(3), M::NONE)); // Reading
    assert_eq!(ed.mode(), PreviewMode::Reading);
    assert_eq!(
        ed.handle_key(key(K::Left, M::ALT)),
        EditorOutcome::NavigateBack
    );
    assert_eq!(
        ed.handle_key(key(K::Right, M::ALT)),
        EditorOutcome::NavigateForward
    );
    assert_eq!(
        ed.handle_key(key(K::Char('e'), M::ALT)),
        EditorOutcome::NavigateLastEdit
    );
    ed.handle_key(key(K::F(3), M::NONE)); // Back to Live

    // Ctrl+G records pre-jump checkpoint and position/restore round-trip works.
    ed.handle_key(key(K::Char('g'), M::CONTROL));
    ed.handle_key(key(K::Char('5'), M::NONE));
    ed.handle_key(key(K::Enter, M::NONE));
    let cp = ed
        .take_nav_checkpoint()
        .expect("Ctrl+G must record a navigation checkpoint");
    assert_eq!(cp.line, 0);
    assert_eq!(ed.position().line, 4);

    // Search records ONE checkpoint for the search session, not per Enter.
    ed.handle_key(key(K::Char('f'), M::CONTROL));
    for ch in "match".chars() {
        ed.handle_key(key(K::Char(ch), M::NONE));
    }
    ed.handle_key(key(K::Enter, M::NONE));
    let search_cp = ed
        .take_nav_checkpoint()
        .expect("Find must record one checkpoint");
    assert_eq!(search_cp.line, 4);
    ed.handle_key(key(K::Enter, M::NONE));
    assert!(
        ed.take_nav_checkpoint().is_none(),
        "repeated Enter in same search must not push extra checkpoints"
    );

    // restore_position restores exact line & col.
    ed.restore_position(EditorPosition {
        line: 2,
        col: 1,
        scroll_top: 0,
        view_mode: 0,
    });
    assert_eq!(ed.position().line, 2);
    assert_eq!(ed.position().col, 1);
}

#[test]
fn f9_menu_is_localized_in_russian_and_exposes_nav_items() {
    let mut ed = MarkdownEditor::new("тест", "doc.md", UiLang::Ru);
    ed.handle_key(key(K::F(9), M::NONE));
    let area = Rect::new(0, 0, 100, 24);
    let mut buf = Buffer::empty(area);
    let t3 = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    ed.render(area, &mut buf, &t3);
    let all = buf_rows(&buf, area).join("\n");
    assert!(all.contains("Действия"), "{all}");
    assert!(all.contains("Сохранить"), "{all}");
    assert!(all.contains("Дублировать"), "{all}");
    assert!(all.contains("Назад") && all.contains("Alt+Left"), "{all}");
    assert!(all.contains("Alt+E"), "{all}");
}

#[test]
fn verbatim_mixed_eol_and_crlf_clone_preserved_through_markdown_editor() {
    let ed = MarkdownEditor::new("a\r\nb\nc", "mixed.md", UiLang::En);
    assert_eq!(ed.value(), "a\r\nb\nc");
    let cr = MarkdownEditor::new("a\rb", "cr.md", UiLang::En);
    assert_eq!(cr.value(), "a\rb");
    let crlf = MarkdownEditor::new("a\r\nb", "crlf.md", UiLang::En);
    assert_eq!(crlf.value(), "a\r\nb");
    assert_eq!(crlf.clone().value(), "a\r\nb");
}

#[test]
fn compact_footer_keeps_one_clickable_exit_in_every_mode() {
    for lang in [UiLang::En, UiLang::Ru] {
        for mode in [
            PreviewMode::Live,
            PreviewMode::Split,
            PreviewMode::Source,
            PreviewMode::Reading,
        ] {
            let mut ed = MarkdownEditor::new("text", "doc.md", lang);
            ed.mode = mode;
            let area = Rect::new(0, 0, 64, 24);
            let mut buf = Buffer::empty(area);
            ed.render(area, &mut buf, &Theme::default());
            let rows = buf_rows(&buf, area);
            let close = lang.tr("Close", "Закрыть");
            assert_eq!(rows.join(" ").matches(close).count(), 1);
            let bar = &rows[23];
            assert!(
                bar.contains(&format!("Esc: {close}")) || bar.contains(&format!("Esc[{close}]")),
                "{bar}"
            );
            let x = bar.split_once("Esc").unwrap().0.chars().count() as u16;
            assert!(
                ed.mouse_keys
                    .iter()
                    .any(|(rect, key)| rect.contains((x, 23).into()) && key.code == K::F(10))
            );
        }
    }
}
