#![deny(unsafe_code)]
use super::super::{
    help_modal, keyboard_modal::KeyboardModal, settings_screen, shell, snapshot_headless,
};
use super::*;
use crate::commands::prefs::tui::settings::PAGE_KEYBOARD_SHORTCUTS;
use ratatui_crossterm::crossterm::event::MouseEvent;
pub(super) fn fixture(screen: Screen) -> (tempfile::TempDir, WorkspaceApp) {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path().join("workspace");
    std::fs::create_dir(&workspace).unwrap();
    let mut app = WorkspaceApp::new(screen, None, workspace, None, true);
    app.lang = UiLang::En;
    (root, app)
}
pub(super) fn send(app: &mut WorkspaceApp, e: Event) {
    let _ = shell::handle(&e, app).unwrap();
}
fn key(k: K) -> Event {
    Event::Key(KeyEvent::new(k, M::NONE))
}
fn click(r: Rect) -> Event {
    Event::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: r.x,
        row: r.y,
        modifiers: M::NONE,
    })
}
pub(super) fn find(v: &mut ShortcutsView, q: &str) {
    v.query = q.into();
    v.filter();
}
pub(super) fn select(v: &mut ShortcutsView, group: &str, name: &str) {
    v.selected=v.rows.iter().position(|row|matches!(row,Row::Item(i) if v.entries[*i].addr==ActionAddr::new(group,name).unwrap())).unwrap();
}
#[test]
fn groups_ranking_aliases_and_languages() {
    let (_root, mut app) = fixture(Screen::Worktrees);
    help_modal::open(&mut app);
    let v = &mut app.help.modal;
    assert_eq!(
        v.rows
            .iter()
            .filter_map(|row| if let Row::Heading(i) = row {
                Some(*i)
            } else {
                None
            })
            .collect::<Vec<_>>(),
        [0, 1, 2]
    );
    let results = ["ctrl+k", "ctrl k", "^k"].map(|q| {
        find(v, q);
        assert_eq!(v.selected().unwrap().group, 1);
        assert_eq!(v.selected().unwrap().addr.name(), "commit");
        v.rows
            .iter()
            .map(|r| match r {
                Row::Item(i) => *i,
                _ => panic!(),
            })
            .collect::<Vec<_>>()
    });
    assert!(results[0].len() >= 3);
    assert_eq!(results[0], results[1]);
    assert_eq!(results[0], results[2]);
    for q in ["branch", "удалить", "палитра", "shift+f3"] {
        find(v, q);
        assert!(!v.rows.is_empty(), "{q}");
    }
    for id in ["file.prev", "file.next"] {
        let a = app
            .actions
            .registry
            .get(&ActionAddr::new("vibe.commit", id).unwrap())
            .unwrap();
        assert_eq!(a.scope().id, SCOPE_COMMIT_TREE_DIFF.id);
        assert_eq!(screen_for_scope(a.scope().id), Some(Screen::Commit));
    }
}
#[test]
fn columns_fit_visible_shortcuts_in_both_hosts() {
    use crate::commands::tree::tui::theme::{PaletteName, Tier};
    for lang in [UiLang::En, UiLang::Ru] {
        for tier in [Tier::T3, Tier::T0] {
            let (_root, mut app) = fixture(Screen::Worktrees);
            app.lang = lang;
            app.theme = Theme::new(PaletteName::MisanthropicDark, tier);
            help_modal::open(&mut app);
            for (w, h) in [(120, 36), (80, 24)] {
                let text = snapshot_headless(&mut app, w, h, &[]).unwrap();
                assert_columns(&app.help.modal, &text, lang);
            }
            app.help.open = false;
            app.active = Screen::Settings;
            settings_screen::activate(&mut app).unwrap();
            let s = app.settings.as_mut().unwrap();
            s.lang = lang;
            s.theme = Theme::new(PaletteName::MisanthropicDark, tier);
            assert!(s.select_search_target(PAGE_KEYBOARD_SHORTCUTS, None));
            for (w, h) in [(120, 36), (80, 24)] {
                let text = snapshot_headless(&mut app, w, h, &[]).unwrap();
                assert_columns(&app.help.page, &text, lang);
                if w == 120 && matches!(lang, UiLang::Ru) {
                    assert!(text.contains("Показать или скрыть источник значения"));
                    // The wrapped Russian toolbar puts this row just below the fold.
                    app.help
                        .page
                        .set_query("Перейти к содержащему рабочему дереву");
                    let filtered = snapshot_headless(&mut app, w, h, &[]).unwrap();
                    assert!(
                        filtered.contains("Перейти к содержащему рабочему дереву "),
                        "{filtered}"
                    );
                    app.help.page.set_query("");
                }
            }
        }
    }
}

