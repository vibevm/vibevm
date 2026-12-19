#![deny(unsafe_code)]
use super::rebase_modal::RebaseEditorModal;
use vibe_wt::replay_core::{RebaseAction, RebaseStep};

#[test]
fn frozen_g5b2_log_rebase_editor_api_witness() {
    let steps = vec![
        RebaseStep {
            oid: "1".repeat(40),
            action: RebaseAction::Pick,
            new_message: None,
        },
        RebaseStep {
            oid: "2".repeat(40),
            action: RebaseAction::Pick,
            new_message: None,
        },
    ];
    let modal = RebaseEditorModal::new("0".repeat(40), "feat/auth".into(), steps, vec![]);
    assert_eq!(modal.steps().len(), 2);
}

specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::super::commit::CommitScreenState;
use super::*;
use crate::commands::tree::tui::theme::{PaletteName, Tier};
use UiLang::En;
use history_ops::{HistoryDangerModal, Rewrite};
use tests_screen::{event, git, key, loaded, repo, snapshot, wait};
use vibe_wt::replay_core::*;
fn log(s: &LogScreenState) -> String {
    snapshot(s, 120, 36, En, Tier::T3)
}
fn safety() -> RewriteSafetyReport {
    RewriteSafetyReport {
        current_branch: Some("topic".into()),
        head_oid: "1".repeat(40),
        affected_oids: vec![],
        sibling_conflict: None,
        child_branches: vec![AffectedChildBranch {
            branch: "refs/heads/feat/auth-ui".into(),
            place_badge: Some("wt2".into()),
            worktree_path: None,
        }],
        pushed_refs: vec!["refs/remotes/origin/feat/auth".into()],
        needs_force_push: true,
    }
}
#[test]
fn danger_defaults_and_refusals() {
    let mut s = LogScreenState::default();
    let mut report = safety();
    for blocked in [false, true] {
        if blocked {
            report.sibling_conflict = Some(SiblingConflict {
                branch: "topic".into(),
                worktree_path: "/other".into(),
                place_badge: Some("wt3".into()),
                reason: "already attached".into(),
            });
        }
        s.overlay = Some(Overlay::HistoryDanger(HistoryDangerModal::new(
            Rewrite::Reset("1".repeat(40)),
            Some(report.clone()),
            None,
        )));
        let text = log(&s);
        if blocked {
            assert!(!snapshot(&s, 120, 36, En, Tier::T3).contains("> [ Close ]"));
            assert!(snapshot(&s, 120, 36, En, Tier::T0).contains("> [ Close ]"));
            for label in [
                "Cannot reset branch",
                "wt3",
                "[ Close ]",
                "Enter: close · Esc: close",
            ] {
                assert!(text.contains(label), "{text}");
            }
            for label in [
                "DANGER ZONE",
                "[ Cancel ]",
                "[ Reset branch ]",
                "Mixed",
                "Ctrl+Z",
            ] {
                assert!(!text.contains(label), "{text}");
            }
        } else {
            for label in [
                "⚠ Reset branch",
                "[ Cancel ]",
                "origin/feat/auth",
                "feat/auth-ui (wt2)",
            ] {
                assert!(text.contains(label), "{text}");
            }
        }
        assert!(!text.contains("refs/"), "{text}");
        assert_eq!(text.contains("wt3"), blocked);
        let Some(Overlay::HistoryDanger(m)) = &mut s.overlay else {
            panic!()
        };
        assert!(!m.yes);
        m.key(K::Right);
        assert!(!m.yes);
        m.key(K::Char(' '));
        m.key(K::Right);
        assert_eq!(m.request().is_none(), blocked);
    }
}
fn step(id: &str, action: RebaseAction) -> RebaseStep {
    RebaseStep {
        oid: id.into(),
        action,
        new_message: None,
    }
}
#[test]
fn editor_reorders_and_discards_late_preview() {
    let mut s = LogScreenState::default();
    let steps = ["1111111", "2222222", "3333333"].map(|id| step(id, RebaseAction::Pick));
    s.overlay = Some(Overlay::RebaseEditor(RebaseEditorModal::new(
        "0000000".into(),
        "topic".into(),
        steps.to_vec(),
        vec!["one".into(), "two".into(), "three".into()],
    )));
    key(&mut s, K::Down);
    s.handle(&event(K::Up, M::ALT), false, En);
    for k in [K::Char(' '), K::Down, K::Char('s'), K::Down, K::Char('d')] {
        key(&mut s, k);
    }
    let Some(Overlay::RebaseEditor(m)) = &s.overlay else {
        panic!()
    };
    let preview_rev = m.preview_rev;
    let preview = RebasePreview {
        branch: "topic".into(),
        onto_oid: "0000000".into(),
        before_oid: "3333333".into(),
        steps: vec![RebasePreviewStep {
            source_oid: "2222222".into(),
            action: RebaseAction::Reword,
            subject: "two".into(),
            resulting_subject: Some("new subject".into()),
            drops_commit: false,
        }],
        safety: safety(),
    };
    let reply = || Reply::RebasePreview {
        preview_rev,
        preview: Some(preview.clone()),
    };
    s.accept(0, reply());
    let text = log(&s);
    for label in [
        "[1] reword 2222222",
        "[2] squash 1111111",
        "[3] drop 3333333",
        "new subject",
        "origin/feat/auth",
        "wt2",
    ] {
        assert!(text.contains(label), "{text}");
    }
    key(&mut s, K::Char('p'));
    s.accept(0, reply());
    assert!(!log(&s).contains("new subject"));
}
fn commit_text(s: &CommitScreenState) -> String {
    let r = Rect::new(0, 0, 120, 36);
    let mut b = Buffer::empty(r);
    s.draw(
        r,
        &mut b,
        &Theme::new(PaletteName::RosePine, Tier::T3),
        En,
        "Ctrl+Enter",
    );
    (0..36)
        .map(|y| (0..120).map(|x| b[(x, y)].symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}
fn press(s: &mut CommitScreenState, k: K) {
    s.handle(&event(k, M::NONE), false, En);
}
fn commit(p: &Path, expected: &str) -> CommitScreenState {
    let mut s = CommitScreenState::default();
    s.activate(p.into());
    let start = Instant::now();
    loop {
        if s.poll() {
            let text = commit_text(&s);
            if text.contains(expected) {
                return s;
            }
        }
        assert!(
            start.elapsed() < Duration::from_secs(12),
            "{}",
            commit_text(&s)
        );
        std::thread::yield_now();
    }
}
fn start(p: &Path, edit: bool) -> String {
    let id = git(p, &["rev-parse", "HEAD"]);
    let onto = if edit {
        git(p, &["rev-parse", "HEAD~"])
    } else {
        git(p, &["checkout", "-qb", "other", "HEAD~"]);
        std::fs::create_dir_all(p.join("src")).unwrap();
        std::fs::write(p.join("src/a"), "other\n").unwrap();
        git(p, &["add", "src/a"]);
        git(p, &["commit", "-qm", "other"]);
        let onto = git(p, &["rev-parse", "HEAD"]);
        git(p, &["checkout", "-q", "main"]);
        onto
    };
    let plan = RebasePlan {
        onto_oid: onto,
        steps: vec![step(
            &id,
            if edit {
                RebaseAction::Edit
            } else {
                RebaseAction::Pick
            },
        )],
        allow_pushed: false,
    };
    let result = start_interactive_rebase(p, &plan).unwrap();
    assert_eq!(matches!(result, RebaseOutcome::HaltedEdit { .. }), edit);
    id
}
#[test]
fn real_conflict_and_edit_commit_menu_abort() {
    for edit in [false, true] {
        let tmp = repo();
        let p = tmp.path();
        let id = start(p, edit);
        let s = loaded(p);
        let text = log(&s);
        let label = if edit {
            "Rebase halted for edit · step 1 of 1: "
        } else {
            "Rebase halted · step 1 of 1: "
        };
        assert!(
            text.contains(&format!("{label}tip"))
                && text.matches("F2: continue / abort").count() == 1,
            "{text}"
        );
        let _ = id;
        let mut c = commit(p, &format!("{label}tip · F2: continue / abort"));
        press(&mut c, K::F(2));
        let menu = commit_text(&c);
        assert!(
            menu.contains("Continue rebase") && menu.contains("Abort rebase"),
            "{menu}"
        );
        for _ in 0..6 {
            press(&mut c, K::Down);
        }
        press(&mut c, K::Enter);
        let text = commit_text(&c);
        assert!(
            text.contains("DANGER ZONE") && text.contains("Abort rebase"),
            "{text}"
        );
        press(&mut c, K::Right);
        press(&mut c, K::Enter);
        let start = Instant::now();
        while read_interactive_rebase_state(p).unwrap().is_some() {
            c.poll();
            assert!(
                start.elapsed() < Duration::from_secs(12),
                "{}",
                commit_text(&c)
            );
            std::thread::yield_now();
        }
        assert_eq!(git(p, &["rev-parse", "HEAD"]), id);
        assert_eq!(git(p, &["status", "--porcelain"]), "");
    }
}
#[test]
fn finalizing_and_sibling() {
    let tmp = repo();
    let p = tmp.path();
    let other = tempfile::tempdir().unwrap();
    let q = other.path();
    git(
        p,
        &[
            "worktree",
            "add",
            "-qb",
            "sibling",
            q.to_str().unwrap(),
            "HEAD~",
        ],
    );
    start(p, true);
    let file = p.join(".git/vwt/interactive-rebase-session.json");
    let mut v: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    v["phase"] = serde_json::to_value(RebasePhase::Finalizing).unwrap();
    std::fs::write(file, serde_json::to_vec(&v).unwrap()).unwrap();
    let mut s = loaded(p);
    assert!(log(&s).contains("Rebase was interrupted while finishing"));
    key(&mut s, K::F(2));
    let menu = log(&s);
    assert!(
        menu.contains("Recover rebase") && !menu.contains("Abort rebase"),
        "{menu}"
    );
    let mut c = commit(p, "Rebase was interrupted while finishing");
    press(&mut c, K::F(2));
    let menu = commit_text(&c);
    assert!(
        menu.contains("Recover rebase") && !menu.contains("Abort rebase"),
        "{menu}"
    );
    let sibling = loaded(q);
    assert!(sibling.rebase_state.is_none());
    assert!(!log(&sibling).contains("finalizing"));
    assert!(!log(&sibling).contains("Rebase was interrupted while finishing"));
    let mut c = commit(q, "sibling");
    assert!(!commit_text(&c).contains("finalizing"));
    assert!(!commit_text(&c).contains("Rebase was interrupted while finishing"));
    press(&mut c, K::F(2));
    assert!(!commit_text(&c).contains("Recover rebase"));
}
#[test]
fn diffs_and_history_keymap() {
    let tmp = repo();
    let p = tmp.path();
    git(p, &["tag", "v1"]);
    let mut s = loaded(p);
    for ch in "rRSFP".chars() {
        key(&mut s, K::Char(ch));
        assert!(s.worker.is_none() && !s.captures());
    }
    for ch in ['c', 'x'] {
        s.handle(&event(K::Char(ch), M::NONE), true, En);
        assert!(s.notice.as_ref().unwrap().0.contains("inspection only"));
    }
    key(&mut s, K::Char('x'));
    wait(&mut s, |s| s.captures());
    assert!(log(&s).contains("Reset branch"));
    key(&mut s, K::Esc);
    key(&mut s, K::F(8));
    wait(&mut s, |s| s.captures());
    assert!(log(&s).contains("Drop commit"));
    key(&mut s, K::Esc);
    s.focus = Pane::Branches;
    s.branch = s
        .rows(En)
        .iter()
        .position(|r| r.key == "refs/tags/v1")
        .unwrap();
    key(&mut s, K::F(8));
    assert!(log(&s).contains("Delete tag"));
    key(&mut s, K::Esc);
    s.focus = Pane::Table;
    for k in [K::Char(' '), K::Down, K::Char(' '), K::F(3)] {
        key(&mut s, k);
    }
    wait(&mut s, |s| s.diff_ready());
    assert!(log(&s).contains("hello"));
    key(&mut s, K::Esc);
    key(&mut s, K::Home);
    std::fs::write(p.join("src/a"), "dirty\n").unwrap();
    s.history(modals::History::Working, false);
    wait(&mut s, |s| s.diff_ready());
    assert!(log(&s).contains("dirty"));
}

#[test]
fn cherry_pick_checked_commits_oldest_first() {
    let tmp = repo();
    let p = tmp.path();
    std::fs::write(p.join("src/a"), "second\n").unwrap();
    git(p, &["commit", "-qam", "second"]);
    let mut s = loaded(p);
    git(p, &["checkout", "-qb", "dest", "HEAD~2"]);
    for k in [K::Char(' '), K::Down, K::Char(' '), K::Char('c')] {
        key(&mut s, k);
    }
    wait(&mut s, |s| !s.streaming && s.notice.is_some());
    assert_eq!(
        s.notice.as_ref().unwrap().0,
        "Cherry-picked 2 commits · Ctrl+Z: undo"
    );
    assert_eq!(git(p, &["show", "HEAD:src/a"]), "second");
}
#[test]
fn interactive_editor_launches_only_after_confirmation() {
    let tmp = repo();
    let p = tmp.path();
    let mut s = loaded(p);
    let before = git(p, &["rev-parse", "HEAD"]);
    key(&mut s, K::Down);
    s.history(modals::History::Interactive, false);
    wait(&mut s, |s| s.captures());
    key(&mut s, K::Char('r'));
    key(&mut s, K::Char('m'));
    s.handle(&event(K::Char('u'), M::CONTROL), false, En);
    key(&mut s, K::Char('z'));
    key(&mut s, K::Enter);
    key(&mut s, K::Tab);
    wait(
        &mut s,
        |s| matches!(&s.overlay,Some(Overlay::RebaseEditor(m)) if m.cached_preview.is_some()),
    );
    s.handle(&event(K::Char('s'), M::CONTROL), false, En);
    wait(&mut s, |s| {
        matches!(s.overlay, Some(Overlay::HistoryDanger(_)))
    });
    assert!(log(&s).contains("Start rebase"));
    assert_eq!(git(p, &["rev-parse", "HEAD"]), before);
    key(&mut s, K::Right);
    key(&mut s, K::Enter);
    wait(&mut s, |s| !s.streaming && s.notice.is_some());
    assert_eq!(git(p, &["log", "-1", "--format=%s"]), "z", "{:?}", s.notice);
}
