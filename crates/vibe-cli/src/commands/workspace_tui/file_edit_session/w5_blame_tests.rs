#![deny(unsafe_code)]
use super::{w4_review_view_tests::*, *};
use crate::commands::tree::tui::{
    theme::{PaletteName, Tier},
    ui::diff::{DiffLayout, DiffViewMode},
};
use file_manager::{DiffSideSpec, PairViewer};
use ratatui_crossterm::crossterm::event::{
    KeyEvent, KeyModifiers as M, MouseButton, MouseEvent, MouseEventKind,
};
use std::time::Duration;
fn settle(a: &mut WorkspaceApp) {
    let start = Instant::now();
    loop {
        a.sync_blame();
        if !a.blame.pending() {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(8));
        std::thread::sleep(Duration::from_millis(5));
    }
}
fn enable(a: &mut WorkspaceApp) {
    draw(a, 120, 36);
    key(a, K::Char('b'), M::ALT);
    assert!(session(a).blame.enabled);
    settle(a);
    draw(a, 120, 36);
    assert!(!session(a).blame.hits.is_empty());
}
fn click(a: &mut WorkspaceApp, n: usize) {
    let r = session(a)
        .blame
        .hits
        .iter()
        .find(|(_, i, _)| *i == n)
        .unwrap()
        .0;
    assert!(a.blame_event(&Event::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: r.x,
        row: r.y,
        modifiers: M::NONE
    })));
}
fn press(k: K) -> KeyEvent {
    KeyEvent::new(k, M::NONE)
}
#[test]
fn canvas_and_original() {
    let (_d, mut a) = setup("sample.rs", "alpha\nbeta\n", "alpha\nlocal\nbeta\n");
    enable(&mut a);
    let s = session(&mut a);
    assert_eq!(s.blame.slot.unwrap().width, 20);
    assert_eq!(
        s.blame_line(1, UiLang::Ru).unwrap().author,
        "вы, не в коммите"
    );
    click(&mut a, 1);
    assert!(
        a.blame
            .detail
            .take()
            .unwrap()
            .actions(UiLang::En)
            .is_empty()
    );
    click(&mut a, 0);
    assert_eq!(a.blame.detail.take().unwrap().actions(UiLang::En).len(), 5);
    key(&mut a, K::Enter, M::NONE);
    draw(&mut a, 120, 36);
    assert!(a.blame.ticket.is_none());
    let s = session(&mut a);
    assert_eq!(s.blame_line(0, UiLang::Ru).unwrap().author, "не сохранено");
    assert_eq!(s.blame_line(1, UiLang::Ru).unwrap().author, "Test");
    command(&mut a, "review.show.original");
    draw(&mut a, 120, 36);
    let s = session(&mut a);
    assert_eq!(s.blame_line(1, UiLang::Ru).unwrap().author, "Test");
    if let Some(Source(e)) = &s.review_view.original_editor {
        assert!(e.live_changes.as_ref().unwrap().line_change(1).is_none());
    } else {
        panic!()
    }
}
#[test]
fn compact_blame() {
    let (_d, mut a) = setup("a.rs", "abc\n", "abc\n");
    a.theme = Theme::new(PaletteName::RosePine, Tier::T0);
    enable(&mut a);
    let b = draw(&mut a, 80, 24);
    assert!(lines(&b).join("\n").contains('*'));
    assert_eq!(session(&mut a).blame.slot.unwrap().width, 10);
    draw(&mut a, 64, 24);
    assert!(session(&mut a).blame.slot.is_none_or(|r| r.width == 1));
    draw(&mut a, 42, 24);
    a.sync_blame();
    assert!(a.flash.take().is_some());
    draw(&mut a, 42, 24);
    a.sync_blame();
    assert!(a.flash.is_none());
}
#[test]
fn prose_shift() {
    let (_d, mut a) = setup("a.md", "alpha\n", "alpha\n");
    let x = |a: &mut WorkspaceApp| {
        lines(&draw(a, 120, 36))
            .iter()
            .find_map(|s| s.find("alpha").map(|i| s[..i].chars().count()))
            .unwrap()
    };
    let before = x(&mut a);
    enable(&mut a);
    assert_eq!(x(&mut a), before + 4);
}
fn pair(root: &std::path::Path, name: &str) -> PairViewer {
    let mut p = PairViewer::start_pair(
        DiffSideSpec::Revision {
            worktree_root: root.into(),
            rev: "HEAD".into(),
            rel_path: name.into(),
            label: "HEAD".into(),
        },
        DiffSideSpec::File(root.join(name)),
        Default::default(),
    );
    p.wait_ready();
    p.view.get_mut().prefs.view_mode = DiffViewMode::SideBySide;
    p.handle_key(press(K::Char('b')));
    p
}
#[test]
fn viewer_and_diff() {
    let (d, mut a) = setup("a.rs", "abc\n", "abc\ndef\n");
    enable(&mut a);
    a.file_edit = None;
    a.files.test_viewer(d.path().join("a.rs"));
    a.files
        .viewer_mut()
        .unwrap()
        .handle_key(press(K::Char('b')));
    settle(&mut a);
    let v = a.files.viewer_mut().unwrap();
    assert_eq!(v.blame_rows[0].as_ref().unwrap().author, "Test");
    v.handle_key(press(K::Enter));
    a.sync_blame();
    assert!(a.blame.detail.take().is_some());
    a.blame.diff = Some(pair(d.path(), "a.rs"));
    settle(&mut a);
    for (width, expected) in [
        (119, DiffLayout::SideBySideCompact),
        (120, DiffLayout::SideBySideFull),
        (70, DiffLayout::Unified),
    ] {
        draw(&mut a, width, 36);
        let view = a.blame.diff.as_mut().unwrap().view.get_mut();
        assert_eq!(view.layout, expected);
        assert!(view.blame_enabled && !view.blame_rows.is_empty());
    }
    assert_eq!(a.blame.service.cache_len(), 1);
}