fn assert_columns(v: &ShortcutsView, text: &str, lang: UiLang) {
    let t = v.table;
    let mut keys = 8;
    let mut scope = 6;
    for row in v.rows.iter().skip(v.offset).take(t.height as usize) {
        if let Row::Item(i) = row {
            keys = keys.max(v.entries[*i].keys.chars().count());
            scope = scope.max(v.entries[*i].scope.chars().count());
        }
    }
    if v.host != ShortcutsHost::HelpModal {
        assert!(scope <= 12);
    }
    let header: String = text
        .lines()
        .nth(t.y as usize - 1)
        .unwrap()
        .chars()
        .skip(t.x as usize)
        .take(t.width as usize)
        .collect();
    let (a, rest) = header.split_once(lang.tr("Keys", "Клавиши")).unwrap();
    let (k, _) = rest.split_once(lang.tr("Where", "Где")).unwrap();
    assert!(a.starts_with(lang.tr("Action", "Действие")) && a.ends_with("  "));
    assert!(k.ends_with("  "));
    assert!(k.chars().count() + lang.tr("Keys", "Клавиши").chars().count() >= keys.min(8) + 2);
}

fn assert_action_width(text: &str) {
    let header = text.lines().find(|line| line.contains("Where")).unwrap();
    let (_, columns) = header.split_once("Action").unwrap();
    let (gap, _) = columns.split_once("Keys").unwrap();
    let action_width = "Action".len() + gap.len() - 1;
    assert!(action_width >= 26, "{header}");
}
#[test]
fn frame_is_fixed_and_columns_survive_filtering() {
    let (_root, mut app) = fixture(Screen::Worktrees);
    send(&mut app, key(K::Char('?')));
    assert!(app.help.open);
    let draw = |a: &mut WorkspaceApp| snapshot_headless(a, 80, 24, &[]).unwrap();
    let empty = draw(&mut app);
    assert_action_width(&empty);

    let frame = app.help.modal.frame;
    assert!(app.help.modal.rows.len() > 500);
    find(&mut app.help.modal, "ctrl+shift+p");
    assert!(draw(&mut app).contains("F1/Ctrl+P/Ctrl…"));
    find(&mut app.help.modal, "ctrl+k");
    let text = draw(&mut app);
    assert_eq!(frame, app.help.modal.frame);
    assert!(
        text.contains("Ctrl+K") && text.contains("Worktrees"),
        "{text}"
    );
    find(&mut app.help.modal, "Ctrl+X");
    let text = draw(&mut app);
    assert!(
        text.contains("Ctrl+X q") && text.contains("Files"),
        "{text}"
    );
}
#[test]
fn option_dead_character_tab_mouse_and_escape() {
    let (_root, mut app) = fixture(Screen::Worktrees);
    help_modal::open(&mut app);
    send(&mut app, key(K::Char('˚')));
    assert!(!app.help.modal.press && app.help.modal.notice);
    snapshot_headless(&mut app, 80, 24, &[]).unwrap();
    let button = app.help.modal.toggle;
    for e in [
        click(button),
        key(K::Tab),
        Event::Key(KeyEvent::new(K::Char('k'), M::ALT)),
    ] {
        send(&mut app, e.clone());
        assert!(app.help.modal.press);
        send(&mut app, e);
        assert!(!app.help.modal.press);
    }
    send(&mut app, key(K::Tab));
    send(&mut app, key(K::F(1)));
    assert!(!app.navigation_open());
    send(
        &mut app,
        Event::Key(KeyEvent::new(K::Char('x'), M::CONTROL)),
    );
    assert!(app.help.modal.rows.len() >= 9);
    send(&mut app, key(K::Esc));
    assert!(app.help.open && !app.help.modal.press);
    find(&mut app.help.modal, "ctrl+i");
    assert!(
        snapshot_headless(&mut app, 80, 24, &[])
            .unwrap()
            .contains("Terminal Key Probe")
    );
    send(&mut app, key(K::Enter));
    assert!(matches!(
        app.keyboard_modal,
        Some(KeyboardModal::KeyProbe(_))
    ));
}
#[test]
fn disabled_current_other_and_everywhere() {
    let (_root, mut app) = fixture(Screen::Settings);
    settings_screen::activate(&mut app).unwrap();
    help_modal::open(&mut app);
    select(&mut app.help.modal, "core", "cache");
    send(&mut app, key(K::Enter));
    assert!(app.help.open);
    assert!(
        snapshot_headless(&mut app, 120, 36, &[])
            .unwrap()
            .contains("Select a local cache first")
    );
    select(&mut app.help.modal, "vibe.prefs", "keyboard.probe");
    send(&mut app, key(K::Enter));
    assert!(matches!(
        app.keyboard_modal.take(),
        Some(KeyboardModal::KeyProbe(_))
    ));
    help_modal::open(&mut app);
    select(&mut app.help.modal, "vibe.worktrees", "remove");
    send(&mut app, key(K::Enter));
    assert_eq!(app.active, Screen::Worktrees);
    assert!(!app.worktrees.has_blocking_overlay());
    help_modal::open(&mut app);
    find(&mut app.help.modal, "branch");
    send(&mut app, key(K::F(1)));
    assert!(app.navigation_open());
    assert_eq!(app.omni.search.query, "branch");
}
#[test]
fn settings_page_edits_without_running() {
    let (_root, mut app) = fixture(Screen::Settings);
    settings_screen::activate(&mut app).unwrap();
    assert!(
        app.settings
            .as_mut()
            .unwrap()
            .select_search_target(PAGE_KEYBOARD_SHORTCUTS, None)
    );
    let text = snapshot_headless(&mut app, 80, 24, &[]).unwrap();
    assert_action_width(&text);
    assert!(text.contains("Enter: Edit"));
    select(&mut app.help.page, "core", "screen.files");
    send(&mut app, key(K::Enter));
    assert_eq!(app.active, Screen::Settings);
    assert!(app.settings.as_ref().unwrap().form_focused);
    assert!(app.help.page.editing());
    send(&mut app, key(K::Esc));
    send(&mut app, key(K::Tab));
    assert!(app.help.page.press);
    send(&mut app, key(K::Esc));
    send(&mut app, key(K::Esc));
    assert!(!app.settings.as_ref().unwrap().form_focused);
}

