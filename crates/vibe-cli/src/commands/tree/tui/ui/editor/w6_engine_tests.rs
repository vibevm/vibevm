use super::encoding::{decode_bytes, encode_text};
use super::*;
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::theme::{PaletteName, Role, Theme, Tier},
};
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyModifiers};
use std::path::PathBuf;

fn buf_text(buf: &Buffer, area: Rect) -> String {
    (0..area.height)
        .map(|y| {
            (0..area.width)
                .map(|x| buf[(x, y)].symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn lossless_mixed_eol_standalone_cr_unrepresentable_and_lossy_readonly() {
    let mixed = b"a\r\nb\nc\n";
    let (text, info, eol) = decode_bytes(mixed);
    assert_eq!(eol, Eol::Mixed);
    assert_eq!(eol.label(), "Mixed");
    assert!(!info.roundtrip_lossy);
    assert_eq!(encode_text(&text, info, eol).unwrap(), mixed);

    let standalone_cr = b"a\rb\n";
    let (cr_text, cr_info, cr_eol) = decode_bytes(standalone_cr);
    assert_eq!(cr_eol, Eol::Mixed);
    assert!(!cr_info.roundtrip_lossy);
    assert_eq!(
        encode_text(&cr_text, cr_info, cr_eol).unwrap(),
        standalone_cr
    );

    let cp1251 = EncodingInfo {
        encoding: encoding_rs::WINDOWS_1251,
        has_bom: false,
        roundtrip_lossy: false,
    };
    let err = encode_text("Привет\nмир→\n", cp1251, Eol::Lf).unwrap_err();
    assert_eq!(
        err,
        EncodeError::Unrepresentable {
            ch: '→',
            line: 2,
            encoding: "windows-1251",
        }
    );

    let lossy_raw = b"\xef\xbb\xbfhello\xffworld\n";
    let (_, lossy_info, _) = decode_bytes(lossy_raw);
    assert!(lossy_info.roundtrip_lossy);
    let doc = TextDocument::from_bytes(lossy_raw, None);
    assert!(doc.roundtrip_lossy());
    assert!(matches!(
        doc.to_bytes(),
        Err(EncodeError::LossyRoundtrip { .. })
    ));
    let mut widget = TextEditorWidget::new(doc);
    assert_eq!(
        widget.execute(EditorCommand::InsertChar('x')),
        EditorAction::None
    );
}

#[test]
fn cursor_line_highlight_t3_vs_t0_and_mouse_click_drag() {
    let mut widget = TextEditorWidget::from_str("first line\nsecond line\nthird line\n");
    widget.set_chrome(false, false, false);
    widget.set_surface_fill(true);
    widget.set_paint_caret(true);
    widget.set_highlight_cursor_line(true);

    let area = Rect::new(0, 0, 30, 5);
    let t3 = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let t0 = Theme::new(PaletteName::MisanthropicDark, Tier::T0);

    let mut buf3 = Buffer::empty(area);
    widget.draw(area, &t3, &mut buf3);
    assert_eq!(buf3[(25, 0)].bg, t3.color(Role::Surface1));
    assert_ne!(buf3[(25, 1)].bg, t3.color(Role::Surface1));

    let mut buf0 = Buffer::empty(area);
    widget.draw(area, &t0, &mut buf0);
    assert_ne!(buf0[(25, 0)].bg, t3.color(Role::Surface1));

    assert!(widget.click_at(area, 3, 1, false, &t3));
    assert_eq!(widget.position(0).line, 1);
    assert_eq!(widget.position(0).col, 3);

    assert!(widget.drag_to(area, 7, 1, &t3));
    let sel = widget.selections().primary();
    assert!(!sel.is_empty());
    let selected = widget
        .document()
        .rope()
        .slice(sel.start()..sel.end())
        .to_string();
    assert_eq!(selected, "ond ");
}

#[test]
fn edit_location_stack_and_alt_e_keymap() {
    let map = Keymap::default_editor();
    assert_eq!(
        map.resolve(KeyStroke {
            code: KeyCode::Char('e'),
            modifiers: KeyModifiers::ALT,
        }),
        Some(EditorCommand::LastEditLocation)
    );

    let mut edits = EditLocationStack::default();
    let a = PathBuf::from("a.rs");
    let b = PathBuf::from("b.rs");
    let loc = |p: &PathBuf, line, col| NavLocation {
        path: p.clone(),
        position: EditorPosition {
            line,
            col,
            scroll_top: 0,
            view_mode: 0,
        },
    };
    edits.record(loc(&a, 10, 2));
    edits.record(loc(&a, 10, 5));
    edits.record(loc(&a, 40, 1));
    edits.record(loc(&b, 3, 0));

    let first = edits.step_back(&loc(&b, 3, 0)).unwrap();
    assert_eq!(first.path, a);
    assert_eq!(first.position.line, 40);
    let second = edits.step_back(&first).unwrap();
    assert_eq!(second.path, a);
    assert_eq!(second.position.line, 10);
    assert_eq!(second.position.col, 5);
}

#[test]
fn shared_search_bar_count_no_match_and_t0_only_marker() {
    let area = Rect::new(0, 0, 80, 1);
    let t3 = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let t0 = Theme::new(PaletteName::MisanthropicDark, Tier::T0);

    let mut buf = Buffer::empty(area);
    render_search_bar(
        area,
        &mut buf,
        &t3,
        UiLang::En,
        SearchBarView {
            query: "foo",
            replace: None,
            focus_replace: false,
            current: Some(2),
            total: 5,
        },
    );
    let text = buf_text(&buf, area);
    assert!(text.contains("[2/5]"));
    assert!(!text.contains("> "));

    let mut empty_en = Buffer::empty(area);
    render_search_bar(
        area,
        &mut empty_en,
        &t3,
        UiLang::En,
        SearchBarView {
            query: "zzz",
            replace: None,
            focus_replace: false,
            current: None,
            total: 0,
        },
    );
    assert!(buf_text(&empty_en, area).contains("No matches"));

    let mut empty_ru = Buffer::empty(area);
    render_search_bar(
        area,
        &mut empty_ru,
        &t3,
        UiLang::Ru,
        SearchBarView {
            query: "zzz",
            replace: None,
            focus_replace: false,
            current: None,
            total: 0,
        },
    );
    assert!(buf_text(&empty_ru, area).contains("Нет совпадений"));

    let mut buf0 = Buffer::empty(area);
    render_search_bar(
        area,
        &mut buf0,
        &t0,
        UiLang::En,
        SearchBarView {
            query: "foo",
            replace: Some("bar"),
            focus_replace: false,
            current: Some(1),
            total: 1,
        },
    );
    assert!(buf_text(&buf0, area).contains("> "));
}