#[test]
fn provenance_and_revision_actions() {
    use vibe_wt::git_client::blame::BlameTarget;
    let (d, mut a) = setup("a.rs", "old\nkept\n", "kept\nnew\n");
    w4_review_view_tests::run(
        d.path(),
        &[
            "-c",
            "user.name=Second",
            "-c",
            "user.email=test@example.org",
            "commit",
            "-qam",
            "replace",
        ],
    );
    session(&mut a).refresh_git_changes();
    session(&mut a).refresh_line_map_now();
    enable(&mut a);
    click(&mut a, 1);
    a.blame_event(&Event::Key(press(K::Char('4'))));
    assert_eq!(
        a.blame.request.as_ref().unwrap().options.ignore_revs.len(),
        1
    );
    settle(&mut a);
    command(&mut a, "blame.toggle");
    command(&mut a, "blame.toggle");
    settle(&mut a);
    draw(&mut a, 120, 36);
    click(&mut a, 1);
    a.blame_event(&Event::Key(press(K::Char('3'))));
    assert!(
        matches!(&a.blame.request.as_ref().unwrap().target,BlameTarget::Revision(rev) if rev.ends_with('^'))
    );
    settle(&mut a);
    session(&mut a)
        .select_base(
            review_bases::ReviewBaseKind::Revision("HEAD^".into()),
            UiLang::Ru,
        )
        .unwrap();
    command(&mut a, "review.show.original");
    settle(&mut a);
    draw(&mut a, 120, 36);
    assert_eq!(
        session(&mut a).blame_line(0, UiLang::Ru).unwrap().author,
        "удалено после HEAD^"
    );
    assert!(session(&mut a).blame_line(2, UiLang::Ru).is_none());
    click(&mut a, 0);
    assert!(a.blame.reverse.is_none());
    a.blame_event(&Event::Key(press(K::Enter)));
    assert_eq!(a.blame.reverse, Some(0));
    settle(&mut a);
    assert!(a.blame.detail.as_ref().unwrap().row.summary.is_some());
}
#[test]
fn cancel_drops_subscription() {
    let (_d, mut a) = setup("a.rs", "abc\n", "abc\n");
    command(&mut a, "blame.toggle");
    if let Some(ticket) = a.blame.ticket {
        assert!(a.blame_event(&Event::Key(press(K::Esc))));
        assert!(matches!(
            a.blame.service.poll(ticket),
            vibe_wt::git_client::blame_service::BlameProgress::Cancelled
        ));
    }
}

#[test]
fn modified_and_whitespace_are_local_in_both_editors_and_viewer() {
    use crate::commands::tree::tui::ui::editor::LineMapHunkKind::*;
    for name in ["code.rs", "text.md"] {
        let (d, mut a) = setup(name, "old\nkeep\na b\n", "new\nkeep\na  b\n");
        enable(&mut a);
        let s = session(&mut a);
        let map = s.live.latest.as_ref().unwrap();
        for (i, kind) in [(0, Modified), (2, WhitespaceOnly)] {
            assert_eq!(map.hunk_at_new_line(i).unwrap().kind, kind);
            let row = s.blame_line(i, UiLang::Ru).unwrap();
            assert_eq!(row.author, "вы, не в коммите");
            assert!(row.uncommitted && row.oid.is_none() && !row.latest);
        }
        click(&mut a, 1);
        let text = lines(&draw(&mut a, 120, 36)).join("\n");
        assert!(
            text.contains("Авторство строки 2") && text.contains("* — самый новый коммит в файле"),
            "{text}"
        );
        a.blame.detail = None;
        a.file_edit = None;
        a.files.test_viewer(d.path().join(name));
        a.files.viewer_mut().unwrap().toggle_blame();
        settle(&mut a);
        let rows = &a.files.viewer_mut().unwrap().blame_rows;
        for i in [0, 2] {
            let row = rows[i].as_ref().unwrap();
            assert_eq!(row.author, "вы, не в коммите");
            assert!(row.uncommitted && row.oid.is_none() && !row.latest);
        }
        assert_eq!(rows[1].as_ref().unwrap().author, "Test");
    }
}