#[test]
fn clean_terminal_keys_does_not_run_assistant_as_apply() {
    use crate::commands::{
        prefs::tui::settings::PAGE_KEYBOARD_TERMINAL_KEYS,
        tree::tui::settings::ui_prefs::KEYBOARD_HINT_DISMISSED,
    };
    let (_root, mut app) = fixture(Screen::Settings);
    settings_screen::activate(&mut app).unwrap();
    let s = app.settings.as_mut().unwrap();
    assert!(s.select_search_target(PAGE_KEYBOARD_TERMINAL_KEYS, Some(KEYBOARD_HINT_DISMISSED)));
    assert!(!s.has_unsaved_changes());
    help_modal::open_with_query(&mut app, "Apply");
    let selected = app.help.modal.selected().unwrap();
    assert_eq!(selected.addr.name(), "apply");
    assert!(!selected.disabled && !selected.note.contains("assistant"));
    let addr = selected.addr.clone();
    let _ = run_action(&mut app, &addr, false).unwrap();
    assert!(!app.help.open && app.keyboard_modal.is_none());
    let addr = ActionAddr::new("vibe.worktrees", "remove").unwrap();
    let _ = run_action(&mut app, &addr, true).unwrap();
    assert_eq!(app.active, Screen::Worktrees);
    assert!(!app.help.open && !app.worktrees.has_blocking_overlay());
}

#[test]
fn authored_order_and_complete_wide_scopes() {
    for lang in [UiLang::En, UiLang::Ru] {
        let (_root, mut app) = fixture(Screen::Settings);
        settings_screen::activate(&mut app).unwrap();
        app.lang = lang;
        let s = app.settings.as_mut().unwrap();
        s.lang = lang;
        assert!(s.select_search_target(PAGE_KEYBOARD_SHORTCUTS, None));
        snapshot_headless(&mut app, 120, 36, &[]).unwrap();
        help_modal::open(&mut app);
        snapshot_headless(&mut app, 120, 36, &[]).unwrap();
        for v in [&mut app.help.modal, &mut app.help.page] {
            assert_eq!(v.selected().unwrap().addr.name(), "up");
            for group in 0..3 {
                let names: Vec<_> = v
                    .entries
                    .iter()
                    .filter(|e| e.group == group)
                    .map(|e| e.addr.name())
                    .collect();
                let pos = |id: &str| names.iter().position(|n| *n == id).unwrap();
                match group {
                    0 => assert!(pos("down") < pos("apply") && pos("apply") < pos("quit")),
                    1 => assert!(pos("next") < pos("zen") && pos("zen") < pos("quit")),
                    _ => assert!(pos("move.up") < pos("save") && pos("save") < pos("close")),
                }
            }
            let mut seen = std::collections::HashSet::new();
            for row in 0..v.rows.len() {
                let Row::Item(i) = v.rows[row] else { continue };
                let scope = v.entries[i].scope.clone();
                if !seen.insert(scope.clone()) {
                    continue;
                }
                v.selected = row;
                let mut buf = Buffer::empty(Rect::new(0, 0, 120, 36));
                let area = if v.host == ShortcutsHost::HelpModal {
                    buf.area
                } else {
                    v.frame
                };
                v.draw(area, &mut buf, &app.theme, lang);
                let y = v.table.y + (row - v.offset) as u16;
                let text: String = (v.table.x..v.table.right())
                    .map(|x| buf[(x, y)].symbol())
                    .collect();
                assert!(text.trim_end().ends_with(&scope), "{scope}: {text}");
            }
        }
    }
}

