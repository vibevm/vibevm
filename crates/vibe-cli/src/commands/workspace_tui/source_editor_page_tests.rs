#![deny(unsafe_code)]
//! The source editor on the shared page chrome: a code sheet on the canvas,
//! the gutter in place of the left air, the scroll band, two-state soft
//! wrap with horizontal scrolling, and special characters.
use super::SourceEditor;
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        settings::{page_prefs::PagePrefs, ui_prefs::EditorPrefs},
        theme::{PaletteName, Theme, Tier},
        ui::editor::WrapMode,
    },
};
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyEvent, KeyModifiers as M};

fn prefs() -> EditorPrefs {
    EditorPrefs {
        minimap_visible: false,
        ..EditorPrefs::default()
    }
}

fn editor(text: &str) -> SourceEditor {
    let mut ed = SourceEditor::from_text(text, "demo.rs", UiLang::En, prefs(), false);
    ed.set_page(&PagePrefs::default(), None, None);
    ed
}

fn render(ed: &mut SourceEditor, w: u16, h: u16, tier: Tier) -> (Buffer, Theme) {
    let theme = Theme::new(PaletteName::MisanthropicDark, tier);
    let area = Rect::new(0, 0, w, h);
    let mut buf = Buffer::empty(area);
    ed.render(area, &mut buf, &theme);
    (buf, theme)
}

