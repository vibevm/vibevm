#![deny(unsafe_code)]
use super::{Screen, UiLang, WorkspaceApp, help_modal::Help, shell, source_editor::SourceEditor};
use crate::commands::tree::tui::settings::ui_prefs::EditorPrefs;
use crate::commands::tree::tui::{
    theme::{PaletteName, Role, Theme, Tier},
    ui::{
        editor::{SearchBarView, render_search_bar},
        hit_map::HitMap,
    },
};
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{Event, KeyCode as K, KeyEvent, KeyModifiers as M};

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
fn shell_modal_scrims_top_header_and_keeps_bottom_hint_bright() {
    let tmp = tempfile::tempdir().unwrap();
    let area = Rect::new(0, 0, 120, 36);
    let t3 = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let accent = t3.color(Role::Accent);

    for screen in [Screen::Log, Screen::Commit] {
        let mut app = WorkspaceApp::new(screen, None, tmp.path().to_owned(), None, true);
        app.lang = UiLang::En;
        app.theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);

        let mut base = Buffer::empty(area);
        shell::draw(area, &mut base, &mut app);
        let header_has_accent = (0..2)
            .flat_map(|y| (0..area.width).map(move |x| (x, y)))
            .any(|(x, y)| base[(x, y)].bg == accent);
        assert!(
            header_has_accent,
            "baseline {screen:?} header must paint active tab with Accent"
        );

        let f2 = Event::Key(KeyEvent::new(K::F(2), M::NONE));
        let _ = shell::handle(&f2, &mut app).unwrap();
        let mut with_modal = Buffer::empty(area);
        shell::draw(area, &mut with_modal, &mut app);

        let header_still_bright = (0..2)
            .flat_map(|y| (0..area.width).map(move |x| (x, y)))
            .any(|(x, y)| with_modal[(x, y)].bg == accent);
        assert!(
            !header_still_bright,
            "{screen:?} modal must scrim top header rows 0..2"
        );
        let bottom = buf_rows(&with_modal, area).pop().unwrap();
        assert!(
            bottom.contains("Esc") || bottom.contains("Enter"),
            "{screen:?} bottom modal hint bar must remain visible, got: {bottom}"
        );
    }
}

#[test]
fn history_danger_inserts_blank_rows_between_blocks_at_120x36_and_collapses_at_80x24() {
    let t3 = Theme::new(PaletteName::MisanthropicDark, Tier::T3);

    let wide = Rect::new(0, 0, 120, 36);
    let mut wide_buf = Buffer::empty(wide);
    super::log::draw_sample_history_danger(wide, &mut wide_buf, &t3, UiLang::En);
    let rows = buf_rows(&wide_buf, wide);
    let top = rows
        .iter()
        .position(|r| r.contains("⚠ Reset branch"))
        .unwrap();
    let bot = rows
        .iter()
        .rposition(|r| r.contains("╰") && r.contains("╯"))
        .unwrap();
    let inside: Vec<&str> = rows[top + 1..bot]
        .iter()
        .map(|r| {
            let trimmed = r.trim();
            trimmed
                .strip_prefix('│')
                .and_then(|s| s.strip_suffix('│'))
                .unwrap_or(trimmed)
                .trim()
        })
        .collect();
    let first_non_empty = inside.iter().position(|s| !s.is_empty()).unwrap();
    let last_non_empty = inside.iter().rposition(|s| !s.is_empty()).unwrap();
    let internal_blanks = inside[first_non_empty..=last_non_empty]
        .iter()
        .filter(|s| s.is_empty())
        .count();
    assert!(
        internal_blanks >= 3,
        "expected blank separator lines between HistoryDanger blocks at 120x36, got {internal_blanks}:\n{}",
        inside.join("\n")
    );

    // At tight height (80x14), blank separator lines collapse before buttons disappear.
    let tight = Rect::new(0, 0, 80, 14);
    let mut tight_buf = Buffer::empty(tight);
    super::log::draw_sample_history_danger(tight, &mut tight_buf, &t3, UiLang::En);
    let tight_text = buf_rows(&tight_buf, tight).join("\n");
    assert!(
        tight_text.contains("[ Cancel ]"),
        "tight HistoryDanger must collapse block gaps first so buttons remain visible:\n{tight_text}"
    );
}

