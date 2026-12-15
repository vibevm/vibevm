specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::exec::{execute_copy, execute_move, open_modal_for_branch, open_modal_for_place};
use super::{
    SubtreeCopyModalRequest, SubtreeModalKind, SubtreeModalState, SubtreeMoveModalRequest,
};
use std::path::Path;
#[test]
fn p5b2_step0_subtree_wiring_exports_compile() {
    let _op: fn(&Path, &str, SubtreeModalKind) -> Result<SubtreeModalState, String> =
        open_modal_for_place;
    let _ob: fn(&Path, &str, SubtreeModalKind) -> Result<SubtreeModalState, String> =
        open_modal_for_branch;
    let _ec: fn(&Path, &str, &SubtreeCopyModalRequest) -> Result<String, String> = execute_copy;
    let _em: fn(&Path, &str, &SubtreeMoveModalRequest) -> Result<String, String> = execute_move;
}
use super::{SubtreeModalAction, SubtreeModalStrategy};
use crate::commands::workspace_tui::{
    Purpose, Screen, WorkspaceApp,
    branches::{BranchActionOutcome, BranchOverlay, BranchesState},
    shell,
};
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{
    Event, KeyCode as K, KeyEvent, KeyEventKind, KeyModifiers as M,
};
use std::{
    collections::BTreeMap,
    fs,
    path::PathBuf,
    process::Command,
    time::{Duration, Instant},
};
use vibe_wt::family::{FamilyStore, ForkConfidence};