fn row(buf: &Buffer, y: u16) -> String {
    (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect()
}

fn find(buf: &Buffer, needle: &str) -> Option<(u16, u16)> {
    (0..buf.area.height).find_map(|y| {
        let r = row(buf, y);
        r.find(needle).map(|i| (r[..i].chars().count() as u16, y))
    })
}

fn key(ed: &mut SourceEditor, code: K, m: M) {
    let _ = ed.handle_key(KeyEvent::new(code, m));
}

const CODE: &str = "fn main() {\n    let x = 1;\n}\n";

#[test]
fn ribbon_actions_share_keyboard_effects_and_restore_gutter() {
    use super::{SourceEditorOutcome::*, SourceOverlay};
    let mut ed = editor(CODE);
    let (before, theme) = render(&mut ed, 120, 36, Tier::T3);
    assert!(ed.execute_action("vibe.editor/toggle.line.numbers"));
    let (hidden, _) = render(&mut ed, 120, 36, Tier::T3);
    assert_eq!(ed.widget.gutter_width(&theme), 0);
    let (x, y) = find(&hidden, "fn main").unwrap();
    assert_eq!(x, ed.last_body_rect.x);
    assert!(!row(&hidden, y).contains('1'));
    assert_eq!(hidden[(x - 1, y)].bg, theme.page().bg.unwrap());
    assert!(ed.execute_action("toggle.line.numbers"));
    let (restored, _) = render(&mut ed, 120, 36, Tier::T3);
    assert_eq!(row(&before, y), row(&restored, y));
    let marks = ed.widget.page().special;
    assert!(ed.execute_action("vibe.editor.shell/toggle.marks"));
    assert_ne!(marks, ed.widget.page().special);
    assert!(ed.execute_action("vibe.editor/toggle.marks"));
    assert_eq!(marks, ed.widget.page().special);
    assert!(!ed.execute_action("vibe.editor.shell/delete.line"));
    assert!(ed.execute_action("vibe.editor/duplicate.line"));
    assert!(ed.is_dirty());
    assert!(ed.execute_action("vibe.editor/undo"));
    assert!(ed.execute_action("vibe.editor/select.all"));
    assert_eq!(ed.widget.selected_raw_text(), CODE);
    assert!(ed.execute_action("vibe.editor/syntax.language"));
    assert!(matches!(
        ed.overlay,
        Some(SourceOverlay::LanguagePicker { .. })
    ));
    key(&mut ed, K::Esc, M::NONE);
    for (name, expected) in [
        ("back", NavigateBack),
        ("forward", NavigateForward),
        ("last.edit.location", NavigateLastEdit),
    ] {
        assert!(ed.execute_action(&format!("vibe.editor/{name}")));
        assert_eq!(ed.take_navigation_request(), Some(expected));
        assert_eq!(ed.take_navigation_request(), None);
    }
}

#[test]
fn code_sheet_lies_on_canvas_with_gutter_in_place_of_left_air() {
    // (width, canvas per side): text keeps 100 columns, then shrinks to 60,
    // then the canvas goes.
    for (w, h, canvas) in [(120, 36, 6), (80, 24, 1), (64, 24, 0)] {
        for tier in [Tier::T3, Tier::T2, Tier::T1, Tier::T0] {
            let mut ed = editor(CODE);
            let (buf, theme) = render(&mut ed, w, h, tier);
            for y in 0..h {
                assert!(!row(&buf, y).contains(['╔', '║', '┌', '│', '╭']), "{w}x{h}");
            }
            // Title row 0, air on row 1, first line on row 2.
            let (x, y) = find(&buf, "fn main").unwrap();
            assert_eq!(y, 2, "{w}x{h} {tier:?}: air above the first line");
            let gutter = 5;
            assert_eq!(x, canvas + gutter, "{w}x{h} {tier:?}: gutter replaces air");
            assert_eq!(buf[(canvas + 3, 2)].symbol(), "1");
            assert_eq!(ed.last_body_rect.bottom(), h - 3);
            if tier == Tier::T1 || tier == Tier::T0 {
                for y in 1..h - 2 {
                    for col in 0..w {
                        assert_eq!(buf[(col, y)].bg, ratatui_core::style::Color::Reset);
                    }
                }
            }
            if tier == Tier::T1 {
                continue;
            }
            if tier == Tier::T0 {
                for y in 0..h {
                    assert!(row(&buf, y).is_ascii(), "{}", row(&buf, y));
                }
                continue;
            }
            if canvas > 0 {
                assert_eq!(buf[(0, 3)].bg, theme.canvas().bg.unwrap());
                assert_eq!(buf[(w - 1, 3)].bg, theme.canvas().bg.unwrap());
            }
            assert_eq!(buf[(canvas, 1)].bg, theme.page().bg.unwrap(), "air is page");
            assert_eq!(buf[(x, 3)].bg, theme.page().bg.unwrap());
        }
    }
}

#[test]
fn embedded_source_editors_keep_their_full_width_look() {
    let mut ed = SourceEditor::from_text(CODE, "demo.rs", UiLang::En, prefs(), false);
    let (buf, _) = render(&mut ed, 80, 24, Tier::T3);
    assert_eq!(find(&buf, "fn main").map(|p| p.1), Some(1), "no air");
    key(&mut ed, K::Char('z'), M::ALT);
    key(&mut ed, K::Char('z'), M::ALT);
    assert_eq!(
        ed.widget().wrap_mode(),
        WrapMode::Char,
        "legacy three-state cycle"
    );
}

#[test]
fn soft_wrap_toggles_and_unwrapped_lines_scroll_horizontally() {
    let long = format!("let s = \"{}\"; // end\n", "word ".repeat(40));
    for (tier, more, less) in [(Tier::T3, "›", "‹"), (Tier::T0, ">", "<")] {
        let mut ed = editor(&long);
        assert_eq!(
            ed.widget().wrap_mode(),
            WrapMode::Word,
            "soft wrap on by default"
        );
        let (buf, _) = render(&mut ed, 80, 24, tier);
        assert!(find(&buf, "// end").is_some(), "wrapped");
        key(&mut ed, K::Char('z'), M::ALT);
        assert_eq!(ed.widget().wrap_mode(), WrapMode::None);
        let (buf, _) = render(&mut ed, 80, 24, tier);
        assert!(find(&buf, "// end").is_none());
        // Text 6..76, right air 76..78, canvas 78..80: the arrow sits in the air.
        assert_eq!(buf[(76, 2)].symbol(), more, "{}", row(&buf, 2));
        key(&mut ed, K::End, M::NONE);
        let (buf, _) = render(&mut ed, 80, 24, tier);
        assert!(find(&buf, "// end").is_some(), "the view follows the caret");
        assert!(ed.widget().scroll_left() > 0);
        assert_eq!(buf[(5, 2)].symbol(), less, "{}", row(&buf, 2));
        key(&mut ed, K::Char('z'), M::ALT);
        assert_eq!(ed.widget().wrap_mode(), WrapMode::Word, "two-state toggle");
    }
}

#[test]
fn special_characters_toggle_with_ascii_at_t0() {
    let text = "fn a() {\n\tlet b = 1;  \n}\n";
    for (tier, dot, tab, end) in [(Tier::T3, "·", "→", "↵"), (Tier::T0, " ", " ", "$")] {
        let mut ed = editor(text);
        let (buf, _) = render(&mut ed, 80, 24, tier);
        assert!(find(&buf, "fn a").is_some());
        key(&mut ed, K::Char('8'), M::ALT);
        let (buf, _) = render(&mut ed, 80, 24, tier);
        assert!(
            find(&buf, &format!("fn{dot}a(){dot}{{{end}")).is_some(),
            "{}",
            row(&buf, 2)
        );
        assert!(
            row(&buf, 3).contains(&format!("{tab}   let{dot}b")),
            "{}",
            row(&buf, 3)
        );
        assert_eq!(
            ed.document().rope().to_string(),
            text,
            "marks never enter the text"
        );
        key(&mut ed, K::Char('8'), M::ALT);
        let (buf, _) = render(&mut ed, 80, 24, tier);
        assert!(find(&buf, "fn a() {").is_some());
    }
}

#[test]
fn scroll_band_keeps_three_rows_and_pages_overlap_by_two() {
    let text: String = (0..200).map(|i| format!("line {i}\n")).collect();
    let mut ed = editor(&text);
    let _ = render(&mut ed, 80, 24, Tier::T3);
    // Body rows: 24 - title - air - status - key bar = 20.
    for _ in 0..15 {
        key(&mut ed, K::Down, M::NONE);
    }
    let (buf, _) = render(&mut ed, 80, 24, Tier::T3);
    assert!(
        find(&buf, "line 0 ").is_some(),
        "inside the band nothing scrolls"
    );
    key(&mut ed, K::Down, M::NONE);
    let (buf, _) = render(&mut ed, 80, 24, Tier::T3);
    assert!(find(&buf, "line 0 ").is_none());
    let (_, caret) = find(&buf, "line 16 ").unwrap();
    assert_eq!(caret, 2 + 19 - 1 - 3, "three rows stay below the caret");
    let before = ed.position().line;
    key(&mut ed, K::PageDown, M::NONE);
    assert_eq!(
        ed.position().line,
        before + 17,
        "a page keeps two rows of overlap"
    );
}

#[test]
fn bidi_and_trailing_space_are_visible_even_when_marks_off() {
    use ratatui_core::style::Modifier;
    for tier in [Tier::T3, Tier::T2, Tier::T1, Tier::T0] {
        let mut ed = editor("код\u{202e}a\x01  ");
        let (buf, t) = render(&mut ed, 80, 24, tier);
        let (x, y) = find(&buf, "код").unwrap();
        let bidi = &buf[(x + 3, y)];
        let trailing = &buf[(x + 7, y)];
        assert!(row(&buf, y).contains("a^A"));
        if tier == Tier::T0 {
            assert_eq!(bidi.symbol(), "!");
            assert_eq!(trailing.symbol(), "_");
            for dx in [3, 5, 6, 7, 8] {
                assert!(buf[(x + dx, y)].modifier.contains(Modifier::REVERSED));
            }
        } else {
            assert_eq!(bidi.symbol(), "⇄");
            assert_eq!(Some(bidi.fg), t.bidi_warning_style().fg);
            assert_eq!(Some(trailing.fg), t.trailing_space_style().fg);
        }
    }
}
#[test]
fn minimap_sits_on_canvas_including_overview_at_narrow_widths() {
    let mut ed = editor(&CODE.repeat(100));
    ed.minimap_visible = true;
    ed.minimap_style = super::MinimapStyle::Braille;
    for w in [120, 80, 64] {
        let (buf, t) = render(&mut ed, w, 36, Tier::T3);
        let r = ed.last_minimap_rect;
        assert_eq!(r.width > 1, w == 120);
        assert!(r.width > 0);
        if r.width > 1 {
            assert_eq!(Some(buf[(r.x - 1, r.y)].bg), t.page().bg);
        } else {
            assert_eq!(r.right(), w);
        }
        for y in 1..34 {
            for x in r.x..r.right() {
                assert_eq!(Some(buf[(x, y)].bg), t.canvas().bg);
                assert_ne!(buf[(x, y)].symbol(), "│");
            }
        }
    }
}

#[test]
fn rust_zen_120x36_pads_inside_sheet_and_hides_trailing_warnings() {
    let mut ed = editor("//! Rust  ");
    ed.zen = true;
    ed.widget.set_chrome(false, false, false);
    for (width, pad) in [(120, 4), (68, 2), (64, 2)] {
        let (buf, t) = render(&mut ed, width, 36, Tier::T3);
        let (x, y) = find(&buf, "//! Rust").unwrap();
        let edge = (0..=x)
            .find(|col| Some(buf[(*col, y)].bg) == t.page().bg)
            .unwrap();
        assert_eq!(x - edge, pad, "width {width}");
        assert_eq!(y, 1);
        assert_eq!(Some(buf[(x, 0)].bg), t.page().bg);
        assert_ne!(Some(buf[(x + 8, y)].fg), t.trailing_space_style().fg);
    }
}
#[test]
fn document_overrides_survive_reload_and_settings_refresh() {
    use crate::commands::tree::tui::{
        settings::page_prefs::SpecialChars, ui::editor_chrome::doc_store::DocStore,
    };
    use crate::commands::workspace_tui::tui_store::TuiStoreLayout;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("demo.rs");
    let layout = TuiStoreLayout::from_settings_dir(dir.path());
    let mut ed = editor(CODE);
    let prefs = PagePrefs::default();
    ed.set_page_in(&prefs, &path, &layout);
    assert!(!ed.set_code_width(82));
    key(&mut ed, K::F(5), M::SHIFT);
    key(&mut ed, K::F(8), M::SHIFT);
    let mut reopened = editor(CODE);
    reopened.set_page(&prefs, Some(&path), Some(&DocStore::load(&layout)));
    reopened.update_page_prefs(&prefs);
    assert_eq!(reopened.widget().wrap_mode(), WrapMode::None);
    assert_eq!(reopened.widget().page().special, SpecialChars::All);
}

#[test]
fn source_editor_thin_scrollbar_at_window_edge() {
    use crate::commands::tree::tui::settings::page_prefs::AmbiguousWidth;
    for (tier, wide, glyph) in [
        (Tier::T3, false, "┃"),
        (Tier::T0, false, "#"),
        (Tier::T3, true, "|"),
    ] {
        let mut ed = editor(&CODE.repeat(100));
        ed.minimap_visible = true;
        let mut p = ed.widget.page().prefs;
        if wide {
            p.shell.ambiguous_width = AmbiguousWidth::Wide;
            ed.update_page_prefs(&p);
        }
        let (buf, _) = render(&mut ed, 80, 24, tier);
        let slot = ed.last_minimap_rect;
        assert_eq!(slot.x, 79);
        assert_eq!(buf[(79, slot.y)].symbol(), glyph);
        assert!(buf.content.iter().all(|c| c.symbol() != "█"));
    }
}
