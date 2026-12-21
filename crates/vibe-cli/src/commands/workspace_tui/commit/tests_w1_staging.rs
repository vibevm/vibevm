#![deny(unsafe_code)]
use super::tests::{fixture, git, key, render};
use super::tests_w2b::next;
use super::tests_w3b::harness;
use super::*;
use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyModifiers as M};
use std::fs;
use vibe_wt::git_client as git_api;

fn staged() -> tempfile::TempDir {
    let dir = fixture();
    vibe_wt::config::clear_git_settings(&dir.path().join(".git")).unwrap();
    dir
}
fn deliver(s: &mut CommitScreenState, job: Job) {
    let mutation = job.command.is_mutation();
    let commit = matches!(job.command, Command::RunCommitExt { .. });
    let result = staging::response(execute(&job.worktree_root, job.command));
    if let Err(e) = &result {
        panic!("{e}");
    }
    s.accept_response(Response {
        generation: job.generation,
        mutation,
        commit,
        result,
    });
}
fn drain(s: &mut CommitScreenState, rx: &Receiver<Job>) {
    while let Ok(job) = rx.try_recv() {
        deliver(s, job);
    }
}
fn focus(s: &mut CommitScreenState, pair: DiffPair) {
    s.cursor = s
        .rows()
        .iter()
        .position(|r| r.path.as_deref() == Some("a.txt") && r.pair == pair)
        .unwrap();
    s.request_diff(false);
}
fn hit(s: &mut CommitScreenState, k: K) {
    key(s, k, M::NONE);
}
fn confirm(s: &mut CommitScreenState) {
    hit(s, K::Right);
    hit(s, K::Enter);
}
fn text(s: &CommitScreenState, width: u16) -> String {
    render(s, UiLang::En, width, 24, "Ctrl+S")
}

