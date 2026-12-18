#![deny(unsafe_code)]
use super::*;

#[test]
fn commit_dialog_and_commit_screen_use_distinct_keys() {
    use crate::commands::workspace_tui::shell;
    let (_tmp, mut app, _, leaf) = live();
    std::fs::write(leaf.join("tracked"), "modified").unwrap();
    let send = |app: &mut WorkspaceApp, code, mods| {
        let _ = shell::handle(&Event::Key(KeyEvent::new(code, mods)), app).unwrap();
    };
    send(&mut app, K::Char('C'), M::SHIFT);
    assert!(app.worktrees.commit_modal.take().is_some());
    send(&mut app, K::Char('k'), M::CONTROL);
    assert_eq!(app.active, Screen::Commit);
    assert!(app.worktrees.commit_modal.is_none());
}

#[test]
fn d_refuses_dirty_or_parent_without_opening_general_remove() {
    use crate::commands::workspace_tui::snapshot_headless;
    for (lang, dirty, parent) in [
        (UiLang::En, "has changes", "has children"),
        (UiLang::Ru, "есть изменения", "есть дочерние"),
    ] {
        let (_tmp, mut a, _, leaf) = live();
        a.lang = lang;
        press(&mut a, K::F(8), M::NONE);
        assert!(a.worktrees.dialog.take().is_some() && !a.jobs_open());
        let i = a.worktrees.cursor().unwrap();
        a.worktrees.model.nodes[i].children.push(1 - i);
        for reason in [parent, dirty] {
            if reason == dirty {
                a.worktrees.model.nodes[i].children.clear();
                std::fs::write(leaf.join("dirty"), "keep").unwrap();
            }
            press(&mut a, K::Char('d'), M::NONE);
            assert!(a.worktrees.dialog.is_none() && !a.jobs_open() && leaf.exists());
            let frame = snapshot_headless(&mut a, 120, 36, &[]).unwrap();
            assert!(
                frame
                    .lines()
                    .any(|line| line.contains(reason) && line.contains("F8")),
                "{frame}"
            );
        }
    }
}