#[test]
fn tier_separators_and_localized_details() {
    use crate::commands::tree::tui::theme::{PaletteName, Tier};
    let (_root, mut app) = fixture(Screen::Files);
    for (tier, sep, wrong) in [(Tier::T3, " · ", "|"), (Tier::T0, " | ", "·")] {
        app.theme = Theme::new(PaletteName::MisanthropicDark, tier);
        for lang in [UiLang::En, UiLang::Ru] {
            app.lang = lang;
            for host in [ShortcutsHost::HelpModal, ShortcutsHost::SettingsPage] {
                let mut v = ShortcutsView::new(&app, host);
                v.set_query("ctrl+x");
                select(&mut v, "vibe.files", "preview");
                let badge = lang.tr("Read-only", "Только чтение");
                let mut buf = Buffer::empty(Rect::new(0, 0, 120, 36));
                v.draw(buf.area, &mut buf, &app.theme, lang);
                let line = |y| {
                    (v.frame.x + 1..v.frame.right() - 1)
                        .map(|x| buf[(x, y)].symbol())
                        .collect::<String>()
                };
                let detail = line(v.frame.bottom() - 4);
                if host == ShortcutsHost::SettingsPage {
                    assert_eq!(
                        detail.trim(),
                        format!(
                            "{}{sep}{}{sep}{badge}",
                            lang.tr("Default", "Стандартное"),
                            v.selected().unwrap().keys
                        )
                    );
                } else {
                    assert_eq!(detail.trim(), badge);
                }
                if host == ShortcutsHost::HelpModal {
                    let footer: String = (0..buf.area.width)
                        .map(|x| buf[(x, buf.area.bottom() - 1)].symbol())
                        .collect();
                    assert!(
                        footer.contains(lang.tr("Enter: Run", "Enter: выполнить")),
                        "{footer}"
                    );
                    assert!(!footer.contains(wrong));
                } else {
                    assert_eq!(
                        line(v.frame.bottom() - 2).trim(),
                        lang.tr("Saves immediately", "Сохраняется сразу")
                    );
                }
                v.press = true;
                v.draw(buf.area, &mut buf, &app.theme, lang);
                let button: String = (v.toggle.x..v.toggle.right())
                    .map(|x| buf[(x, v.toggle.y)].symbol())
                    .collect();
                assert_eq!(button, format!("[{}{sep}Tab]", lang.tr("Search", "Поиск")));
            }
        }
    }
}

#[test]
fn parent_directory_full_chords_are_visible() {
    let (_root, mut app) = fixture(Screen::Files);
    app.lang = UiLang::Ru;
    help_modal::open_with_query(&mut app, "Родительский каталог");
    for w in [120, 80, 64] {
        let text = snapshot_headless(&mut app, w, 36, &[]).unwrap();
        assert!(text.contains("Backspace/Ctrl+PageUp"), "{text}");
    }
}

#[test]
fn files_help_has_no_static_editor_legend() {
    let (_root, mut app) = fixture(Screen::Files);
    send(&mut app, key(K::Char('?')));
    assert!(app.help.open);
    let text = snapshot_headless(&mut app, 120, 36, &[]).unwrap();
    for literal in [
        "Editor: F2",
        "Редактор: F2",
        "Ctrl+F Ctrl+R",
        "Alt+Left Alt+E",
    ] {
        assert!(!include_str!("render.rs").contains(literal));
        assert!(!text.contains(literal));
    }
}
