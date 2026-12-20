#![deny(unsafe_code)]
use super::*;
fn preview_undo(s: &mut CommitScreenState, rx: &Receiver<Job>, root: &Path, op_id: &str) {
    s.focus = CommitFocus::Tree;
    let before = bytes(root);
    key(s, K::Char('z'), M::CONTROL);
    let job = next(rx);
    assert!(matches!(job.command, Command::PreviewUndo { .. }));
    deliver(s, job).unwrap();
    assert_eq!(before, bytes(root));
    let Some(Overlay::DangerConfirm(c)) = &s.overlay else {
        panic!()
    };
    let ConfirmAction::Undo { op_id: actual, .. } = &c.action else {
        panic!()
    };
    assert_eq!(actual, op_id);
}
fn confirmed_undo(
    s: &mut CommitScreenState,
    rx: &Receiver<Job>,
    op_id: &str,
) -> Result<(), String> {
    key(s, K::Right, M::NONE);
    key(s, K::Enter, M::NONE);
    let job = next(rx);
    let Command::RunUndo { op_id: actual } = &job.command else {
        panic!()
    };
    assert_eq!(actual, op_id);
    deliver(s, job)
}
#[test]
fn g2b_ctrl_z_op_id_bound_undo_refuses_new_entry_drift_and_zero_draw_io() {
    let dir = fixture();
    let root = dir.path();
    git(root, &["reset", "-q", "HEAD", "--", "a.txt"]);
    let op1 = commit(root, "one");
    let (mut s, rx) = harness(root);
    preview_undo(&mut s, &rx, root, op1.op_id.as_deref().unwrap());
    let before = bytes(root);
    key(&mut s, K::Enter, M::NONE);
    assert_eq!(before, bytes(root));
    preview_undo(&mut s, &rx, root, op1.op_id.as_deref().unwrap());
    let op2 = commit(root, "two");
    assert!(
        confirmed_undo(&mut s, &rx, op1.op_id.as_deref().unwrap())
            .unwrap_err()
            .contains("HEAD drifted")
    );
    assert_eq!(
        git(root, &["rev-parse", "HEAD"]),
        op2.commit_oid.as_deref().unwrap()
    );
    preview_undo(&mut s, &rx, root, op2.op_id.as_deref().unwrap());
    confirmed_undo(&mut s, &rx, op2.op_id.as_deref().unwrap()).unwrap();
    assert_eq!(
        git(root, &["rev-parse", "HEAD"]),
        op1.commit_oid.as_deref().unwrap()
    );
    assert_eq!(fs::read(root.join("a.txt")).unwrap(), b"two\n");
    deliver(&mut s, next(&rx)).unwrap();
    while let Ok(job) = rx.try_recv() {
        deliver(&mut s, job).unwrap();
    }
    let other = tempfile::tempdir().unwrap();
    git(
        root,
        &[
            "worktree",
            "add",
            "-qb",
            "other",
            other.path().to_str().unwrap(),
        ],
    );
    preview_undo(&mut s, &rx, root, op1.op_id.as_deref().unwrap());
    let other_op = commit(other.path(), "other change");
    let other_bytes = fs::read(other.path().join("a.txt")).unwrap();
    confirmed_undo(&mut s, &rx, op1.op_id.as_deref().unwrap()).unwrap();
    assert_eq!(
        git(root, &["rev-parse", "HEAD"]),
        op1.previous_head_oid.as_deref().unwrap()
    );
    assert_eq!(
        git(other.path(), &["rev-parse", "HEAD"]),
        other_op.commit_oid.as_deref().unwrap()
    );
    assert_eq!(fs::read(other.path().join("a.txt")).unwrap(), other_bytes);
    let listing = vibe_wt::run_undo(
        root,
        &vibe_wt::WtEnv::empty(),
        &vibe_wt::UndoOptions {
            op_id: None,
            list: true,
            dry_run: true,
        },
    )
    .unwrap();
    assert!(
        listing
            .entries
            .iter()
            .find(|e| Some(&e.op_id) == other_op.op_id.as_ref())
            .unwrap()
            .undone_at_ms
            .is_none()
    );
    deliver(&mut s, next(&rx)).unwrap();
    while let Ok(job) = rx.try_recv() {
        deliver(&mut s, job).unwrap();
    }
    for source in [
        include_str!("../render.rs"),
        include_str!("../render/left.rs"),
        include_str!("../diff_render.rs"),
    ] {
        for forbidden in ["std::fs", "std::process", "RepoContext"] {
            assert!(!source.contains(forbidden));
        }
    }
    select(&mut s, "a.txt", None);
    s.focus = CommitFocus::Diff;
    key(&mut s, K::Right, M::NONE);
    let before = render(&s, UiLang::En, 160, 36, "Ctrl+S");
    fs::remove_dir_all(root).unwrap();
    assert_eq!(before, render(&s, UiLang::En, 160, 36, "Ctrl+S"));
}

pub(in super::super) fn family_child(p: &Path) {
    use vibe_wt::family::{BranchHome, BranchRecord, FamilyStore, ForkConfidence};
    let c = p.join(".git");
    let mut doc = FamilyStore::new(&c).read().unwrap();
    doc.revision = 1;
    for (name, parent) in [("main", None), ("child", Some("refs/heads/main"))] {
        let full_ref = format!("refs/heads/{name}");
        doc.branches.insert(
            full_ref.clone(),
            BranchRecord {
                full_ref,
                name: name.into(),
                last_tip: Some(git(p, &["rev-parse", "HEAD"])),
                logical_parent: parent.map(str::to_owned),
                merge_target: None,
                fork_frontier: vec![git(p, &["rev-parse", "HEAD"])],
                fork_confidence: ForkConfidence::Recorded,
                home: BranchHome::Shelved,
                shelf_id: None,
                remote_cache: None,
                updated_at_ms: 0,
            },
        );
    }
    fs::create_dir_all(c.join("vwt")).unwrap();
    fs::write(c.join("vwt/family.json"), serde_json::to_vec(&doc).unwrap()).unwrap();
    git(p, &["branch", "child"]);
}

