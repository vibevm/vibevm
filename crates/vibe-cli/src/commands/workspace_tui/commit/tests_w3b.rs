#![deny(unsafe_code)]
use super::CommitScreenState;

#[test]
fn g3b_frozen_commit_w3b_conflict_and_shelf_accessors_exist() {
    let state = CommitScreenState::default();
    assert!(!state.conflict_resolver_open());
    assert!(state.shelf_preview_open().is_none());
}

use super::tests::{git, key, render};
use super::tests_w2b::next;
use super::*;
use ratatui_crossterm::crossterm::event::{Event, KeyCode as K, KeyEvent, KeyModifiers as M};
use std::{fs, process::Command as Process};
use vibe_wt::git_client::{ConflictFileKind, ConflictResolution};

#[test]
fn g3b_nontext_controls_and_request_binding() {
    use super::conflict_resolver::{ConflictResolverModal, ResolverAction};
    use vibe_wt::git_client::{ConflictSide, ThreeWayFile};
    for kind in [
        ConflictFileKind::Binary,
        ConflictFileKind::Special,
        ConflictFileKind::ModifyDelete {
            kept_side: ConflictSide::Ours,
        },
        ConflictFileKind::ModifyDelete {
            kept_side: ConflictSide::Theirs,
        },
    ] {
        let file = ThreeWayFile {
            rel_path: "a.txt".into(),
            kind,
            eol: "\r\n".into(),
            has_trailing_eol: true,
            base_text: None,
            ours_text: None,
            theirs_text: None,
            base_size: None,
            ours_size: None,
            theirs_size: None,
            chunks: vec![],
        };
        let mut modal = ConflictResolverModal::from_three_way(&file, "main".into(), "topic".into());
        assert_eq!(modal.resolved_bytes(&[]), b"");
        assert_eq!(
            modal.resolved_bytes(&["one".into(), "two".into()]),
            b"one\r\ntwo\r\n"
        );
        let area = ratatui_core::layout::Rect::new(0, 0, 58, 24);
        modal.draw(
            area,
            &mut ratatui_core::buffer::Buffer::empty(area),
            &Theme::default(),
            UiLang::Ru,
        );
        for (code, mods) in [
            (K::Enter, M::NONE),
            (K::Char('s'), M::CONTROL),
            (K::Char('3'), M::NONE),
            (K::Char('e'), M::NONE),
        ] {
            assert_eq!(
                modal.handle_key(KeyEvent::new(code, mods), UiLang::En),
                ResolverAction::Handled
            );
        }
        for code in ['1', '2', 'd'] {
            assert_eq!(
                modal.handle_key(KeyEvent::new(K::Char(code), M::NONE), UiLang::En),
                ResolverAction::Handled
            );
        }
    }
    let dir = merge_repo();
    let (mut s, rx) = harness(dir.path());
    for guard in 0..3 {
        focus(&mut s, 8, Some("a.txt"));
        key(&mut s, K::Enter, M::NONE);
        let stale = next(&rx);
        match guard {
            0 => s.cursor = 0,
            1 => s.generation += 1,
            _ => s.root = Some(dir.path().join("other")),
        }
        deliver(&mut s, stale).unwrap();
        assert!(!s.conflict_resolver_open());
        s.root = Some(dir.path().into());
    }
}

