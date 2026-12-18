#![deny(unsafe_code)]
use super::*;

#[test]
fn commit_dialog_and_commit_screen_use_distinct_keys() {
    use crate::commands::workspace_tui::shell;
    let (_tmp, mut app, _, leaf) = live();
    std::fs::write(leaf.join("tracked"), "modified").unwrap();
    let send = |app: &mut WorkspaceApp, code, mods| {
        shell::handle(&Event::Key(KeyEvent::new(code, mods)), app).unwrap();
    };
    send(&mut app, K::Char('C'), M::SHIFT);
    assert!(app.worktrees.commit_modal.take().is_some());
    send(&mut app, K::Char('k'), M::CONTROL);
    assert_eq!(app.active, Screen::Commit);
    assert!(app.worktrees.commit_modal.is_none());
}
