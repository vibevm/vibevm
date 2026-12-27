#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::{
    settings::page_prefs::*,
    ui::editor_chrome::{ribbon::RibbonFocus, status_bar::StatusClickTarget},
};
use ratatui_crossterm::crossterm::event::{
    KeyEvent, KeyModifiers as M, MouseButton::Left, MouseEvent, MouseEventKind as Mouse,
};
#[test]
// effect-witness: SET-EDITOR-MINIMAP
// effect-witness: SET-EDITOR-WORD-WRAP
fn editor_host_minimap_and_wrap() {
    use crate::commands::tree::tui::{
        settings::{TreeSettings, ui_prefs::read_editor_prefs},
        ui::editor::WrapMode,
    };
    let (dir, mut app) = fixture(false);
    let path = dir.path().join("settings.toml");
    let store = TreeSettings::with_paths(path.clone(), dir.path().join("p"), dir.path().join("l"));
    for on in [true, false] {
        fs::write(
            &path,
            format!("agents.editor.minimap={on}\nagents.editor.word_wrap={on}"),
        )
        .unwrap();
        app.apply_editor_prefs(read_editor_prefs(&store.load()));
        let Source(editor) = &app.file_edit.as_ref().unwrap().editor else {
            panic!()
        };
        assert_eq!(editor.minimap_visible(), on);
        assert_eq!(editor.widget.wrap_mode() != WrapMode::None, on);
    }
}
fn fixture(md: bool) -> (tempfile::TempDir, WorkspaceApp) {
    document(md, "hello world")
}
fn document(md: bool, text: &str) -> (tempfile::TempDir, WorkspaceApp) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(if md { "guide.md" } else { "code.rs" });
    fs::write(&path, text).unwrap();
    let mut app = WorkspaceApp::new(Screen::Files, None, dir.path().into(), None, true);
    app.lang = UiLang::En;
    app.layout = Some(tui_store::TuiStoreLayout::from_settings_dir(
        dir.path().join("prefs"),
    ));
    app.editor_prefs.page = PagePrefs::default();
    assert!(app.install_editor(Origin::Files, path, None, md, false));
    (dir, app)
}
fn send(app: &mut WorkspaceApp, k: K, m: M) {
    let _ = shell::handle(&Event::Key(KeyEvent::new(k, m)), app).unwrap();
}
fn click(app: &mut WorkspaceApp, x: u16, y: u16, kind: Mouse) {
    let _ = shell::handle(
        &Event::Mouse(MouseEvent {
            kind,
            column: x,
            row: y,
            modifiers: M::NONE,
        }),
        app,
    )
    .unwrap();
}
fn draw(app: &mut WorkspaceApp, h: u16) -> Vec<String> {
    let area = Rect::new(0, 0, 144, h);
    let mut b = Buffer::empty(area);
    shell::draw(area, &mut b, app);
    (0..h)
        .map(|y| (0..area.width).map(|x| b[(x, y)].symbol()).collect())
        .collect()
}
fn chrome(app: &WorkspaceApp) -> &EditorShell {
    &app.file_edit.as_ref().unwrap().shell
}
#[test]
fn shared_sheet_presets_and_clickable_exit() {
    for md in [true, false] {
        let (_dir, mut app) = fixture(md);
        for mode in [
            AppearancePreset::Word,
            AppearancePreset::Minimum,
            AppearancePreset::Keyboard,
            AppearancePreset::Word,
        ] {
            let mut prefs = app.editor_prefs;
            let s = &mut prefs.page.shell;
            (s.ribbon, s.ruler, s.status_bar, s.keytips) = mode.apply_values();
            let s = *s;
            app.apply_editor_prefs(prefs);
            let rows = draw(&mut app, 36);
            assert_eq!(chrome(&app).prefs.shell, s);
            assert_eq!(rows[0].contains("File"), s.ribbon != RibbonMode::Hidden);
            assert_eq!(
                rows[34].contains("Line 1"),
                s.status_bar == StatusBarMode::Word
            );
            assert_eq!(rows[34].contains("Words: 2"), md, "{}", rows[34]);
            assert_eq!(rows[35].matches("Close").count(), 1);
            assert!(rows.iter().any(|r| r.contains("hello world")));
            assert!(!rows.join("").contains(['╔', '╗', '╚', '╝', '┌', '┐']));
            let (_, plan) = chrome(&app).body(Rect::new(0, 0, 144, 36), false, false);
            assert_eq!(plan.ruler, s.ruler);
            if s.ruler == RulerMode::Full {
                assert!(!chrome(&app).last_ruler_hits.is_empty());
            }
        }
        let rows = draw(&mut app, 24);
        assert!(rows[23].contains("Ribbon"));
        assert_eq!(
            chrome(&app)
                .body(Rect::new(0, 0, 144, 24), false, false)
                .1
                .ruler,
            RulerMode::Thin
        );
        let r = chrome(&app)
            .last_keybar_hits
            .iter()
            .find(|(_, n)| *n == 10)
            .unwrap()
            .0;
        click(&mut app, r.x, r.y, Mouse::Down(Left));
        assert!(!app.file_edit_open());
    }
}
#[test]
fn appearance_page_and_ribbon_escape_stack() {
    for md in [true, false] {
        let (_dir, mut app) = fixture(md);
        send(&mut app, K::Char('x'), M::NONE);
        for k in [
            K::F(9),
            K::Char(if md { 'h' } else { 'l' }),
            K::Char(if md { 'l' } else { 'w' }),
        ] {
            send(&mut app, k, M::NONE)
        }
        assert!(matches!(
            chrome(&app).ribbon.focus,
            RibbonFocus::StyleGallery { .. } | RibbonFocus::Dropdown { .. }
        ));
        for _ in 0..4 {
            send(&mut app, K::Esc, M::NONE)
        }
        assert!(app.file_edit.as_ref().unwrap().prompt.is_none());
        assert!(!chrome(&app).ribbon.focused());
        for k in [K::F(9), K::Char('f'), K::Char('a')] {
            send(&mut app, k, M::NONE)
        }
        assert_eq!(app.active, Screen::Settings);
        assert_eq!(
            app.settings.as_ref().unwrap().open_page.as_deref(),
            Some("vibe.prefs.editor.appearance")
        );
        assert!(app.file_edit_is_dirty());
    }
}
#[test]
fn locked_controls_and_document_wrap_roundtrip() {
    for md in [true, false] {
        let (_dir, mut app) = fixture(md);
        if chrome(&app).prefs.size_lock {
            send(&mut app, K::Char('l'), M::CONTROL)
        }
        send(&mut app, K::Char('l'), M::CONTROL);
        assert!(app.editor_prefs.page.size_lock);
        let before = chrome(&app).spec;
        draw(&mut app, 36);
        let (x, y, _) = chrome(&app).last_ruler_hits[0];
        for (x, k) in [
            (x, Mouse::Down(Left)),
            (x + 2, Mouse::Drag(Left)),
            (x + 2, Mouse::Up(Left)),
        ] {
            click(&mut app, x, y, k)
        }
        let r = chrome(&app)
            .last_status_hits
            .hits
            .iter()
            .find(|(_, t)| *t == StatusClickTarget::WidthSlider)
            .unwrap()
            .0;
        click(&mut app, r.x, r.y, Mouse::Down(Left));
        send(&mut app, K::Char(']'), M::ALT);
        send(&mut app, K::Char('l'), M::ALT);
        send(&mut app, K::Char('m'), M::NONE);
        assert!(matches!(
            chrome(&app).ribbon.focus,
            RibbonFocus::TabBody { .. }
        ));
        send(&mut app, K::Esc, M::NONE);
        send(&mut app, K::Esc, M::NONE);
        assert!(chrome(&app).active_modal.is_none());
        assert_eq!(chrome(&app).spec, before);
        let wrap = chrome(&app).prefs.soft_wrap;
        send(&mut app, K::Char('z'), M::ALT);
        assert_ne!(chrome(&app).prefs.soft_wrap, wrap);
        let path = app.active_editor_path().unwrap();
        send(&mut app, K::F(10), M::NONE);
        assert!(!app.file_edit_open());
        assert!(app.install_editor(Origin::Files, path, None, md, false));
        assert!(chrome(&app).prefs.size_lock);
        assert_ne!(chrome(&app).prefs.soft_wrap, wrap);
        send(&mut app, K::Char('l'), M::CONTROL);
        send(&mut app, K::Char(']'), M::ALT);
        assert_eq!(chrome(&app).spec.text_width, before.text_width + 4);
    }
}

