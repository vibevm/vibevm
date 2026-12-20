#![deny(unsafe_code)]
use super::conflict_resolver::{
    ConflictResolverModal, ResolverChunk, ResolverChunkKind, ResolverLayout,
};

#[test]
fn g3a_frozen_conflict_resolver_modal_exports_exist() {
    assert_eq!(ResolverLayout::for_width(140), ResolverLayout::ThreeColumn);
    assert_eq!(ResolverLayout::for_width(90), ResolverLayout::TwoColumn);
    assert_eq!(ResolverLayout::for_width(58), ResolverLayout::OneColumn);
    let _ = (
        std::any::type_name::<ConflictResolverModal>(),
        std::any::type_name::<ResolverChunk>(),
        std::any::type_name::<ResolverChunkKind>(),
    );
}

use super::conflict_resolver::ResolverAction;
use super::tests::{fixture, git, key, render};
use super::tests_w2b::{deliver, family_child, harness, next};
use super::*;
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyEvent, KeyModifiers as M};
use std::fs;

#[test]
fn g3a_danger_confirm_defaults_to_cancel_plain_amend_copy_and_no_cryptic_summary() {
    let dir = fixture();
    let root = dir.path();
    git(root, &["commit", "-qm", "last file"]);
    git(root, &["remote", "add", "origin", root.to_str().unwrap()]);
    git(root, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    family_child(root);
    let (mut s, rx) = harness(root);
    key(&mut s, K::Char('m'), M::ALT);
    deliver(&mut s, next(&rx)).unwrap();
    let text = render(&s, UiLang::En, 160, 38, "Ctrl+S");
    assert!(text.contains("Last commit (1 file)"), "{text}");
    assert!(
        text.lines()
            .any(|l| l.contains("[x]") && l.contains("a.txt"))
    );
    assert!(!text.contains("Files: 1 · Pushed: 1 · Children: 1"));
    assert!(render(&s, UiLang::Ru, 160, 38, "Ctrl+S").contains("Последний коммит (1 файл)"));
    s.cursor = 0;
    key(&mut s, K::Left, M::NONE);
    assert!(s.collapsed.contains("last-commit"));
    key(&mut s, K::Right, M::NONE);
    assert!(!s.collapsed.contains("last-commit"));
    key(&mut s, K::Down, M::NONE);
    let paths = s.all_paths();
    let selection = s.selection.resolve_selected_paths(&paths);
    for code in [K::Char(' '), K::Insert, K::Enter] {
        key(&mut s, code, M::NONE);
    }
    assert!(s.notice.as_deref().unwrap().contains("read-only"));
    assert!(s.diff.is_none() && s.diff_path.is_none() && rx.try_recv().is_err());
    assert_eq!(
        s.selection.resolve_selected_paths(&s.all_paths()),
        selection
    );
    s.focus = CommitFocus::Diff;
    key(&mut s, K::Char(' '), M::NONE);
    assert_eq!(
        s.selection.resolve_selected_paths(&s.all_paths()),
        selection
    );
    s.message.set_lines(vec!["amended once".into()]);
    let original = git(root, &["rev-parse", "HEAD"]);
    key(&mut s, K::Char('s'), M::CONTROL);
    let modal = render(&s, UiLang::En, 160, 38, "Ctrl+S");
    for text in [
        "DANGER ZONE · Amend commit",
        "Amend the last commit of main?",
        "force push",
        "will need alignment",
        "A backup ref is kept",
        "[ Cancel ]    [ Amend commit ]",
    ] {
        assert!(modal.contains(text), "missing {text}: {modal}");
    }
    assert!(!modal.contains("refs/heads/") && !modal.contains("refs/remotes/"));
    key(&mut s, K::Enter, M::NONE);
    assert!(s.overlay.is_none() && rx.try_recv().is_err());
    assert_eq!(git(root, &["rev-parse", "HEAD"]), original);
    key(&mut s, K::Char('s'), M::CONTROL);
    key(&mut s, K::Right, M::NONE);
    key(&mut s, K::BackTab, M::SHIFT);
    assert!(matches!(&s.overlay, Some(Overlay::DangerConfirm(c)) if !c.confirm_focused));
    key(&mut s, K::Enter, M::NONE);
    assert!(s.overlay.is_none() && rx.try_recv().is_err());
    key(&mut s, K::Char('s'), M::CONTROL);
    key(&mut s, K::Right, M::NONE);
    key(&mut s, K::Enter, M::NONE);
    deliver(&mut s, next(&rx)).unwrap();
    assert_ne!(git(root, &["rev-parse", "HEAD"]), original);
    assert_eq!(git(root, &["log", "-1", "--format=%s"]), "amended once");
}

#[test]
fn g3a_hook_failure_clean_copy_and_unversioned_no_duplicate_files() {
    let dir = fixture();
    let root = dir.path();
    git(root, &["add", "a.txt"]);
    let hook = root.join(".git/hooks/pre-commit");
    fs::write(
        &hook,
        "#!/bin/sh\nprintf 'FIRST_LINE\\nSECOND_LINE\\n' >&2\nexit 1\n",
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let (mut s, rx) = harness(root);
    let tree = render(&s, UiLang::En, 160, 38, "Ctrl+S");
    assert!(
        tree.contains("Unversioned files (2)") && !tree.contains("Unversioned files (2 files)")
    );
    s.selection.select_all(&["a.txt".into()]);
    s.message.set_lines(vec!["hook check".into()]);
    let original = git(root, &["rev-parse", "HEAD"]);
    key(&mut s, K::Char('s'), M::CONTROL);
    assert!(deliver(&mut s, next(&rx)).is_err());
    assert_eq!(
        s.notice.as_deref(),
        Some(
            "Commit was not created: the pre-commit hook failed. Your selection and message are kept."
        )
    );
    for (lang, title, button, bar) in [
        (
            UiLang::En,
            "pre-commit hook failed",
            "[ Close ]",
            "Esc: close",
        ),
        (
            UiLang::Ru,
            "Хук pre-commit не пройден",
            "[ Закрыть ]",
            "Esc: закрыть",
        ),
    ] {
        let text = render(&s, lang, 160, 38, "Ctrl+S");
        for expected in [title, button, bar, "FIRST_LINE", "SECOND_LINE"] {
            assert!(text.contains(expected), "{expected}: {text}");
        }
        assert!(!text.contains("invalid `commit`") && !text.contains("commit hook failed:"));
    }
    assert_eq!(git(root, &["rev-parse", "HEAD"]), original);
    assert!(s.selection.is_selected("a.txt"));
    assert_eq!(s.message.text(), "hook check");
    key(&mut s, K::Esc, M::NONE);
    let status = s.status_notice(s.notice.as_deref().unwrap(), UiLang::Ru);
    assert_eq!(
        status,
        "Коммит не создан: не прошёл хук pre-commit. Выбор и сообщение сохранены."
    );
    for name in ["pre-commit", "commit-msg", "prepare-commit-msg"] {
        assert_eq!(hook_name(&format!("{name} hook failed")), name);
    }
}

pub(super) fn chunk(id: usize, kind: ResolverChunkKind) -> ResolverChunk {
    ResolverChunk {
        id,
        kind,
        ours: vec![format!("ours{id}")],
        theirs: vec![format!("theirs{id}")],
        result: vec![],
        resolved: false,
    }
}
pub(super) fn resolver(chunks: Vec<ResolverChunk>) -> ConflictResolverModal {
    ConflictResolverModal::new("src/file.rs".into(), "main".into(), "topic".into(), chunks)
}
pub(super) fn press(r: &mut ConflictResolverModal, code: K, modifiers: M) -> ResolverAction {
    r.handle_key(KeyEvent::new(code, modifiers), UiLang::En)
}
pub(super) fn resolver_render(
    r: &ConflictResolverModal,
    lang: UiLang,
    width: u16,
    height: u16,
) -> String {
    let area = Rect::new(0, 0, width, height);
    let mut buf = Buffer::empty(area);
    for cell in &mut buf.content {
        cell.set_symbol("Z");
    }
    r.draw(area, &mut buf, &Theme::default(), lang);
    let text = (0..height)
        .map(|y| (0..width).map(|x| buf[(x, y)].symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(!text.contains('Z'), "modal must clear its entire area");
    text
}

#[test]
fn g3a_conflict_resolver_three_two_one_column_layouts_nonconflicting_and_manual_edit() {
    use ResolverChunkKind::*;
    let mut r = resolver(vec![
        chunk(0, OursOnly),
        chunk(1, TheirsOnly),
        chunk(2, BothSame),
        chunk(3, Conflict),
    ]);
    for (lang, labels) in [
        (UiLang::En, ["Ours", "Result", "Theirs"]),
        (UiLang::Ru, ["Наше", "Результат", "Их"]),
    ] {
        let text = resolver_render(&r, lang, 140, 38);
        for label in labels {
            assert!(text.contains(label), "{text}");
        }
    }
    let text = resolver_render(&r, UiLang::En, 90, 28);
    assert!(
        text.contains("Result") && text.contains("Ours · main") && text.contains("s: show theirs")
    );
    press(&mut r, K::Char('s'), M::NONE);
    let text = resolver_render(&r, UiLang::En, 90, 28);
    assert!(text.contains("Theirs · topic") && !text.contains("Ours · main"));
    assert!(text.contains("   2 theirs1"));
    let text = resolver_render(&r, UiLang::En, 72, 24);
    assert!(text.contains("theirs1") && !text.contains("   2 theirs1"));
    let text = resolver_render(&r, UiLang::En, 58, 24);
    assert!(text.contains("[Ours] [Result*] [Theirs]"));
    assert_eq!(text.matches("Tab: pane").count(), 1);
    assert!(text.contains("Tab: pane · a: ours · b: theirs"));
    press(&mut r, K::Tab, M::NONE);
    assert!(resolver_render(&r, UiLang::Ru, 58, 24).contains("[Их*]"));
    press(&mut r, K::Char('s'), M::NONE);
    assert!(resolver_render(&r, UiLang::En, 58, 24).contains("[Ours*]"));
    assert_eq!(r.unresolved_chunks(), 4);
    assert!(
        resolver_render(&r, UiLang::En, 100, 12)
            .contains("Window is too small: make it at least 14 rows high · Esc: close")
    );
    assert!(resolver_render(&r, UiLang::Ru, 100, 12).contains("Окно слишком маленькое"));
    assert_eq!(press(&mut r, K::Enter, M::NONE), ResolverAction::Handled);
    assert!(resolver_render(&r, UiLang::En, 140, 38).contains("Resolve remaining changes first"));
    press(&mut r, K::Char('A'), M::SHIFT);
    assert_eq!((r.unresolved_chunks(), r.unresolved_conflicts()), (1, 1));
    press(&mut r, K::Char('n'), M::NONE);
    press(&mut r, K::Char('3'), M::NONE);
    assert_eq!(
        press(&mut r, K::Char('s'), M::CONTROL),
        ResolverAction::SaveResolved(vec![
            "ours0".into(),
            "theirs1".into(),
            "ours2".into(),
            "ours3".into(),
            "theirs3".into()
        ])
    );
    for (choice, expected) in [
        ('1', "ours0"),
        ('2', "theirs0"),
        ('a', "ours0"),
        ('b', "theirs0"),
    ] {
        let mut single = resolver(vec![chunk(0, Conflict)]);
        press(&mut single, K::Char(choice), M::NONE);
        assert_eq!(
            press(&mut single, K::Enter, M::NONE),
            ResolverAction::SaveResolved(vec![expected.into()])
        );
    }
    let mut edit = resolver(vec![chunk(0, Conflict)]);
    press(&mut edit, K::Char('e'), M::NONE);
    for c in "<<<<<<<".chars() {
        press(&mut edit, K::Char(c), M::NONE);
    }
    press(&mut edit, K::Esc, M::NONE);
    assert_eq!(
        press(&mut edit, K::Char('s'), M::CONTROL),
        ResolverAction::Handled
    );
    assert_eq!(edit.unresolved_chunks(), 1);
    press(&mut edit, K::Char('e'), M::NONE);
    for _ in 0..7 {
        press(&mut edit, K::Delete, M::NONE);
    }
    for c in "clean".chars() {
        press(&mut edit, K::Char(c), M::NONE);
    }
    press(&mut edit, K::Enter, M::NONE);
    press(&mut edit, K::Char('✓'), M::NONE);
    press(&mut edit, K::Esc, M::NONE);
    assert_eq!(
        press(&mut edit, K::Enter, M::NONE),
        ResolverAction::SaveResolved(vec!["clean".into(), "✓".into()])
    );
    assert_eq!(press(&mut edit, K::Esc, M::NONE), ResolverAction::Close);
    for kind in [OursOnly, TheirsOnly, BothSame, Conflict] {
        let mut single = resolver(vec![chunk(0, kind)]);
        assert_eq!(
            press(&mut single, K::Enter, M::NONE),
            ResolverAction::Handled
        );
    }
    for marker in ["<<<<<<<", "|||||||", "=======", ">>>>>>>"] {
        let mut c = chunk(0, Common);
        c.result = vec![marker.into()];
        c.resolved = true;
        assert_eq!(
            press(&mut resolver(vec![c]), K::Enter, M::NONE),
            ResolverAction::Handled
        );
    }
    for source in [
        include_str!("modals.rs"),
        include_str!("conflict_resolver.rs"),
    ] {
        for forbidden in ["std::fs", "std::process", "RepoContext"] {
            assert!(!source.contains(forbidden));
        }
    }
}

#[test]
fn g4a_frozen_resolver_semantics_and_hscroll() {
    use super::conflict_resolver::{ConflictResolverModal, ResolverChunk, ResolverChunkKind};
    let mut modal = ConflictResolverModal::new(
        "src/router.rs".into(),
        "main".into(),
        "feat/tls".into(),
        vec![
            ResolverChunk {
                id: 0,
                kind: ResolverChunkKind::Conflict,
                ours: vec!["pub const HOST: &str = \"api.vibevm.org\";".into()],
                theirs: vec!["pub const HOST: &str = \"tls.vibevm.org\";".into()],
                result: vec!["pub const HOST: &str = \"localhost\";".into()],
                resolved: false,
            },
            ResolverChunk {
                id: 1,
                kind: ResolverChunkKind::Common,
                ours: vec!["pub const REGION: &str = \"eu\";".into()],
                theirs: vec!["pub const REGION: &str = \"eu\";".into()],
                result: vec!["pub const REGION: &str = \"eu\";".into()],
                resolved: true,
            },
            ResolverChunk {
                id: 2,
                kind: ResolverChunkKind::TheirsOnly,
                ours: vec!["pub const LOG_LEVEL: &str = \"info\";".into()],
                theirs: vec!["pub const LOG_LEVEL: &str = \"debug\";".into()],
                result: vec!["pub const LOG_LEVEL: &str = \"info\";".into()],
                resolved: false,
            },
        ],
    );
    assert_eq!(modal.total_changed_chunks(), 2);
    assert_eq!(modal.unresolved_chunks(), 2);
    assert_eq!(modal.horiz_scroll(), 0);
    let _ = modal.handle_key(
        ratatui_crossterm::crossterm::event::KeyEvent::new(
            ratatui_crossterm::crossterm::event::KeyCode::Right,
            ratatui_crossterm::crossterm::event::KeyModifiers::NONE,
        ),
        UiLang::En,
    );
    assert!(modal.horiz_scroll() > 0);
}

#[test]
fn g4a_resolution_words_alignment_and_scrolling() {
    use ResolverChunkKind::*;
    let mut first = chunk(0, Conflict);
    first.result = vec!["original".into()];
    first.ours = vec![format!("abcd{}", "x".repeat(100)), "extra".into()];
    let context = ResolverChunk {
        ours: vec!["context".into()],
        theirs: vec!["context".into()],
        result: vec!["context".into()],
        ..chunk(1, Common)
    };
    let mut r = resolver(vec![first, context, chunk(2, TheirsOnly)]);
    let text = resolver_render(&r, UiLang::En, 180, 30);
    for label in [
        "1 · conflict",
        "2 · can be merged automatically",
        "Chunk 1 of 2: unresolved",
        "base original",
        "a: ours · b: theirs · 3: both",
    ] {
        assert_eq!(text.matches(label).count(), 1, "{text}");
    }
    assert!(!text.contains("[x]") && !text.contains("[ ]") && !text.contains("3 ·"));
    assert!(text.lines().any(|l| l.matches("context").count() == 3));
    assert!(text.lines().any(|l| l.contains("abcd")
        && l.contains("base original")
        && l.contains("theirs0")
        && l.chars().nth(58) == Some('»')));
    press(&mut r, K::Right, M::NONE);
    assert!(!resolver_render(&r, UiLang::En, 180, 30).contains("abcd"));
    press(&mut r, K::Left, M::NONE);
    assert_eq!(r.horiz_scroll(), 0);
    press(&mut r, K::Char('A'), M::SHIFT);
    let text = resolver_render(&r, UiLang::En, 180, 30);
    assert!(
        text.contains("Chunks: 2 · unresolved: 1") && text.contains("2 · merged automatically")
    );
    press(&mut r, K::Down, M::NONE);
    press(&mut r, K::Char('b'), M::NONE);
    press(&mut r, K::Up, M::NONE);
    press(&mut r, K::Char('a'), M::NONE);
    let text = resolver_render(&r, UiLang::En, 180, 30);
    assert!(text.contains("1 · resolved: ours") && text.contains("2 · resolved: theirs"));
    assert!(text.contains("Chunks: 2 · all resolved"));
    assert!(resolver_render(&r, UiLang::Ru, 180, 30).contains("1 · решено: наше"));
    for width in [64, 80, 90, 110] {
        let text = resolver_render(&r, UiLang::En, width, 30);
        assert!(
            text.contains("s: show theirs")
                && text.contains("Ctrl+S: save · e: edit")
                && text.contains("?: Help")
        );
        if width >= 80 {
            assert!(text.contains("a: ours · b: theirs"));
        }
        if width >= 90 {
            assert!(text.contains("n/p: jump"));
        }
        if width >= 110 {
            assert!(text.contains("Esc: close"));
        }
    }
}

pub(super) fn check_resolver_overlay(s: &CommitScreenState) {
    let text = render(s, UiLang::En, 160, 38, "Ctrl+S");
    assert!(text.contains("Merge in progress · main ← topic"), "{text}");
    assert_eq!(text.matches("Esc: close").count(), 1);
    for inactive in [
        "Ctrl+Z",
        "F8:",
        "Space:",
        "Ctrl+K",
        "Enter: resolve",
        "F2: continue",
    ] {
        assert!(!text.contains(inactive), "{text}");
    }
}

pub(super) fn check_rollback(s: &mut CommitScreenState) {
    key(s, K::F(8), M::NONE);
    let text = render(s, UiLang::En, 160, 38, "Ctrl+S");
    for label in [
        "Roll back 1 file?",
        "a.txt",
        "Ctrl+Z · Undo last worktree operation",
        "[ Cancel ]    [ Roll back ]",
    ] {
        assert!(text.contains(label), "{text}");
    }
    assert!(render(s, UiLang::Ru, 160, 38, "Ctrl+S").contains("Откатить 1 файл?"));
    key(s, K::Enter, M::NONE);
    assert!(s.overlay.is_none());
}

pub(super) fn check_saved_rows(s: &mut CommitScreenState) {
    let cursor = s.cursor;
    assert!(s.rows().iter().any(|r| r.category == 9 && r.depth == 0));
    let message = std::mem::replace(
        &mut s.snapshot.as_mut().unwrap().stashes[0].message,
        "long".repeat(25),
    );
    for (category, hint, title) in [
        (6, "Enter: unshelve · Del: delete", "Delete shelf"),
        (10, "Enter: apply · Del: drop", "Drop stash"),
    ] {
        s.cursor = s
            .rows()
            .iter()
            .position(|r| r.category == category)
            .unwrap();
        let text = render(s, UiLang::En, 160, 38, "Ctrl+S");
        assert!(text.contains(hint), "{text}");
        assert!(
            text.lines()
                .any(|l| l.contains("stash@{0}") && l.chars().nth(47) == Some('…')),
            "{text}"
        );
        key(s, K::Delete, M::NONE);
        assert!(
            render(s, UiLang::En, 160, 38, "Ctrl+S").contains(&format!("DANGER ZONE · {title}"))
        );
        key(s, K::Esc, M::NONE);
    }
    s.snapshot.as_mut().unwrap().stashes[0].message = message;
    s.cursor = cursor;
}

pub(super) fn check_unified_preview(s: &mut CommitScreenState) {
    let preview = s.preview.take();
    let shelf_id = s.rows()[s.cursor].key.clone();
    s.accept_shelf_reply(Reply::ShelfPreview {
        shelf_id,
        files: vec![vibe_wt::shelf::ShelfPreviewFile {
            rel_path: "src/token.rs".into(),
            layer: "working".into(),
            diff_text:
                "--- a/src/token.rs\n+++ b/src/token.rs\n@@ -12,2 +20,2 @@\n-old\n+new\n context"
                    .into(),
            hunk_summary: Some("1 of 2 hunks".into()),
        }],
    });
    let text = render(s, UiLang::En, 160, 38, "Ctrl+S");
    for label in [
        "src/token.rs · shelved 1 of 2 hunks",
        "12      -old",
        "20 +new",
        "13   21  context",
    ] {
        assert!(text.contains(label), "{text}");
    }
    assert!(!text.contains("--- a/") && !text.contains("+++ b/"));
    s.preview = preview;
}
