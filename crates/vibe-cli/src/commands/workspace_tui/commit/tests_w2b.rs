use super::CommitScreenState;

#[test]
fn g2b_frozen_commit_w2b_amend_and_hunk_cursor_accessors_exist() {
    let state = CommitScreenState::default();
    assert!(!state.amend_enabled());
    assert!(state.amend_preview().is_none());
    assert!(state.hook_output_open().is_none());
}

use super::tests::{fixture, git, key, render};
use super::*;
use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyModifiers as M};
use std::fs;

pub(super) fn harness(root: &Path) -> (CommitScreenState, Receiver<Job>) {
    let mut state = CommitScreenState::default();
    state.load_sync_for_test(root);
    let (tx, rx) = mpsc::sync_channel(8);
    let (_, replies) = mpsc::sync_channel(8);
    state.worker = Some(CommitWorker {
        tx,
        rx: Arc::new(Mutex::new(replies)),
    });
    (state, rx)
}
#[track_caller]
pub(super) fn next(rx: &Receiver<Job>) -> Job {
    rx.recv_timeout(std::time::Duration::from_secs(2)).unwrap()
}
pub(super) fn deliver(state: &mut CommitScreenState, job: Job) -> Result<(), String> {
    let commit = matches!(job.command, Command::RunCommitExt { .. });
    let mutation = commit
        || matches!(
            job.command,
            Command::RunUndo { .. } | Command::RunRollback { .. } | Command::Mutate { .. }
        );
    let result = execute(&job.worktree_root, job.command).map_err(|e| e.to_string());
    let status = result.as_ref().map(|_| ()).map_err(Clone::clone);
    state.accept_response(Response {
        generation: job.generation,
        mutation,
        commit,
        result,
    });
    status
}
fn reply(state: &mut CommitScreenState, result: Reply) {
    state.accept_response(Response {
        generation: state.generation,
        mutation: false,
        commit: false,
        result: Ok(result),
    });
}
fn select(state: &mut CommitScreenState, path: &str, old: Option<&str>) {
    state.collapsed.clear();
    state.cursor = state
        .rows()
        .iter()
        .position(|r| r.path.as_deref() == Some(path))
        .unwrap();
    state.diff_path = Some(path.into());
    let result = execute(
        state.root.as_deref().unwrap(),
        Command::LoadDiffAndHunks {
            rel_path: path.into(),
            old_path: old.map(str::to_owned),
            reveal_secrets: false,
        },
    )
    .unwrap();
    reply(state, result);
}
fn diff_text(state: &CommitScreenState, width: u16) -> String {
    state
        .diff_rows(width, &Theme::default(), UiLang::En)
        .0
        .iter()
        .map(|l| {
            l.spans
                .iter()
                .map(|s| s.content.as_ref())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}
fn bytes(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn scan(root: &Path, p: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for e in fs::read_dir(p).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                out.insert(p.strip_prefix(root).unwrap().into(), vec![]);
                scan(root, &p, out);
            } else {
                out.insert(p.strip_prefix(root).unwrap().into(), fs::read(p).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    scan(root, root, &mut out);
    out
}
fn commit(root: &Path, text: &str) -> SelectiveCommitExtReport {
    fs::write(root.join("a.txt"), format!("{text}\n")).unwrap();
    let mut selection = SelectionSet::default();
    selection.select_all(&["a.txt".into()]);
    vibe_wt::git_client::commit_selected_changes_ext(
        root,
        &selection,
        &["a.txt".into()],
        &SelectiveCommitOptions::new(text),
    )
    .unwrap()
}

#[test]
fn g2b_raw_hunk_line_checkboxes_close_edits_rename_sbs_and_partial_commit() {
    let dir = fixture();
    let root = dir.path();
    let base = "one\ntwo\nthree\nfour\nfive\nsix\nseven\neight\n";
    fs::write(root.join("a.txt"), base).unwrap();
    fs::write(root.join("old.txt"), base).unwrap();
    git(root, &["add", "a.txt", "old.txt"]);
    git(root, &["commit", "-qm", "base"]);
    let work = base.replace("two\n", "TWO\n").replace("five\n", "FIVE\n");
    fs::write(root.join("a.txt"), &work).unwrap();
    git(root, &["mv", "old.txt", "renamed.txt"]);
    fs::write(root.join("renamed.txt"), base.replace("two\n", "SECOND\n")).unwrap();
    let (mut s, _) = harness(root);
    select(&mut s, "a.txt", None);
    assert_eq!(s.raw_hunks["a.txt"].len(), 2);
    assert_eq!(
        s.diff
            .as_ref()
            .unwrap()
            .hunks
            .iter()
            .filter(|h| h.header.starts_with("@@"))
            .count(),
        1
    );
    let initial = diff_text(&s, 100);
    assert!(initial.contains("[ ] ▸ @@ -2,1 +2,1 @@"));
    assert!(initial.contains("[ ] ▸ @@ -5,1 +5,1 @@"));
    s.focus = CommitFocus::Diff;
    key(&mut s, K::Char(' '), M::NONE);
    assert_eq!(
        s.selection
            .state_for_raw_hunks("a.txt", &s.raw_hunks["a.txt"]),
        CheckState::Partial
    );
    let tree = render(&s, UiLang::En, 160, 36, "Ctrl+S");
    assert!(
        tree.lines()
            .any(|l| l.contains("[-]") && l.contains("M a.txt")),
        "{tree}"
    );
    assert!(diff_text(&s, 100).contains("[ ] ▸ @@ -5,1 +5,1 @@"));
    key(&mut s, K::Right, M::NONE);
    key(&mut s, K::Down, M::NONE);
    key(&mut s, K::Char(' '), M::NONE);
    let text = diff_text(&s, 100);
    assert!(
        text.contains("[-] ▾ @@ -2,1 +2,1 @@") && text.contains("[ ] -two"),
        "{text}"
    );
    key(&mut s, K::Char('v'), M::NONE);
    assert!(
        diff_text(&s, 100)
            .lines()
            .any(|l| l.contains("[ ] -two") && l.contains("[x] +TWO") && l.contains('│'))
    );
    assert!(!diff_text(&s, 71).contains('│'));
    s.diff.as_mut().unwrap().truncated = true;
    assert!(diff_text(&s, 100).contains("Diff truncated"));
    let working = fs::read(root.join("a.txt")).unwrap();
    let Reply::CommittedExt(_) = execute(
        root,
        Command::RunCommitExt {
            selection: s.selection.clone(),
            known_paths: s.all_paths(),
            opts: SelectiveCommitOptions::new("partial"),
            expected_amend: None,
        },
    )
    .unwrap() else {
        panic!()
    };
    assert_eq!(
        git(root, &["show", "HEAD:a.txt"]),
        base.replace("two\n", "two\nTWO\n").trim()
    );
    assert_eq!(fs::read(root.join("a.txt")).unwrap(), working);
    select(&mut s, "renamed.txt", Some("old.txt"));
    assert_eq!(s.raw_hunks["renamed.txt"][0].old_start, 2);
    assert_eq!(s.raw_hunks["renamed.txt"][0].lines[0].raw_bytes, b"two\n");
    s.selection.select_all(&["renamed.txt".into()]);
    s.focus = CommitFocus::Diff;
    key(&mut s, K::Char(' '), M::NONE);
    assert!(
        s.selection
            .resolve_selected_paths(&["renamed.txt".into()])
            .is_empty()
    );
    select(&mut s, "new.txt", None);
    assert!(s.raw_hunks["new.txt"].is_empty());
    select(&mut s, ".env.local", None);
    assert!(s.raw_hunks[".env.local"].is_empty());
    assert!(s.diff.as_ref().unwrap().is_secret_masked);
}

#[test]
fn g2b_amend_alt_m_request_invalidation_danger_confirm_and_drift_refusal() {
    let dir = fixture();
    let root = dir.path();
    git(root, &["remote", "add", "origin", root.to_str().unwrap()]);
    git(root, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    family_child(root);
    let (mut s, rx) = harness(root);
    s.focus_message();
    key(&mut s, K::Char('m'), M::ALT);
    assert_eq!(s.amend_req_id, 1);
    let stale = next(&rx);
    key(&mut s, K::Char('m'), M::ALT);
    assert_eq!(s.amend_req_id, 2);
    deliver(&mut s, stale).unwrap();
    assert!(s.amend_preview().is_none());
    assert_eq!(s.message.text(), "");
    key(&mut s, K::Char('m'), M::ALT);
    deliver(&mut s, next(&rx)).unwrap();
    assert!(s.amend_enabled());
    assert!(s.message.text().contains("initial"));
    assert!(render(&s, UiLang::En, 160, 36, "Ctrl+S").contains("[x] Amend"));
    s.message = Default::default();
    s.message.set_lines(vec!["amended message".into()]);
    let original = git(root, &["rev-parse", "HEAD"]);
    key(&mut s, K::Char('s'), M::CONTROL);
    assert!(matches!(s.overlay, Some(Overlay::DangerConfirm(_))));
    let modal = render(&s, UiLang::En, 160, 36, "Ctrl+S");
    assert!(
        modal.contains("origin/main") && modal.contains("Branch child"),
        "{modal}"
    );
    assert_eq!(git(root, &["rev-parse", "HEAD"]), original);
    key(&mut s, K::Enter, M::NONE);
    assert!(s.overlay.is_none() && rx.try_recv().is_err());
    assert_eq!(git(root, &["rev-parse", "HEAD"]), original);
    key(&mut s, K::Char('s'), M::CONTROL);
    git(root, &["commit", "--allow-empty", "-qm", "external drift"]);
    let drifted = git(root, &["rev-parse", "HEAD"]);
    key(&mut s, K::Right, M::NONE);
    key(&mut s, K::Enter, M::NONE);
    assert!(
        deliver(&mut s, next(&rx))
            .unwrap_err()
            .contains("amend preview drifted")
    );
    assert_eq!(git(root, &["rev-parse", "HEAD"]), drifted);
    assert_eq!(s.message.text(), "amended message");
    assert!(s.amend_preview().is_none());
    deliver(&mut s, next(&rx)).unwrap();
    key(&mut s, K::Char('s'), M::CONTROL);
    key(&mut s, K::Right, M::NONE);
    key(&mut s, K::Enter, M::NONE);
    deliver(&mut s, next(&rx)).unwrap();
    assert_eq!(git(root, &["log", "-1", "--format=%s"]), "amended message");
    assert!(!s.amend_enabled());
    assert_eq!(s.message.text(), "");
}

#[test]
fn g2b_hook_failure_opens_multiline_hook_output_modal_and_preserves_selection_and_message() {
    let dir = fixture();
    let root = dir.path();
    let hook = root.join(".git/hooks/pre-commit");
    fs::write(
        &hook,
        "#!/bin/sh\nprintf 'LINE1_FAIL\\nLINE2_LINT_TOKEN\\n' >&2\nexit 1\n",
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let (mut s, rx) = harness(root);
    s.selection.select_all(&["a.txt".into()]);
    s.message.set_lines(vec!["feat: test hook".into()]);
    key(&mut s, K::Char('s'), M::CONTROL);
    assert!(
        deliver(&mut s, next(&rx))
            .unwrap_err()
            .contains("commit hook failed")
    );
    assert!(
        s.hook_output_open()
            .unwrap()
            .contains("LINE1_FAIL\nLINE2_LINT_TOKEN")
    );
    assert_eq!(s.message.text(), "feat: test hook");
    assert!(s.selection.is_selected("a.txt"));
    let text = render(&s, UiLang::En, 160, 36, "Ctrl+S");
    assert!(
        text.lines()
            .any(|l| l.contains("LINE1_FAIL") && !l.contains("LINE2_LINT_TOKEN"))
    );
    assert!(
        text.lines()
            .any(|l| l.contains("LINE2_LINT_TOKEN") && !l.contains("LINE1_FAIL"))
    );
    key(&mut s, K::Down, M::NONE);
    key(&mut s, K::Up, M::NONE);
    key(&mut s, K::Esc, M::NONE);
    assert!(s.hook_output_open().is_none());
}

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
    for source in [include_str!("render.rs"), include_str!("diff_render.rs")] {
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

pub(super) fn family_child(p: &Path) {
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
    key(&mut s, K::Char(' '), M::NONE);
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
        "a.txt (1 of 2 hunks)",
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
    assert_eq!(report.partial_paths, ["a.txt"]);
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
    assert_eq!(
        fs::read(root.join("a.txt")).unwrap(),
        base.replace("five\n", "FIVE\n").as_bytes()
    );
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