#[test]
fn size_lock_survives_l1_reload_and_fresh_session() {
    use crate::commands::{
        prefs::LayerPaths,
        tree::tui::settings::{TreeSettings, ui_prefs::read_editor_prefs},
    };
    let (dir, mut app) = fixture(true);
    let temp_paths = || LayerPaths {
        l1: dir.path().join("prefs/settings.toml"),
        l2: dir.path().join("project.toml"),
        l3: dir.path().join("local.toml"),
    };
    let paths = temp_paths();
    fs::create_dir_all(paths.l1.parent().unwrap()).unwrap();
    app.file_edit.as_mut().unwrap().test_paths = Some(temp_paths());
    assert!(chrome(&app).prefs.size_lock);
    send(&mut app, K::Char('l'), M::CONTROL);
    let table = fs::read_to_string(&paths.l1)
        .unwrap()
        .parse::<toml::Table>()
        .unwrap();
    assert_eq!(
        table["vibe"]["editor"]["page"]["size-lock"].as_bool(),
        Some(false)
    );
    drop(app);
    let prefs = read_editor_prefs(&TreeSettings::with_paths(paths.l1, paths.l2, paths.l3).load());
    assert!(!prefs.page.size_lock);
    let mut fresh = WorkspaceApp::new(Screen::Files, None, dir.path().into(), None, true);
    fresh.layout = Some(tui_store::TuiStoreLayout::from_settings_dir(
        dir.path().join("prefs"),
    ));
    fresh.editor_prefs = prefs;
    assert!(fresh.install_editor(
        Origin::Files,
        dir.path().join("guide.md"),
        None,
        true,
        false
    ));
    assert!(!chrome(&fresh).prefs.size_lock);
}