pub(super) fn repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    git(root, &["init", "-qb", "main"]);
    for (name, value) in [
        ("user.name", "Test"),
        ("user.email", "test@example.invalid"),
        ("commit.gpgsign", "false"),
        ("core.editor", "true"),
    ] {
        git(root, &["config", name, value]);
    }
    dir
}
pub(super) fn harness(root: &Path) -> (CommitScreenState, Receiver<Job>) {
    let (tx, rx) = mpsc::sync_channel(32);
    let (_, replies) = mpsc::sync_channel(32);
    let mut state = CommitScreenState::default();
    state.root = Some(root.into());
    state.snapshot = Some(load(root).unwrap());
    state.collapsed = ["shelves".into(), "untracked".into()].into();
    state.worker = Some(CommitWorker {
        tx,
        rx: Arc::new(Mutex::new(replies)),
    });
    (state, rx)
}
fn deliver(s: &mut CommitScreenState, job: Job) -> Result<(), String> {
    let mutation = job.command.is_mutation();
    let commit = matches!(job.command, Command::RunCommitExt { .. });
    let result = execute(&job.worktree_root, job.command).map_err(|e| e.to_string());
    let status = result.as_ref().map(|_| ()).map_err(Clone::clone);
    s.accept_response(Response {
        generation: job.generation,
        mutation,
        commit,
        result,
    });
    status
}
fn drain(s: &mut CommitScreenState, rx: &Receiver<Job>) {
    while let Ok(job) = rx.try_recv() {
        deliver(s, job).unwrap();
    }
}
pub(super) fn focus(s: &mut CommitScreenState, category: u8, path: Option<&str>) {
    s.focus = CommitFocus::Tree;
    s.cursor = s
        .rows()
        .iter()
        .position(|r| r.category == category && path.is_none_or(|p| r.path.as_deref() == Some(p)))
        .unwrap();
}
pub(super) fn menu(s: &mut CommitScreenState, index: usize) {
    key(s, K::F(2), M::NONE);
    let indices = s.menu_indices();
    assert!(indices.contains(&index), "menu lacks {index}: {indices:?}");
    for _ in 0..indices.iter().position(|i| *i == index).unwrap() {
        key(s, K::Down, M::NONE);
    }
    key(s, K::Enter, M::NONE);
}
fn selector_key(s: &mut CommitScreenState, code: K, modifiers: M) {
    s.handle(
        &Event::Key(KeyEvent::new(code, modifiers)),
        true,
        UiLang::En,
    );
}
fn bytes(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn scan(root: &Path, dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for entry in fs::read_dir(dir).unwrap() {
            let p = entry.unwrap().path();
            let m = fs::symlink_metadata(&p).unwrap();
            let name = p.strip_prefix(root).unwrap().to_owned();
            if m.is_symlink() {
                out.insert(
                    name,
                    fs::read_link(&p)
                        .unwrap()
                        .as_os_str()
                        .as_encoded_bytes()
                        .to_vec(),
                );
            } else if m.is_dir() {
                out.insert(name, vec![]);
                scan(root, &p, out);
            } else {
                out.insert(name, fs::read(&p).unwrap());
            }
        }
    }
    let mut result = BTreeMap::new();
    scan(root, root, &mut result);
    result
}
pub(super) fn merge_repo() -> tempfile::TempDir {
    let dir = repo();
    let root = dir.path();
    let base = "start\none\ntwo\nthree\nfour\nfive\nsix\nseven\nend\n";
    fs::write(root.join("a.txt"), base).unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "base"]);
    git(root, &["checkout", "-qb", "topic"]);
    fs::write(root.join("a.txt"), base.replace("two\n", "theirs\n")).unwrap();
    git(root, &["commit", "-qam", "theirs"]);
    git(root, &["checkout", "-q", "main"]);
    fs::write(
        root.join("a.txt"),
        base.replace("two\n", "ours\n")
            .replace("seven\n", "ours only\n"),
    )
    .unwrap();
    git(root, &["commit", "-qam", "ours"]);
    let out = Process::new("git")
        .current_dir(root)
        .args(["merge", "topic"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    dir
}
fn check_danger(s: &CommitScreenState, title: &str, action: &str) {
    assert!(matches!(&s.overlay, Some(Overlay::DangerConfirm(c)) if !c.confirm_focused));
    let text = render(s, UiLang::En, 160, 38, "Ctrl+S");
    assert!(text.contains(&format!("DANGER ZONE · {title}")), "{text}");
    assert!(
        text.contains(&format!("[ Cancel ]    [ {action} ]")),
        "{text}"
    );
    assert!(render(s, UiLang::Ru, 160, 38, "Ctrl+S").contains("ОПАСНАЯ ЗОНА"));
}
#[test]
fn g3b_live_three_way_conflict_resolver_save_continue_and_abort_danger_confirm() {
    let dir = merge_repo();
    let root = dir.path();
    let (mut s, rx) = harness(root);
    for (lang, group, banner) in [
        (
            UiLang::En,
            "Conflicts (1)",
            "Merge in progress · 1 conflict · Enter: resolve · F2: continue / abort",
        ),
        (UiLang::Ru, "Конфликты (1)", "Слияние · 1 конфликт"),
    ] {
        let text = render(&s, lang, 160, 38, "Ctrl+S");
        assert!(text.contains(group) && text.contains(banner), "{text}");
        assert!(
            text.contains("U a.txt")
                && text.contains(lang.tr("both modified", "изменён с обеих сторон"))
        );
    }
    focus(&mut s, 8, Some("a.txt"));
    key(&mut s, K::Enter, M::NONE);
    let job = next(&rx);
    assert!(matches!(job.command, Command::LoadThreeWay { .. }));
    let before = bytes(root);
    deliver(&mut s, job).unwrap();
    assert_eq!(before, bytes(root));
    assert!(s.conflict_resolver_open());
    super::tests_w3a::check_resolver_overlay(&s);
    for (lang, labels) in [
        (UiLang::En, ["Ours", "Result", "Theirs"]),
        (UiLang::Ru, ["Наше", "Результат", "Их"]),
    ] {
        let text = render(&s, lang, 140, 38, "Ctrl+S");
        for label in labels {
            assert!(text.contains(label), "{text}");
        }
    }
    let text = render(&s, UiLang::En, 90, 28, "Ctrl+S");
    assert!(text.contains("Ours · main") && text.contains("s: show theirs"));
    key(&mut s, K::Char('s'), M::NONE);
    assert!(render(&s, UiLang::En, 90, 28, "Ctrl+S").contains("Theirs · topic"));
    key(&mut s, K::Char('A'), M::SHIFT);
    key(&mut s, K::Char('3'), M::NONE);
    selector_key(&mut s, K::Char('s'), M::CONTROL);
    assert!(s.notice.as_deref().unwrap().contains("inspection only") && rx.try_recv().is_err());
    key(&mut s, K::Char('s'), M::CONTROL);
    let save = next(&rx);
    let Command::SaveConflict { ref resolution, .. } = save.command else {
        panic!()
    };
    assert_eq!(
        resolution,
        &ConflictResolution::ResolvedBytes(
            b"start\none\nours\ntheirs\nthree\nfour\nfive\nsix\nours only\nend\n".to_vec()
        )
    );
    assert!(s.busy);
    deliver(&mut s, save).unwrap();
    assert!(!s.busy);
    assert!(git(root, &["ls-files", "-u"]).is_empty());
    assert!(git(root, &["diff", "--cached", "--name-only"]).contains("a.txt"));
    assert!(
        !fs::read_to_string(root.join("a.txt"))
            .unwrap()
            .contains("<<<<<<<")
    );
    drain(&mut s, &rx);
    let lease = vibe_wt::lease::acquire_mutation_lease_guard(
        &root.join(".git"),
        root,
        "test foreign mutation",
    )
    .unwrap();
    for operation in [Mutation::Continue, Mutation::Abort] {
        assert!(
            execute(
                root,
                Command::Mutate {
                    place: "wt0".into(),
                    operation
                }
            )
            .is_err()
        );
        assert!(root.join(".git/MERGE_HEAD").exists());
    }
    drop(lease);
    menu(&mut s, 5);
    deliver(&mut s, next(&rx)).unwrap();
    assert!(!root.join(".git/MERGE_HEAD").exists());

    let abort = merge_repo();
    let (mut s, rx) = harness(abort.path());
    menu(&mut s, 6);
    check_danger(&s, "Abort merge", "Abort merge");
    key(&mut s, K::Enter, M::NONE);
    assert!(s.overlay.is_none() && rx.try_recv().is_err());
    assert!(abort.path().join(".git/MERGE_HEAD").exists());
    menu(&mut s, 6);
    key(&mut s, K::Right, M::NONE);
    selector_key(&mut s, K::Enter, M::NONE);
    assert!(s.notice.as_deref().unwrap().contains("inspection only") && rx.try_recv().is_err());
    menu(&mut s, 6);
    key(&mut s, K::Right, M::NONE);
    key(&mut s, K::Enter, M::NONE);
    deliver(&mut s, next(&rx)).unwrap();
    assert!(!abort.path().join(".git/MERGE_HEAD").exists());
    #[cfg(unix)]
    special_conflict();
}

#[cfg(unix)]
fn special_conflict() {
    let dir = repo();
    let root = dir.path();
    let outside = tempfile::tempdir().unwrap();
    let protected = outside.path().join("protected");
    fs::write(&protected, "untouched").unwrap();
    let link = root.join("link");
    std::os::unix::fs::symlink("base-target", &link).unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "base"]);
    git(root, &["checkout", "-qb", "topic"]);
    fs::remove_file(&link).unwrap();
    std::os::unix::fs::symlink(&protected, &link).unwrap();
    git(root, &["commit", "-qam", "theirs"]);
    git(root, &["checkout", "-q", "main"]);
    fs::remove_file(&link).unwrap();
    std::os::unix::fs::symlink("ours-target", &link).unwrap();
    git(root, &["commit", "-qam", "ours"]);
    assert!(
        !Process::new("git")
            .current_dir(root)
            .args(["merge", "topic"])
            .output()
            .unwrap()
            .status
            .success()
    );
    let (mut s, rx) = harness(root);
    assert!(render(&s, UiLang::En, 140, 38, "Ctrl+S").contains("Conflicts (1)"));
    focus(&mut s, 8, Some("link"));
    key(&mut s, K::Enter, M::NONE);
    deliver(&mut s, next(&rx)).unwrap();
    assert!(s.conflict_resolver_open());
    assert!(render(&s, UiLang::En, 58, 24, "Ctrl+S").contains("Special conflict"));
    for (code, mods) in [
        (K::Enter, M::NONE),
        (K::Char('s'), M::CONTROL),
        (K::Char('3'), M::NONE),
        (K::Char('e'), M::NONE),
        (K::Char('A'), M::SHIFT),
    ] {
        key(&mut s, code, mods);
        assert!(s.conflict_resolver_open() && rx.try_recv().is_err());
    }
    key(&mut s, K::Char('b'), M::NONE);
    let job = next(&rx);
    assert!(matches!(
        job.command,
        Command::SaveConflict {
            resolution: ConflictResolution::AcceptTheirs,
            ..
        }
    ));
    deliver(&mut s, job).unwrap();
    assert_eq!(fs::read_link(&link).unwrap(), protected);
    assert_eq!(fs::read_to_string(protected).unwrap(), "untouched");
    assert!(git(root, &["ls-files", "-u"]).is_empty());
}