#[test]
fn help_modal_covers_unified_editor_keys_and_has_no_unnumbered_screen_dump() {
    let t3 = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let area = Rect::new(0, 0, 120, 36);
    let help = Help {
        open: true,
        ..Help::default()
    };

    let mut buf_en = Buffer::empty(area);
    let mut hits = HitMap::default();
    help.draw(area, &mut buf_en, &t3, UiLang::En, Screen::Files, &mut hits);
    let en = buf_rows(&buf_en, area).join("\n");
    assert!(!en.contains("Editor: F2"));
    for needle in ["Previous file", "Up/k", "Swap panes", "Ctrl+U"] {
        assert!(en.contains(needle), "Help (EN) missing {needle:?}:\n{en}");
    }
    let box_lines: Vec<String> = buf_rows(&buf_en, area)
        .into_iter()
        .map(|r| {
            r.trim()
                .trim_start_matches('│')
                .trim_end_matches('│')
                .trim()
                .to_owned()
        })
        .collect();
    assert!(
        !box_lines.iter().any(|l| l == "Bookmarks" || l == "Files"),
        "Help must not dump bare unnumbered screen names:\n{en}"
    );

    let mut buf_ru = Buffer::empty(area);
    let mut hits_ru = HitMap::default();
    help.draw(
        area,
        &mut buf_ru,
        &t3,
        UiLang::Ru,
        Screen::Files,
        &mut hits_ru,
    );
    let ru = buf_rows(&buf_ru, area).join("\n");
    assert!(!ru.contains("Редактор: F2"));
    for needle in [
        "Предыдущий файл",
        "Up/k",
        "Поменять панели местами",
        "Ctrl+U",
    ] {
        assert!(ru.contains(needle), "Help (RU) missing {needle:?}:\n{ru}");
    }
}

#[test]
fn source_search_jumps_incrementally_restores_on_esc_and_shows_dash_when_unselected() {
    let area = Rect::new(0, 0, 80, 1);
    let t3 = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let t0 = Theme::new(PaletteName::MisanthropicDark, Tier::T0);

    let mut bar3 = Buffer::empty(area);
    render_search_bar(
        area,
        &mut bar3,
        &t3,
        UiLang::En,
        SearchBarView {
            query: "shell",
            replace: None,
            focus_replace: false,
            current: None,
            total: 7,
        },
    );
    assert!(buf_rows(&bar3, area)[0].contains("[–/7]"));

    let mut bar0 = Buffer::empty(area);
    render_search_bar(
        area,
        &mut bar0,
        &t0,
        UiLang::En,
        SearchBarView {
            query: "shell",
            replace: None,
            focus_replace: false,
            current: None,
            total: 7,
        },
    );
    assert!(buf_rows(&bar0, area)[0].contains("[-/7]"));

    let mut ed = SourceEditor::from_text(
        "alpha 1\nbeta 2\nalpha 3\n",
        "sample.rs",
        UiLang::En,
        EditorPrefs::default(),
        false,
    );
    // Start on line 1 ("beta 2").
    ed.handle_key(KeyEvent::new(K::Down, M::NONE));
    assert_eq!(ed.position().line, 1);

    // Ctrl+F + type "alpha" (NO Enter) jumps incrementally to nearest match on line 2!
    ed.handle_key(KeyEvent::new(K::Char('f'), M::CONTROL));
    for ch in "alpha".chars() {
        ed.handle_key(KeyEvent::new(K::Char(ch), M::NONE));
    }
    assert_eq!(
        ed.position().line,
        2,
        "typing query must incrementally jump to nearest match"
    );
    let full = Rect::new(0, 0, 100, 16);
    let mut ed_buf = Buffer::empty(full);
    ed.render(full, &mut ed_buf, &t3);
    assert!(buf_rows(&ed_buf, full)[13].contains("[2/2]"));

    // Esc cancels search and restores original position (line 1).
    ed.handle_key(KeyEvent::new(K::Esc, M::NONE));
    assert_eq!(
        ed.position().line,
        1,
        "Esc must restore cursor to pre-search position"
    );
}