use crate::commands::tree::tui::{
    theme::{PaletteName, Tier},
    ui::PreviewMode,
};
#[test]
fn dirty_filename_moves_to_status_without_tabs() {
    for (tier, mark) in [(Tier::T3, "guide.md ●"), (Tier::T0, "guide.md *")] {
        let (_dir, mut app) = fixture(true);
        app.theme = Theme::new(PaletteName::MisanthropicDark, tier);
        send(&mut app, K::Char('x'), M::NONE);
        let rows = draw(&mut app, 36);
        assert!(rows[0].contains(mark), "{}", rows[0]);
        for h in [11, 36] {
            if h == 36 {
                let mut prefs = app.editor_prefs;
                prefs.page.shell.ribbon = RibbonMode::Hidden;
                app.apply_editor_prefs(prefs);
            }
            let rows = draw(&mut app, h);
            if tier == Tier::T0 {
                assert!(rows[usize::from(h) - 2].is_ascii());
            }
            assert!(
                rows[usize::from(h) - 2].trim_start().starts_with(mark),
                "{rows:?}"
            );
        }
    }
}
#[test]
fn live_table_reading_and_split_rulers() {
    let (_dir, mut app) = document(
        true,
        "# Test\n\n| x | abc |\n| --- | --- |\n| hello | b |\n",
    );
    app.lang = UiLang::Ru;
    app.theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let rows = draw(&mut app, 36);
    let edges = ['┌', '│', '├', '└'].map(|c| {
        rows[5..34]
            .iter()
            .find_map(|r| r.chars().position(|v| v == c))
    });
    assert!(
        edges[0].is_some() && edges.iter().all(|v| *v == edges[0]),
        "{rows:?}"
    );
    for mode in [PreviewMode::Reading, PreviewMode::Split] {
        let Markdown(e) = &mut app.file_edit.as_mut().unwrap().editor else {
            unreachable!()
        };
        e.set_mode(mode);
        let rows = draw(&mut app, 36);
        assert_eq!(
            rows[34].contains("только чтение"),
            mode == PreviewMode::Reading,
            "{}",
            rows[34]
        );
        assert_eq!(rows[4].matches('◆').count(), 1, "{}", rows[4]);
    }
}
#[test]
fn live_language_lock_and_stable_keytips() {
    for md in [true, false] {
        let (_dir, mut app) = fixture(md);
        app.lang = UiLang::Ru;
        app.theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
        let rows = draw(&mut app, 36);
        if !md {
            assert!(
                !rows[34].contains("Слов") && rows[34].contains("пробелы: 4"),
                "{}",
                rows[34]
            );
            assert!(rows.join("").contains("Rust ▾"), "{rows:?}");
        }
        let dividers = |rows: &[String]| {
            rows[1]
                .chars()
                .enumerate()
                .filter_map(|(i, c)| (c == '│').then_some(i))
                .collect::<Vec<_>>()
        };
        let before = dividers(&rows);
        send(&mut app, K::F(9), M::NONE);
        assert!(!before.is_empty(), "{}", rows[1]);
        assert_eq!(before, dividers(&draw(&mut app, 36)));
        send(&mut app, K::Char('l'), M::NONE);
        let rows = draw(&mut app, 36);
        assert!(
            rows[..4].join("").contains("◆ Замок") && rows[4].contains('◆'),
            "{rows:?}"
        );
    }
}

