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
    s.message.lines = vec!["amended once".into()];
    let original = git(root, &["rev-parse", "HEAD"]);
    key(&mut s, K::Char('s'), M::CONTROL);
    let modal = render(&s, UiLang::En, 160, 38, "Ctrl+S");
    for text in [
        "DANGER ZONE · Amend commit",
        "Amend the last commit of main?",
        "force push",
        "will need alignment",
        "A backup ref is kept",
        "[ Cancel ]  [ Amend commit ]",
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
    s.message.lines = vec!["hook check".into()];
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

fn chunk(id: usize, kind: ResolverChunkKind) -> ResolverChunk {
    ResolverChunk {
        id,
        kind,
        ours: vec![format!("ours{id}")],
        theirs: vec![format!("theirs{id}")],
        result: vec![],
        resolved: false,
    }
}
fn resolver(chunks: Vec<ResolverChunk>) -> ConflictResolverModal {
    ConflictResolverModal::new("src/file.rs".into(), "main".into(), "topic".into(), chunks)
}
fn press(r: &mut ConflictResolverModal, code: K, modifiers: M) -> ResolverAction {
    r.handle_key(KeyEvent::new(code, modifiers), UiLang::En)
}
fn resolver_render(r: &ConflictResolverModal, lang: UiLang, width: u16, height: u16) -> String {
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
        text.contains("Result") && text.contains("Ours · main") && text.contains("s: switch side")
    );
    press(&mut r, K::Char('s'), M::NONE);
    let text = resolver_render(&r, UiLang::En, 90, 28);
    assert!(text.contains("Theirs · topic") && !text.contains("Ours · main"));
    assert!(text.contains("   1 theirs0"));
    let text = resolver_render(&r, UiLang::En, 72, 24);
    assert!(text.contains("theirs0") && !text.contains("   1 theirs0"));
    let text = resolver_render(&r, UiLang::En, 58, 24);
    assert!(text.contains("[1:Ours] [2:Result*] [3:Theirs]"));
    assert!(text.contains("1/2/3: panes · a/b: accept"));
    press(&mut r, K::Char('1'), M::NONE);
    assert!(resolver_render(&r, UiLang::En, 58, 24).contains("[1:Ours*]"));
    press(&mut r, K::Char('3'), M::NONE);
    assert!(resolver_render(&r, UiLang::Ru, 58, 24).contains("[3:Их*]"));
    assert_eq!(r.unresolved_chunks(), 4);
    assert!(
        resolver_render(&r, UiLang::En, 100, 12).contains("Terminal too short (need >= 14 rows)")
    );
    assert!(resolver_render(&r, UiLang::Ru, 100, 12).contains("Экран слишком низкий"));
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