#[test]
fn g2c_f8_reversible_rollback_via_danger_confirm_and_ctrl_z_undo_roundtrip() {
    use ratatui_crossterm::crossterm::event::{Event, KeyEvent};
    let dir = fixture();
    let root = dir.path();
    let base = "one\ntwo\nthree\nfour\nfive\nsix\nseven\neight\n";
    fs::write(root.join("a.txt"), base).unwrap();
    git(root, &["add", "a.txt"]);
    git(root, &["commit", "-qm", "rollback base"]);
    let work = base.replace("two\n", "TWO\n").replace("five\n", "FIVE\n");
    fs::write(root.join("a.txt"), &work).unwrap();
    let (mut s, rx) = harness(root);
    select(&mut s, "a.txt", None);
    assert_eq!(s.raw_hunks["a.txt"].len(), 2);
    s.focus = CommitFocus::Diff;
    key(&mut s, K::Char(']'), M::NONE);
    key(&mut s, K::Char(' '), M::NONE);
    let save = next(&rx);
    assert!(matches!(save.command, Command::SaveMarks(_)));
    deliver(&mut s, save).unwrap();
    let before = bytes(root);
    s.handle(
        &Event::Key(KeyEvent::new(K::F(8), M::NONE)),
        true,
        UiLang::En,
    );
    assert!(s.notice.as_deref().unwrap().contains("inspection only"));
    assert!(s.overlay.is_none() && rx.try_recv().is_err());
    assert_eq!(before, bytes(root));
    key(&mut s, K::F(8), M::NONE);
    assert!(matches!(s.overlay, Some(Overlay::DangerConfirm(_))));
    let modal = render(&s, UiLang::En, 160, 36, "Ctrl+S");
    for text in [
        "a.txt",
        "Roll back 1 file?",
        "Ctrl+Z · Undo last worktree operation",
        "[ Roll back ]",
    ] {
        assert!(modal.contains(text), "{modal}");
    }
    assert!(
        render(&s, UiLang::Ru, 160, 36, "Ctrl+S").contains("Ctrl+Z · Отменить последнюю операцию")
    );
    key(&mut s, K::Enter, M::NONE);
    assert!(s.overlay.is_none() && rx.try_recv().is_err());
    assert_eq!(before, bytes(root));
    key(&mut s, K::F(8), M::NONE);
    key(&mut s, K::Right, M::NONE);
    key(&mut s, K::Enter, M::NONE);
    assert!(s.busy);
    let job = next(&rx);
    assert!(matches!(job.command, Command::RunRollback { .. }));
    let Reply::RolledBack(report) = execute(root, job.command).unwrap() else {
        panic!()
    };
    let op_id = report.op_id.clone().unwrap();
    assert!(report.partial_paths.is_empty());
    s.accept_response(Response {
        generation: job.generation,
        mutation: true,
        commit: false,
        result: Ok(Reply::RolledBack(report)),
    });
    assert!(!s.busy);
    assert!(
        s.selection
            .resolve_selected_paths(&s.all_paths())
            .is_empty()
    );
    assert!(
        s.notice
            .as_deref()
            .unwrap()
            .contains("Undo: Ctrl+Z / vwt undo")
    );
    assert_eq!(fs::read(root.join("a.txt")).unwrap(), base.as_bytes());
    let reload = next(&rx);
    assert!(matches!(reload.command, Command::LoadSnapshot));
    deliver(&mut s, reload).unwrap();
    while let Ok(job) = rx.try_recv() {
        deliver(&mut s, job).unwrap();
    }
    preview_undo(&mut s, &rx, root, &op_id);
    confirmed_undo(&mut s, &rx, &op_id).unwrap();
    assert_eq!(fs::read(root.join("a.txt")).unwrap(), work.as_bytes());
}

#[test]
fn g2c_f8_focus_fallback_and_confirmation_guards() {
    let dir = fixture();
    let (mut s, rx) = harness(dir.path());
    select(&mut s, "a.txt", None);
    let before = bytes(dir.path());
    s.focus = CommitFocus::Message;
    key(&mut s, K::F(8), M::NONE);
    assert!(s.overlay.is_none());
    s.focus = CommitFocus::Buttons;
    key(&mut s, K::F(8), M::NONE);
    assert!(s.notice.as_deref().unwrap().contains("Select changes"));
    for guard in 0..4 {
        s.focus = CommitFocus::Tree;
        key(&mut s, K::F(8), M::NONE);
        let Some(Overlay::DangerConfirm(mut c)) = s.overlay.take() else {
            panic!()
        };
        let DangerAction::Rollback {
            selection,
            known_paths,
        } = &c.action
        else {
            panic!()
        };
        assert_eq!(selection.resolve_selected_paths(known_paths), ["a.txt"]);
        match guard {
            0 => c.generation = c.generation.wrapping_add(1),
            1 => c.root = dir.path().join("other"),
            2 => s.busy = true,
            _ => {}
        }
        s.confirm(c, guard == 3, UiLang::En);
        assert!(rx.try_recv().is_err());
        s.busy = false;
    }
    assert_eq!(before, bytes(dir.path()));
}