#[test]
fn shared_goto_and_search_steps() {
    for md in [true, false] {
        let (_dir, mut app) = document(md, "alpha\nbeta\nalpha\n");
        let rows = draw(&mut app, 36);
        assert!(rows[35].contains("Go to"));
        let (r, _) = *chrome(&app)
            .last_keybar_hits
            .iter()
            .find(|(_, n)| *n == 5)
            .unwrap();
        click(&mut app, r.x, r.y, Mouse::Down(Left));
        assert!(app.file_edit.as_ref().unwrap().editor.inner(), "click {md}");
        send(&mut app, K::Esc, M::NONE);
        send(&mut app, K::F(5), M::NONE);
        assert!(app.file_edit.as_ref().unwrap().editor.inner(), "F5 {md}");
        send(&mut app, K::Esc, M::NONE);
        send(&mut app, K::Char('f'), M::CONTROL);
        for c in "alpha".chars() {
            send(&mut app, K::Char(c), M::NONE);
        }
        let line = |a: &WorkspaceApp| a.file_edit.as_ref().unwrap().location().position.line;
        let start = line(&app);
        send(&mut app, K::PageDown, M::ALT);
        assert_ne!(start, line(&app), "next {md}");
        send(&mut app, K::PageUp, M::ALT);
        assert_eq!(start, line(&app), "previous {md}");
    }
}
#[test]
fn shared_outline_and_markup_steps() {
    let (_dir, mut app) = document(true, "---\n# ignored\n---\n# Alpha\nText\n## Beta\nMore\n");
    draw(&mut app, 36);
    for (code, line) in [(K::PageDown, 3), (K::PageDown, 5), (K::PageUp, 3)] {
        send(&mut app, code, M::ALT);
        assert_eq!(
            app.file_edit.as_ref().unwrap().location().position.line,
            line
        );
    }
    for (c, mode) in [('-', 2), ('=', 0), ('=', 1)] {
        send(&mut app, K::Char(c), M::ALT);
        assert_eq!(
            app.file_edit
                .as_ref()
                .unwrap()
                .location()
                .position
                .view_mode,
            mode
        );
    }
}

#[test]
fn source_node_navigation_wraps() {
    let (_dir, mut app) = document(false, "fn first() {}\n\npub fn next() {}\n");
    draw(&mut app, 36);
    for (code, line) in [(K::PageDown, 2), (K::PageDown, 0), (K::PageUp, 2)] {
        send(&mut app, code, M::ALT);
        assert_eq!(
            app.file_edit.as_ref().unwrap().location().position.line,
            line
        );
    }
}

#[test]
fn drag_reflows_before_release_and_escape_restores_the_sheet() {
    use crate::commands::tree::tui::ui::editor_chrome::ruler::Handle;
    for md in [true, false] {
        let (_dir, mut app) = document(md, &"testing ".repeat(18));
        let mut prefs = app.editor_prefs;
        prefs.page.size_lock = false;
        app.apply_editor_prefs(prefs);
        let before = draw(&mut app, 36);
        let edge = |app: &WorkspaceApp| {
            chrome(app)
                .last_ruler_hits
                .iter()
                .copied()
                .find(|h| h.2 == Handle::LeftEdge)
                .unwrap()
        };
        let (x, y, _) = edge(&app);
        click(&mut app, x, y, Mouse::Down(Left));
        click(&mut app, x + 6, y, Mouse::Drag(Left));
        let during = draw(&mut app, 36);
        assert!(
            during[34].contains("Ctrl: this side only · Esc: cancel"),
            "{}",
            during[34]
        );
        assert_ne!(&before[6..10], &during[6..10]);
        assert_eq!(edge(&app).0, x + 6);
        send(&mut app, K::Esc, M::NONE);
        let after = draw(&mut app, 36);
        assert_eq!(&before[6..10], &after[6..10]);
        assert_eq!(edge(&app).0, x);
    }
}