#[test]
fn mm_two_pairs_late_reply_and_single_pane_boundary() {
    let dir = staged();
    let (mut s, rx) = harness(dir.path());
    assert!(s.staging());
    focus(&mut s, DiffPair::HeadIndex);
    let delayed = next(&rx);
    focus(&mut s, DiffPair::IndexDisk);
    deliver(&mut s, next(&rx));
    deliver(&mut s, delayed);
    assert_eq!(
        *s.diff.as_ref().unwrap().bytes,
        (b"staged\n".to_vec(), b"working\n".to_vec())
    );
    assert!(text(&s, 80).contains("index → working files"));
    focus(&mut s, DiffPair::HeadIndex);
    assert!(s.diff.is_none());
    deliver(&mut s, next(&rx));
    assert_eq!(
        *s.diff.as_ref().unwrap().bytes,
        (b"base\n".to_vec(), b"staged\n".to_vec())
    );
    let ru = render(&s, UiLang::Ru, 64, 24, "Ctrl+S");
    assert!(ru.contains("wt0 : main · индекс"), "{ru}");
    assert!(render(&s, UiLang::Ru, 80, 24, "Ctrl+S").contains("wt0 : main · режим: индекс"));
    let tree = text(&s, 64);
    assert!(
        tree.contains("Staged") && tree.contains("Unstaged") && !tree.contains("HEAD → index"),
        "{tree}"
    );
    let wide = text(&s, 80);
    assert!(
        wide.contains("HEAD → index")
            && wide.contains("partially staged")
            && wide.contains("Staged"),
        "{wide}"
    );
    let cursor = s.cursor;
    hit(&mut s, K::Enter);
    let diff = text(&s, 64);
    assert!(
        diff.contains("HEAD → index") && !diff.contains("Unstaged"),
        "{diff}"
    );
    assert!(matches!(
        key(&mut s, K::Char('e'), M::NONE),
        CommitAction::Handled
    ));
    hit(&mut s, K::Char('u'));
    assert!(rx.try_recv().is_err());
    hit(&mut s, K::Esc);
    assert_eq!((s.cursor, s.focus), (cursor, CommitFocus::Tree));
    assert_eq!(text(&s, 64), tree);
}
#[test]
fn tree_space_runs_off_thread_and_commits_only_index() {
    let dir = staged();
    let root = dir.path();
    let (mut s, rx) = harness(root);
    focus(&mut s, DiffPair::HeadIndex);
    drain(&mut s, &rx);
    hit(&mut s, K::Char(' '));
    assert!(s.busy);
    assert_eq!(git(root, &["show", ":a.txt"]), "staged");
    drain(&mut s, &rx);
    assert_eq!(git(root, &["show", ":a.txt"]), "base");
    assert_eq!(
        s.disabled_reason(UiLang::En),
        Some("Index is empty — press Space to stage")
    );
    focus(&mut s, DiffPair::IndexDisk);
    drain(&mut s, &rx);
    hit(&mut s, K::Char(' '));
    drain(&mut s, &rx);
    assert_eq!(git(root, &["show", ":a.txt"]), "working");
    fs::write(root.join("a.txt"), "not committed\n").unwrap();
    s.message.insert("only staged");
    key(&mut s, K::Char('s'), M::CONTROL);
    drain(&mut s, &rx);
    assert_eq!(git(root, &["show", "HEAD:a.txt"]), "working");
    assert_eq!(git(root, &["show", "HEAD:src/auth.rs"]), "base");
}
#[test]
fn hunk_and_expanded_line_use_one_based_coordinates() {
    let dir = staged();
    let root = dir.path();
    git(root, &["restore", "--staged", "a.txt"]);
    fs::write(root.join("a.txt"), "base\nsecond\nthird\n").unwrap();
    let (mut s, rx) = harness(root);
    focus(&mut s, DiffPair::IndexDisk);
    drain(&mut s, &rx);
    s.focus = CommitFocus::Diff;
    let _ = text(&s, 80);
    let view = s.diff.as_mut().unwrap().view.get_mut();
    view.cursor = view
        .projection
        .rows
        .iter()
        .position(|r| matches!(r, dv::DiffRow::HunkHeader(_)))
        .unwrap();
    hit(&mut s, K::Char('s'));
    let view = s.diff.as_mut().unwrap().view.get_mut();
    view.cursor = view
        .projection
        .rows
        .iter()
        .position(|r| {
            matches!(
                r,
                dv::DiffRow::CodePair {
                    new_idx: Some(1),
                    ..
                }
            )
        })
        .unwrap();
    hit(&mut s, K::Char(' '));
    let job = next(&rx);
    let Command::Stage(r) = &job.command else {
        panic!()
    };
    assert_eq!(r.selections[0].lines[0].start, 2);
    deliver(&mut s, job);
    drain(&mut s, &rx);
    assert_eq!(git(root, &["show", ":a.txt"]), "base\nsecond");
    focus(&mut s, DiffPair::HeadIndex);
    drain(&mut s, &rx);
    let view = s.diff.as_mut().unwrap().view.get_mut();
    view.cursor = view
        .projection
        .rows
        .iter()
        .position(|r| matches!(r, dv::DiffRow::HunkHeader(_)))
        .unwrap();
    hit(&mut s, K::Char(' '));
    let job = next(&rx);
    let Command::Stage(r) = &job.command else {
        panic!()
    };
    assert_eq!(r.selections[0].hunks, [1]);
    assert!(r.reverse);
    deliver(&mut s, job);
    assert_eq!(git(root, &["show", ":a.txt"]), "base");
}
#[test]
fn rebound_actions_follow_mode_and_focus() {
    use super::super::actions_catalog::WorkspaceActionBundle;
    use ratatui_crossterm::crossterm::event::KeyEvent;
    use vibe_actions::{ActionAddr, Key, KeymapOverlay};
    let dir = staged();
    let (mut s, rx) = harness(dir.path());
    let bundle = WorkspaceActionBundle::build();
    let defaults = &bundle.keymap;
    for (group, action, focus, old) in [
        ("vibe.commit", "stage", CommitFocus::Tree, ' '),
        ("vibe.commit", "stage.all", CommitFocus::Tree, 'a'),
        ("vibe.commit", "unstage.all", CommitFocus::Tree, 'n'),
        ("vibe.commit.diff", "stage", CommitFocus::Diff, ' '),
    ] {
        let mut overlay = KeymapOverlay::default();
        overlay
            .replace_primary(
                defaults,
                &bundle.registry,
                &ActionAddr::new(group, action).unwrap(),
                Key::parse("F12").unwrap(),
                true,
            )
            .unwrap();
        s.set_keymap(defaults, &overlay.apply(defaults, &bundle.registry));
        for mode in [CommitMode::Staging, CommitMode::Changelists] {
            s.snapshot.as_mut().unwrap().mode = mode;
            for current in [CommitFocus::Tree, CommitFocus::Diff] {
                s.focus = current;
                let active = mode == CommitMode::Staging && current == focus;
                let translate = |code| s.translate(KeyEvent::new(code, M::NONE)).map(|k| k.code);
                assert_eq!(
                    translate(K::F(12)) == Some(K::Char(old)),
                    active,
                    "{action}"
                );
                assert_eq!(translate(K::Char(old)).is_none(), active, "{action}");
            }
        }
    }
    s.focus = CommitFocus::Tree;
    vibe_wt::config::clear_git_settings(&dir.path().join(".git")).unwrap();
    s.refresh_settings();
    drain(&mut s, &rx);
    assert!(s.staging());
    hit(&mut s, K::Insert);
    assert!(rx.try_recv().is_err());
}
#[test]
fn bulk_confirm_cancel_and_apply() {
    let dir = staged();
    let (mut s, rx) = harness(dir.path());
    for (c, count) in [('a', 4), ('n', 1)] {
        hit(&mut s, K::Char(c));
        let modal = text(&s, 80);
        assert!(modal.contains(&format!("Files: {count}")), "{modal}");
        hit(&mut s, K::Enter);
        assert!(s.overlay.is_none());
        assert!(rx.try_recv().is_err());
    }
    hit(&mut s, K::Char('n'));
    confirm(&mut s);
    drain(&mut s, &rx);
    assert!(git(dir.path(), &["diff", "--cached", "--name-only"]).is_empty());
}
#[test]
fn staging_shelf_round_trips_both_layers() {
    let dir = staged();
    let root = dir.path();
    let (mut s, rx) = harness(root);
    focus(&mut s, DiffPair::HeadIndex);
    drain(&mut s, &rx);
    assert!(s.menu_indices().contains(&10));
    s.shelf_menu(10, false, UiLang::En);
    assert!(matches!(s.overlay, Some(Overlay::ShelveTitle(_))));
    hit(&mut s, K::Enter);
    drain(&mut s, &rx);
    assert_eq!(git(root, &["show", ":a.txt"]), "base");
    assert_eq!(fs::read_to_string(root.join("a.txt")).unwrap(), "base\n");
    s.collapsed.clear();
    s.cursor = s.rows().iter().position(|r| r.category == 6).unwrap();
    assert!(s.menu_indices().contains(&11));
    s.shelf_menu(11, false, UiLang::En);
    drain(&mut s, &rx);
    assert_eq!(git(root, &["show", ":a.txt"]), "staged");
    assert_eq!(fs::read_to_string(root.join("a.txt")).unwrap(), "working\n");
}
#[test]
fn switch_mode_preserves_index_and_changelist_bytes() {
    let dir = staged();
    let root = dir.path();
    let common = root.join(".git");
    git_api::ChangelistStore::new(&common)
        .create("wt0", "PrivateList")
        .unwrap();
    let bytes = || ["index", "vwt/changelists.json"].map(|p| fs::read(common.join(p)).unwrap());
    let before = bytes();
    let (mut s, rx) = harness(root);
    assert!(!text(&s, 100).contains("PrivateList"));
    key(&mut s, K::Char('i'), M::ALT);
    drain(&mut s, &rx);
    let modal = text(&s, 80);
    for label in ["Staged files: 1", "Hunks: 1", "Changelists: 2", "Files: 2"] {
        assert!(modal.contains(label), "{modal}");
    }
    confirm(&mut s);
    drain(&mut s, &rx);
    assert!(!s.staging());
    assert_eq!(bytes(), before);
    assert!(text(&s, 100).contains("PrivateList"));
    hit(&mut s, K::Char('a'));
    assert!(s.selection.is_selected("a.txt"));
    hit(&mut s, K::Char('n'));
    assert!(!s.selection.is_selected("a.txt"));
}
#[test]
fn lock_and_merge_refusals_are_acknowledgement_only() {
    let dir = staged();
    let root = dir.path();
    let (mut s, rx) = harness(root);
    let index = root.join(".git/index");
    let before = fs::read(&index).unwrap();
    fs::write(root.join(".git/index.lock"), "held").unwrap();
    hit(&mut s, K::Char(' '));
    drain(&mut s, &rx);
    let modal = text(&s, 100);
    assert!(
        modal.contains("Lock file: .git/index.lock") && modal.contains("OK"),
        "{modal}"
    );
    hit(&mut s, K::Enter);
    assert!(s.overlay.is_none());
    let err = vibe_wt::WtError::IndexMergeConflict {
        report: Box::new(git_api::IndexMergeReport {
            status: git_api::IndexMergeStatus::Conflict,
            base: None,
            candidate: String::new(),
            absorbed: vec![],
            preserved: vec![],
            conflicts: vec![git_api::IndexMergeConflict {
                path: "a.txt".into(),
                range: Some((2, 4)),
                reason: "overlap".into(),
                remedy: String::new(),
            }],
        }),
    };
    s.accept_response(Response {
        generation: s.generation,
        mutation: true,
        commit: true,
        result: staging::response(Err(err)),
    });
    let modal = text(&s, 100);
    assert!(
        modal.contains("a.txt: 2-4") && modal.contains("OK"),
        "{modal}"
    );
    hit(&mut s, K::Enter);
    assert!(s.overlay.is_none());
    assert_eq!(fs::read(index).unwrap(), before);
}
#[test]
fn clean_and_amend_only() {
    let dir = staged();
    let root = dir.path();
    git(root, &["restore", "--staged", "--worktree", "."]);
    for path in ["new.txt", ".env.local"] {
        fs::remove_file(root.join(path)).unwrap();
    }
    let (mut s, rx) = harness(root);
    let clean = text(&s, 80);
    for expected in ["No local changes", "Nothing to commit", "Alt+I: mode"] {
        assert!(clean.contains(expected), "{clean}");
    }
    assert!(!clean.contains("Space:"));
    key(&mut s, K::Char('m'), M::ALT);
    drain(&mut s, &rx);
    assert_eq!(s.disabled_reason(UiLang::En), None);
}
