#![deny(unsafe_code)]
use super::*;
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
    let save = next(&rx);
    assert!(matches!(save.command, Command::SaveMarks(_)));
    deliver(&mut s, save).unwrap();
    selector_key(&mut s, K::Char('s'), M::ALT);
    assert!(s.notice.as_deref().unwrap().contains("inspection only") && rx.try_recv().is_err());
    super::super::tests_w3a::check_rollback(&mut s);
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
    super::super::tests_w3a::check_saved_rows(&mut s);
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
    super::super::shelf_diff::tests::check_unified_preview(&mut s);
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
        include_str!("../render.rs"),
        include_str!("../render/left.rs"),
        include_str!("../modals.rs"),
        include_str!("../conflict_resolver.rs"),
        include_str!("../shelf_view.rs"),
        include_str!("../shelf_diff.rs"),
    ] {
        for forbidden in ["std::fs", "std::process", "RepoContext"] {
            assert!(!source.contains(forbidden));
        }
    }
}