#[test]
fn clamped_ruler_and_fenced_code_follow_the_active_editor() {
    let (_dir, mut app) = document(true, "```rust\nfn main() {}\n```\n");
    app.lang = UiLang::Ru;
    app.theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let mut prefs = app.editor_prefs;
    prefs.column_width = 78;
    prefs.page.shell.ruler = RulerMode::Thin;
    app.apply_editor_prefs(prefs);
    let Markdown(e) = &mut app.file_edit.as_mut().unwrap().editor else {
        unreachable!()
    };
    e.set_cursor_line(2);
    draw(&mut app, 24);
    assert!(chrome(&app).ribbon.toggles.in_code_injection);
    send(&mut app, K::F(6), M::SHIFT);
    let area = Rect::new(0, 0, 80, 24);
    let mut buf = Buffer::empty(area);
    shell::draw(area, &mut buf, &mut app);
    let row: String = (0..80).map(|x| buf[(x, 22)].symbol()).collect();
    for s in ["←/→: сдвиг", "Tab", "Esc", "закрыт", "Ctrl+L"] {
        assert!(row.contains(s), "{row}");
    }
}

mod search;

#[test]
fn wide_ambiguous_chrome_uses_single_cell_glyphs() {
    use unicode_width::UnicodeWidthStr;
    for md in [true, false] {
        let (_dir, mut app) = document(md, &"plain text\n".repeat(150));
        let mut prefs = app.editor_prefs;
        prefs.page.shell.ambiguous_width = AmbiguousWidth::Wide;
        app.apply_editor_prefs(prefs);
        let area = Rect::new(0, 0, 120, 36);
        for key in [None, Some(K::F(9)), Some(K::Char('l')), Some(K::Down)] {
            if let Some(k) = key {
                send(&mut app, k, M::NONE);
            }
            let mut b = Buffer::empty(area);
            shell::draw(area, &mut b, &mut app);
            let (body, _) = chrome(&app).body(area, false, false);
            assert!(body.y >= 5);
            for y in 0..area.height - 1 {
                for x in 0..area.width {
                    if y < body.y || y >= body.bottom() || x == area.width - 1 {
                        let sym = b[(x, y)].symbol();
                        assert!(sym.width_cjk() <= 1, "md={md} {key:?} ({x},{y}) {sym:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn code_ruler_lock_precedes_collapsed_overview() {
    let (_dir, mut app) = document(false, &"fn test() {}\n".repeat(80));
    let mut prefs = app.editor_prefs;
    prefs.minimap_visible = true;
    app.apply_editor_prefs(prefs);
    app.theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let area = Rect::new(0, 0, 80, 24);
    let mut b = Buffer::empty(area);
    shell::draw(area, &mut b, &mut app);
    assert_eq!(b[(78, 2)].symbol(), "◆");
    assert_eq!(b[(79, 3)].symbol(), "┃");
}

#[test]
fn goto_changes_and_step_both_directions() {
    for name in ["code.rs", "notes.md"] {
        let (_d, mut app) = super::git_changes_tests::fixture(name);
        draw(&mut app, 36);
        send(&mut app, K::F(5), M::NONE);
        let rows = draw(&mut app, 36);
        assert!(rows.iter().any(|r| r.contains("Изменения")));
        send(&mut app, K::Home, M::NONE);
        send(&mut app, K::Enter, M::NONE);
        let line = |a: &WorkspaceApp| a.file_edit.as_ref().unwrap().location().position.line;
        assert_eq!(line(&app), 2);
        send(&mut app, K::PageDown, M::ALT);
        assert_eq!(line(&app), 12);
        send(&mut app, K::PageUp, M::ALT);
        assert_eq!(line(&app), 2);
        send(&mut app, K::F(5), M::NONE);
        send(&mut app, K::End, M::NONE);
        send(&mut app, K::Enter, M::NONE);
        assert!(app.file_edit.as_ref().unwrap().editor.inner());
    }
}
