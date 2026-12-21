#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::ui::{
    editor::right_margin::MarkKind,
    editor_chrome::change_lane::{ChangeKind, ChangeStage},
};
use ratatui_crossterm::crossterm::event::{KeyEvent, KeyModifiers as M};
fn send(app: &mut WorkspaceApp, k: K, m: M) {
    let _ = shell::handle(&Event::Key(KeyEvent::new(k, m)), app).unwrap();
}
fn line(app: &WorkspaceApp) -> usize {
    app.file_edit.as_ref().unwrap().location().position.line
}
fn go(app: &mut WorkspaceApp, line: usize) {
    let s = app.file_edit.as_mut().unwrap();
    let mut pos = s.location().position;
    pos.line = line;
    pos.col = 0;
    pos.scroll_top = 0;
    s.editor.restore_position(pos);
}
#[test]
fn dirty_changes_share_gutter_overview_and_navigation() {
    for name in ["code.rs", "notes.md"] {
        let (_d, mut app) = git_changes_tests::fixture(name);
        go(&mut app, 5);
        send(&mut app, K::Char(' '), M::NONE);
        let s = app.file_edit.as_mut().unwrap();
        s.refresh_line_map_now();
        assert!(s.editor.is_dirty());
        let markers = s.live_git.as_ref().unwrap().overview_markers();
        s.editor.contribute(|c| {
            let provider = c.changes().unwrap();
            for (i, kind) in [
                (2, ChangeKind::Modified),
                (5, ChangeKind::WhitespaceOnly),
                (12, ChangeKind::Added),
                (22, ChangeKind::DeletedBetween),
            ] {
                assert_eq!(provider.line_change(i).unwrap().kind, kind, "{name} {i}");
                assert!(
                    markers
                        .iter()
                        .any(|m| m.line == i && m.kind == MarkKind::Change)
                );
            }
            assert_eq!(provider.line_change(12).unwrap().stage, ChangeStage::Staged);
        });
        send(&mut app, K::F(5), M::NONE);
        assert!(app.file_edit.as_ref().unwrap().goto_pick.is_some());
        send(&mut app, K::Home, M::NONE);
        send(&mut app, K::Enter, M::NONE);
        assert_eq!(line(&app), 2);
        send(&mut app, K::PageDown, M::ALT);
        assert_eq!(line(&app), 5);
        send(&mut app, K::PageUp, M::ALT);
        assert_eq!(line(&app), 2);
    }
}
#[test]
fn live_and_reopened_jump_follow_insertions() {
    let (d, mut app) = git_changes_tests::fixture("demo.rs");
    send(&mut app, K::F(5), M::NONE);
    send(&mut app, K::Home, M::NONE);
    send(&mut app, K::Enter, M::NONE);
    assert_eq!(line(&app), 2);
    go(&mut app, 0);
    send(&mut app, K::Enter, M::NONE);
    send(&mut app, K::Left, M::ALT);
    assert_eq!(line(&app), 13);
    send(&mut app, K::Right, M::ALT);
    assert_eq!(line(&app), 1);
    let s = app.file_edit.as_mut().unwrap();
    s.save(false, app.history_sink.as_ref(), app.lang).unwrap();
    go(&mut app, 9);
    let other = d.path().join("other.rs");
    fs::write(&other, "other").unwrap();
    assert!(app.install_editor(Origin::Files, other, None, false, true));
    let path = d.path().join("demo.rs");
    let old = fs::read_to_string(&path).unwrap();
    fs::write(&path, format!("extra\n{old}")).unwrap();
    send(&mut app, K::Left, M::ALT);
    assert_eq!(line(&app), 10);
    send(&mut app, K::Right, M::ALT);
    assert_eq!(line(&app), 0);
}