#[test]
fn g3b_selective_shelve_unshelve_and_git_stash_preview_drop_with_backup_and_zero_draw_io() {
    let dir = repo();
    let root = dir.path();
    let base = "one\ntwo\nthree\nfour\nfive\nsix\nseven\neight\n";
    fs::write(root.join("a.txt"), base).unwrap();
    fs::write(root.join("b.txt"), "base b\n").unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "base"]);
    fs::write(root.join("b.txt"), "legacy\n").unwrap();
    git(root, &["stash", "push", "-qm", "WIP legacy"]);
    let stash_oid = git(root, &["rev-parse", "refs/stash"]);
    let work = base.replace("two\n", "TWO\n").replace("five\n", "FIVE\n");
    fs::write(root.join("a.txt"), &work).unwrap();
    fs::write(root.join("b.txt"), "unrelated\n").unwrap();
    let before = bytes(root);
    let (mut s, rx) = harness(root);
    assert_eq!(before, bytes(root));
    assert!(
        !root.join(".git/vwt/shelves").exists() && !root.join(".git/vwt/shelves.lock").exists()
    );
    focus(&mut s, 0, Some("a.txt"));
    s.request_diff(false);
    drain(&mut s, &rx);
    assert_eq!(s.raw_hunks["a.txt"].len(), 2);
    s.focus = CommitFocus::Diff;
    key(&mut s, K::Char(']'), M::NONE);
    key(&mut s, K::Char(' '), M::NONE);
    selector_key(&mut s, K::Char('s'), M::ALT);
    assert!(s.notice.as_deref().unwrap().contains("inspection only") && rx.try_recv().is_err());
    super::tests_w3a::check_rollback(&mut s);
    key(&mut s, K::Char('s'), M::ALT);
    assert!(matches!(s.overlay, Some(Overlay::ShelveTitle(_))));
    for c in "Partial auth".chars() {
        key(&mut s, K::Char(c), M::NONE);
    }
    key(&mut s, K::Enter, M::NONE);
    let job = next(&rx);
    assert!(
        matches!(&job.command, Command::RunShelveSelected { title: Some(t), keep_local: false, .. } if t == "Partial auth")
    );
    deliver(&mut s, job).unwrap();
    drain(&mut s, &rx);
    assert!(
        !s.busy
            && s.selection
                .resolve_selected_paths(&s.all_paths())
                .is_empty()
    );
    assert_eq!(
        fs::read_to_string(root.join("a.txt")).unwrap(),
        base.replace("five\n", "FIVE\n")
    );
    assert_eq!(
        fs::read_to_string(root.join("b.txt")).unwrap(),
        "unrelated\n"
    );
    for lang in [UiLang::En, UiLang::Ru] {
        let text = render(&s, lang, 160, 38, "Ctrl+S");
        for expected in [
            lang.tr("Shelf (1)", "Полка (1)"),
            lang.tr("Partial auth (1 file)", "Partial auth (1 файл)"),
            "git stash (1)",
            "stash@{0}",
        ] {
            assert!(text.contains(expected), "{expected}: {text}");
        }
    }
    focus(&mut s, 6, None);
    s.request_diff(false);
    let stale = next(&rx);
    super::tests_w3a::check_saved_rows(&mut s);
    focus(&mut s, 10, None);
    s.request_diff(false);
    let stash = next(&rx);
    deliver(&mut s, stale).unwrap();
    assert!(s.shelf_preview_open().is_none());
    let before = bytes(root);
    deliver(&mut s, stash).unwrap();
    assert_eq!(s.shelf_preview_open(), Some("stash@{0}"));
    for lang in [UiLang::En, UiLang::Ru] {
        let text = render(&s, lang, 160, 38, "Ctrl+S");
        assert!(
            text.lines()
                .any(|row| row.contains("~legacy") && row.contains("~base b"))
                && text.contains(lang.tr("Stash · stash@{0}", "Стэш · stash@{0}")),
            "{text}"
        );
    }
    assert_eq!(before, bytes(root));
    focus(&mut s, 6, None);
    s.request_diff(false);
    let before = bytes(root);
    deliver(&mut s, next(&rx)).unwrap();
    assert_eq!(s.shelf_preview_open(), Some("Partial auth"));
    super::shelf_diff::tests::check_unified_preview(&mut s);
    for lang in [UiLang::En, UiLang::Ru] {
        let text = render(&s, lang, 160, 38, "Ctrl+S");
        assert!(
            text.lines()
                .any(|row| row.contains("TWO") && (row.contains('+') || row.contains('~'))),
            "{text}"
        );
    }
    assert_eq!(before, bytes(root));
    for index in [11, 12, 13] {
        s.overlay = Some(Overlay::Menu(index));
        selector_key(&mut s, K::Enter, M::NONE);
        assert!(s.notice.as_deref().unwrap().contains("inspection only") && rx.try_recv().is_err());
    }
    // Keep-copy restore permits independently exercising destructive shelf confirmation.
    menu(&mut s, 12);
    deliver(&mut s, next(&rx)).unwrap();
    drain(&mut s, &rx);
    assert_eq!(fs::read_to_string(root.join("a.txt")).unwrap(), work);
    assert_eq!(
        fs::read_to_string(root.join("b.txt")).unwrap(),
        "unrelated\n"
    );
    focus(&mut s, 6, None);
    menu(&mut s, 13);
    check_danger(&s, "Delete shelf", "Delete shelf");
    key(&mut s, K::Enter, M::NONE);
    drain(&mut s, &rx);
    assert_eq!(load(root).unwrap().shelves.len(), 1);
    menu(&mut s, 13);
    key(&mut s, K::Right, M::NONE);
    selector_key(&mut s, K::Enter, M::NONE);
    assert!(s.notice.as_deref().unwrap().contains("inspection only") && rx.try_recv().is_err());
    menu(&mut s, 13);
    key(&mut s, K::Right, M::NONE);
    key(&mut s, K::Enter, M::NONE);
    deliver(&mut s, next(&rx)).unwrap();
    drain(&mut s, &rx);
    assert!(load(root).unwrap().shelves.is_empty());
    focus(&mut s, 10, None);
    s.request_diff(false);
    drain(&mut s, &rx);
    for index in [14, 15, 16] {
        s.overlay = Some(Overlay::Menu(index));
        selector_key(&mut s, K::Enter, M::NONE);
        assert!(s.notice.as_deref().unwrap().contains("inspection only") && rx.try_recv().is_err());
    }
    menu(&mut s, 16);
    check_danger(&s, "Drop stash", "Drop stash");
    key(&mut s, K::Enter, M::NONE);
    assert!(rx.try_recv().is_err() && !git(root, &["stash", "list"]).is_empty());
    menu(&mut s, 16);
    key(&mut s, K::Right, M::NONE);
    selector_key(&mut s, K::Enter, M::NONE);
    assert!(s.notice.as_deref().unwrap().contains("inspection only") && rx.try_recv().is_err());
    menu(&mut s, 16);
    key(&mut s, K::Right, M::NONE);
    key(&mut s, K::Enter, M::NONE);
    let job = next(&rx);
    assert!(matches!(job.command, Command::RunStashDrop { index: 0 }));
    let Reply::StashResult(backup) = execute(root, job.command).unwrap() else {
        panic!()
    };
    assert!(git(root, &["stash", "list"]).is_empty());
    assert_eq!(git(root, &["rev-parse", &backup]), stash_oid);
    s.accept_response(Response {
        generation: job.generation,
        mutation: true,
        commit: false,
        result: Ok(Reply::StashResult(backup)),
    });
    drain(&mut s, &rx);
    assert!(render(&s, UiLang::En, 160, 38, "Ctrl+S").contains("      Shelf (0)"));
    for source in [
        include_str!("render.rs"),
        include_str!("modals.rs"),
        include_str!("conflict_resolver.rs"),
        include_str!("shelf_view.rs"),
        include_str!("shelf_diff.rs"),
    ] {
        for forbidden in ["std::fs", "std::process", "RepoContext"] {
            assert!(!source.contains(forbidden));
        }
    }
}