fn git(path: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(path)
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().into()
}
struct Fixture {
    _dir: tempfile::TempDir,
    root: PathBuf,
    child: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("repo");
        fs::create_dir(&root).unwrap();
        git(&root, &["init", "-qb", "main"]);
        for (key, value) in [
            ("user.name", "Tester"),
            ("user.email", "test@example.invalid"),
            ("commit.gpgsign", "false"),
        ] {
            git(&root, &["config", key, value]);
        }
        fs::write(root.join("base"), "base\n").unwrap();
        git(&root, &["add", "."]);
        git(&root, &["commit", "-qm", "base"]);
        let store = FamilyStore::new(&root.join(".git"));
        let mut parent_id = "wt0".to_owned();
        let mut child = PathBuf::new();
        for (name, parent, filename) in [
            ("feat/parent", "main", "parent"),
            ("feat/child", "feat/parent", "child"),
        ] {
            vibe_wt::run_branch_create(
                &root,
                &vibe_wt::WtEnv::empty(),
                name,
                Some(parent),
                None,
                false,
            )
            .unwrap();
            child = dir.path().join(filename);
            git(&root, &["worktree", "add", child.to_str().unwrap(), name]);
            let doc = vibe_wt::family::register_added_worktree(&store, &child).unwrap();
            let id = doc
                .places
                .values()
                .find(|p| Path::new(&p.path) == child)
                .unwrap()
                .id
                .clone();
            vibe_wt::family::reparent_node(&store, &id, &parent_id).unwrap();
            parent_id = id;
            fs::write(child.join(filename), filename).unwrap();
            git(&child, &["add", "."]);
            git(&child, &["commit", "-qm", filename]);
            if name == "feat/parent" {
                fs::write(child.join(filename), "parent second commit").unwrap();
                git(&child, &["commit", "-qam", "parent second"]);
            }
        }
        vibe_wt::family::reconcile(&store).unwrap();
        Self {
            _dir: dir,
            root,
            child,
        }
    }
    fn app(&self) -> WorkspaceApp {
        let mut app = WorkspaceApp::new(Screen::Worktrees, None, self.root.clone(), None, true);
        assert!(app.refresh_worktrees(Some((self.root.join(".git"), self.child.clone()))));
        settle(&mut app);
        app
    }
    fn branches(&self) -> BranchesState {
        let mut state = BranchesState::new(self.root.clone());
        assert!(state.refresh_from_repo(&self.root));
        state.selected_ref = Some("refs/heads/feat/child".into());
        state
    }
    fn store(&self) -> FamilyStore {
        FamilyStore::new(&self.root.join(".git"))
    }
}
fn settle(app: &mut WorkspaceApp) {
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        app.probe_tick();
        if app.worktrees.pending_focus().is_none() && app.worktrees.checkouts().count() == 3 {
            break;
        }
        assert!(Instant::now() < end, "inventory did not settle");
        std::thread::sleep(Duration::from_millis(5));
    }
}
fn snapshot(root: &Path) -> BTreeMap<PathBuf, (u64, Vec<u8>)> {
    fn visit(root: &Path, path: &Path, out: &mut BTreeMap<PathBuf, (u64, Vec<u8>)>) {
        for entry in fs::read_dir(path).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                visit(root, &path, out);
            } else {
                out.insert(
                    path.strip_prefix(root).unwrap().into(),
                    (fs::metadata(&path).unwrap().len(), fs::read(&path).unwrap()),
                );
            }
        }
    }
    let mut out = BTreeMap::new();
    visit(root, root, &mut out);
    out
}
fn key(code: K) -> KeyEvent {
    KeyEvent::new(
        code,
        if code == K::Char('M') {
            M::SHIFT
        } else {
            M::NONE
        },
    )
}
fn press(app: &mut WorkspaceApp, code: K) {
    let _ = shell::handle(&Event::Key(key(code)), app).unwrap();
}
fn branch_modal(state: &BranchesState) -> &SubtreeModalState {
    let Some(BranchOverlay::Subtree { modal, .. }) = &state.overlay else {
        panic!("missing subtree overlay");
    };
    modal
}
#[test]
fn p5b2_worktrees_f5_copy_and_f6_move_zero_write_open_and_real_git_execution() {
    let f = Fixture::new();
    let mut app = f.app();
    let before = snapshot(&f.root.join(".git"));
    for (code, kind) in [
        (K::F(5), SubtreeModalKind::Copy),
        (K::F(6), SubtreeModalKind::Move),
    ] {
        press(&mut app, code);
        let (_, _, modal) = app
            .worktrees
            .subtree_modal
            .as_ref()
            .expect("missing worktree subtree modal");
        assert_eq!(modal.kind, kind);
        assert!(modal.by_place);
        assert_eq!(modal.destinations.first().map(String::as_str), Some("main"));
        assert_eq!(
            (modal.place_count, modal.branch_count, modal.commit_count),
            (1, 1, 1)
        );
        assert_eq!(snapshot(&f.root.join(".git")), before);
        let area = Rect::new(0, 0, 120, 35);
        let mut buf = Buffer::empty(area);
        app.draw_lifecycle(area, &mut buf);
        assert!(
            buf.content
                .iter()
                .map(|c| c.symbol())
                .collect::<String>()
                .contains("subtree")
        );
        for event in [
            Event::Resize(90, 30),
            Event::Paste("ignored".into()),
            Event::Key(KeyEvent {
                kind: KeyEventKind::Release,
                ..key(K::Enter)
            }),
            Event::Key(KeyEvent {
                kind: KeyEventKind::Repeat,
                ..key(K::Enter)
            }),
        ] {
            assert!(app.lifecycle_event(&event).is_some());
            assert!(app.worktrees.subtree_modal.is_some());
        }
        // Direct slot dispatch must also honor the modal instead of tab-switching.
        app.slot_key(key(K::Tab));
        assert!(app.worktrees.subtree_modal.is_some());
        press(&mut app, K::Esc);
        assert!(app.worktrees.subtree_modal.is_none());
        assert_eq!(snapshot(&f.root.join(".git")), before);
    }
    press(&mut app, K::F(5));
    press(&mut app, K::Enter);
    assert!(app.worktrees.subtree_modal.is_none());
    assert_eq!(
        git(&f.root, &["rev-parse", "feat/child-copy"]),
        git(&f.root, &["rev-parse", "feat/child"])
    );
    settle(&mut app);
    assert_eq!(app.worktrees.common_dir(), Some(&f.root.join(".git")));
    assert_eq!(app.worktrees.checkouts().count(), 3);
    let old_tip = git(&f.child, &["rev-parse", "HEAD"]);
    let old_tree = git(&f.child, &["rev-parse", "HEAD^{tree}"]);
    press(&mut app, K::F(6));
    press(&mut app, K::Char('2'));
    assert_eq!(
        app.worktrees.subtree_modal.as_ref().unwrap().2.strategy,
        SubtreeModalStrategy::Accumulate
    );
    press(&mut app, K::Enter);
    assert!(app.worktrees.subtree_modal.is_none());
    let doc = f.store().read().unwrap();
    assert_eq!(
        doc.branches["refs/heads/feat/child"]
            .logical_parent
            .as_deref(),
        Some("refs/heads/main")
    );
    assert_ne!(git(&f.child, &["rev-parse", "HEAD"]), old_tip);
    assert_eq!(git(&f.child, &["rev-parse", "HEAD^{tree}"]), old_tree);
    assert_eq!(
        git(&f.child, &["merge-base", "HEAD", "main"]),
        git(&f.root, &["rev-parse", "main"])
    );
    settle(&mut app);
    app.purpose = Purpose::SelectWorktree {
        originating_common: f.root.join(".git"),
        selected: None,
    };
    let before = snapshot(&f.root.join(".git"));
    for code in [K::F(5), K::F(6)] {
        press(&mut app, code);
        assert!(app.worktrees.subtree_modal.is_none());
        assert_eq!(snapshot(&f.root.join(".git")), before);
    }
}
#[test]
fn p5b2_branches_f5_copy_shift_m_move_selector_guards_unknown_provenance_and_lease_block() {
    let f = Fixture::new();
    let mut state = f.branches();
    let before = snapshot(&f.root.join(".git"));
    assert_eq!(
        state.handle_key(key(K::F(5)), false),
        BranchActionOutcome::Handled
    );
    assert!(!branch_modal(&state).by_place);
    assert_eq!(snapshot(&f.root.join(".git")), before);
    assert_eq!(
        state.handle_key(key(K::Enter), false),
        BranchActionOutcome::RefreshAll
    );
    assert_eq!(
        git(&f.root, &["rev-parse", "feat/child-copy"]),
        git(&f.root, &["rev-parse", "feat/child"])
    );
    assert!(
        state
            .inventory
            .as_ref()
            .unwrap()
            .nodes
            .iter()
            .any(|n| n.name == "feat/child-copy")
    );
    let lease = vibe_wt::lease::acquire_agent_lease(
        &f.root.join(".git"),
        &f.child,
        Some("feat/child"),
        "fixture",
    )
    .unwrap();
    let before = snapshot(&f.root.join(".git"));
    state.handle_key(key(K::Char('M')), false);
    assert!(
        branch_modal(&state)
            .blocked_reason
            .as_deref()
            .unwrap()
            .starts_with("Leased place: ")
    );
    state.handle_key(key(K::Enter), false);
    assert!(state.overlay.is_some());
    assert_eq!(snapshot(&f.root.join(".git")), before);
    state.handle_key(key(K::Esc), false);
    lease.release();
    state.handle_key(key(K::Char('M')), false);
    assert!(branch_modal(&state).blocked_reason.is_none());
    assert_eq!(
        state.handle_key(key(K::Enter), false),
        BranchActionOutcome::RefreshAll
    );
    assert_eq!(
        f.store().read().unwrap().branches["refs/heads/feat/child"]
            .logical_parent
            .as_deref(),
        Some("refs/heads/main")
    );
    assert_eq!(
        git(&f.child, &["rev-parse", "HEAD"]),
        git(&f.root, &["rev-parse", "feat/child-copy"])
    );
    let before = snapshot(&f.root.join(".git"));
    for code in [K::F(5), K::Char('M')] {
        assert_eq!(
            state.handle_key(key(code), true),
            BranchActionOutcome::Notice("Selection mode: inspection only".into())
        );
        assert!(state.overlay.is_none());
        state.handle_key(key(code), false);
        assert!(state.overlay.is_some());
        assert_eq!(
            state.handle_key(key(K::Enter), true),
            BranchActionOutcome::Notice("Selection mode: inspection only".into())
        );
        assert!(state.overlay.is_none());
        assert_eq!(snapshot(&f.root.join(".git")), before);
    }
    state.handle_key(key(K::F(6)), false);
    assert!(matches!(
        state.overlay,
        Some(BranchOverlay::SwitchInPlace { .. })
    ));
    state.handle_key(key(K::Esc), false);
    git(&f.root, &["branch", "unknown", "main"]);
    let doc = vibe_wt::family::overlay_live_inventory(&f.store()).unwrap();
    assert_eq!(
        doc.branches["refs/heads/unknown"].fork_confidence,
        ForkConfidence::Unknown
    );
    assert!(doc.branches["refs/heads/unknown"].fork_frontier.is_empty());
    let before = snapshot(&f.root.join(".git"));
    let mut modal = open_modal_for_branch(&f.root, "unknown", SubtreeModalKind::Move).unwrap();
    let reason = modal.blocked_reason.as_deref().unwrap();
    assert!(
        reason.contains("provenance empty fork frontier"),
        "{reason}"
    );
    assert_eq!(
        (modal.place_count, modal.branch_count, modal.commit_count),
        (0, 1, 0)
    );
    assert_eq!(
        modal.handle_key(key(K::Enter)),
        SubtreeModalAction::Continue
    );
    assert_eq!(modal.handle_key(key(K::Esc)), SubtreeModalAction::Cancelled);
    assert_eq!(snapshot(&f.root.join(".git")), before);
}
#[test]
fn destinations_exclude_closure_and_residents_and_own_requests_replay() {
    let f = Fixture::new();
    vibe_wt::run_branch_create(
        &f.root,
        &vibe_wt::WtEnv::empty(),
        "resident",
        Some("main"),
        None,
        false,
    )
    .unwrap();
    for target in ["resident", "feat/child"] {
        vibe_wt::run_switch_in_place(
            &f.child,
            &vibe_wt::WtEnv::empty(),
            &vibe_wt::InPlaceSwitchOptions {
                target: target.into(),
                in_place: None,
                create: false,
                base: None,
                execute: vec![],
                no_cd: true,
                yes: false,
                is_tty: false,
            },
        )
        .unwrap();
    }
    let doc = f.store().read().unwrap();
    assert!(matches!(
        doc.branches["refs/heads/resident"].home,
        vibe_wt::family::BranchHome::Deferred { .. }
    ));
    let before = snapshot(&f.root.join(".git"));
    let mut modal = open_modal_for_branch(&f.root, "feat/child", SubtreeModalKind::Copy).unwrap();
    assert_eq!(modal.destinations, vec!["main", "feat/parent"]);
    let SubtreeModalAction::ConfirmCopy(mut req) = modal.handle_key(key(K::Enter)) else {
        panic!("copy blocked");
    };
    req.strategy = SubtreeModalStrategy::OwnWork;
    assert_eq!(snapshot(&f.root.join(".git")), before);
    assert!(
        execute_copy(&f.root, "feat/child", &req)
            .unwrap()
            .contains("Copied")
    );
    assert_eq!(
        git(&f.root, &["rev-parse", "feat/child-copy^"]),
        git(&f.root, &["rev-parse", "main"])
    );
    assert_eq!(
        git(&f.root, &["ls-tree", "--name-only", "feat/child-copy"]),
        "base\nchild"
    );
    let mut modal = open_modal_for_branch(&f.root, "feat/parent", SubtreeModalKind::Move).unwrap();
    assert_eq!(modal.destinations, vec!["main", "feat/child-copy"]);
    assert_eq!((modal.place_count, modal.branch_count), (2, 2));
    let SubtreeModalAction::ConfirmMove(mut req) = modal.handle_key(key(K::Enter)) else {
        panic!("move blocked");
    };
    req.strategy = SubtreeModalStrategy::OwnWork;
    assert!(
        execute_move(&f.root, "feat/parent", &req)
            .unwrap()
            .contains("Moved")
    );
    assert_eq!(
        git(&f.root, &["rev-parse", "feat/parent~2"]),
        git(&f.root, &["rev-parse", "main"])
    );
}
#[test]
fn live_selection_names_and_execution_status_agree_on_branch_counts() {
    for (source, names, count) in [
        ("feat/child", vec!["feat/child"], "1 branch"),
        (
            "feat/parent",
            vec!["feat/parent", "feat/child"],
            "2 branches",
        ),
    ] {
        let f = Fixture::new();
        let mut modal = open_modal_for_branch(&f.root, source, SubtreeModalKind::Copy).unwrap();
        assert_eq!(modal.sample_branch_names, names);
        let SubtreeModalAction::ConfirmCopy(req) = modal.handle_key(key(K::Enter)) else {
            panic!("copy blocked");
        };
        assert_eq!(
            execute_copy(&f.root, source, &req).unwrap(),
            format!("Copied {source} ({count}) into main")
        );
        let mut modal = open_modal_for_branch(&f.root, source, SubtreeModalKind::Move).unwrap();
        let SubtreeModalAction::ConfirmMove(req) = modal.handle_key(key(K::Enter)) else {
            panic!("move blocked");
        };
        assert_eq!(
            execute_move(&f.root, source, &req).unwrap(),
            format!("Moved {source} ({count}) onto main")
        );
    }
}
#[test]
fn own_move_and_as_is_catch_up_replay_onto_target() {
    for (strategy, catch_up) in [
        (SubtreeModalStrategy::OwnWork, false),
        (SubtreeModalStrategy::OwnWork, true),
        (SubtreeModalStrategy::AsIs, true),
    ] {
        let f = Fixture::new();
        let mut modal =
            open_modal_for_branch(&f.root, "feat/child", SubtreeModalKind::Move).unwrap();
        modal.strategy = strategy;
        modal.catch_up = catch_up;
        let SubtreeModalAction::ConfirmMove(req) = modal.handle_key(key(K::Enter)) else {
            panic!("blocked")
        };
        assert_eq!(
            execute_move(&f.root, "feat/child", &req).unwrap(),
            "Moved feat/child (1 branch) onto main"
        );
        assert_eq!(
            git(&f.child, &["rev-parse", "HEAD^"]),
            git(&f.root, &["rev-parse", "main"])
        );
        assert_eq!(
            git(&f.child, &["ls-tree", "--name-only", "HEAD"]),
            "base\nchild"
        );
    }
}
#[test]
fn conflict_halts_refresh_both_callers_and_keep_recovery_session() {
    for branches in [false, true] {
        for copy in [false, true] {
            let f = Fixture::new();
            for (path, text) in [(&f.child, "child edit"), (&f.root, "target edit")] {
                fs::write(path.join("base"), text).unwrap();
                git(path, &["commit", "-qam", text]);
            }
            let mut app = f.app();
            if branches {
                app.active = Screen::Branches;
                app.branches = f.branches();
                press(&mut app, if copy { K::F(5) } else { K::Char('M') });
            } else {
                press(&mut app, if copy { K::F(5) } else { K::F(6) });
            }
            press(&mut app, K::Char('3'));
            // A new live branch makes stale Branches inventory distinguishable.
            git(&f.root, &["branch", "refresh-witness", "main"]);
            press(&mut app, K::Enter);
            let area = Rect::new(0, 0, 220, 40);
            let mut buf = Buffer::empty(area);
            shell::draw(area, &mut buf, &mut app);
            let view: String = buf.content.iter().map(|c| c.symbol()).collect();
            for text in ["feat/child", "1 conflict", "--continue", "--abort"] {
                assert!(view.contains(text), "{text}: {view}");
            }
            if branches {
                assert!(
                    app.branches
                        .inventory
                        .as_ref()
                        .unwrap()
                        .nodes
                        .iter()
                        .any(|n| n.name == "refresh-witness")
                );
            }
            let end = Instant::now() + Duration::from_secs(10);
            loop {
                app.probe_tick();
                let fresh = app
                    .worktrees
                    .checkouts()
                    .any(|c| c.branch == "detached" && (copy || c.path == f.child));
                if fresh {
                    break;
                }
                assert!(Instant::now() < end, "conflict checkout was not refreshed");
                std::thread::sleep(Duration::from_millis(5));
            }
            let files = snapshot(&f.root.join(".git"));
            let session = files
                .values()
                .filter_map(|(_, bytes)| serde_json::from_slice::<serde_json::Value>(bytes).ok())
                .find(|v| v.get("conflict_ready") == Some(&serde_json::Value::Bool(true)))
                .expect("durable conflict session");
            let halted = Path::new(session["halted_worktree"].as_str().unwrap());
            assert!(!git(halted, &["diff", "--name-only", "--diff-filter=U"]).is_empty());
            assert_eq!(session["copy"], copy);
            assert!(session["halted"].is_number());
            vibe_wt::ops_subtree::abort_subtree_own(&f.root, &vibe_wt::WtEnv::empty()).unwrap();
        }
    }
}
