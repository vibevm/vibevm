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
        assert_eq!(v.selected().unwrap().group, 0);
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
fn settings_page_is_read_only() {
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
    assert!(text.contains("Read-only |"));
    select(&mut app.help.page, "core", "screen.files");
    send(&mut app, key(K::Enter));
    assert_eq!(app.active, Screen::Settings);
    assert!(app.settings.as_ref().unwrap().form_focused);
    send(&mut app, key(K::Tab));
    assert!(app.help.page.press);
    send(&mut app, key(K::Esc));
    send(&mut app, key(K::Esc));
    assert!(!app.settings.as_ref().unwrap().form_focused);
}
