specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyEvent, KeyModifiers as M};
use std::process::Command;
fn git(path: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(path)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().into()
}
#[test]
fn p4b3_branches_m_merges_deferred_branch_without_touching_foreign_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("repo");
    std::fs::create_dir(&root).unwrap();
    git(&root, &["init", "-qb", "main"]);
    git(&root, &["config", "user.name", "Tester"]);
    git(&root, &["config", "user.email", "tester@example.invalid"]);
    git(&root, &["commit", "--allow-empty", "-qm", "base"]);
    let env = vibe_wt::WtEnv::empty();
    vibe_wt::run_branch_create(&root, &env, "feat/dormant", Some("main"), None, false).unwrap();
    let place = dir.path().join("place");
    git(
        &root,
        &["worktree", "add", place.to_str().unwrap(), "feat/dormant"],
    );
    std::fs::write(place.join("feature.txt"), "feature").unwrap();
    git(&place, &["add", "feature.txt"]);
    git(&place, &["commit", "-qm", "advance"]);
    let tip = git(&place, &["rev-parse", "HEAD"]);
    vibe_wt::run_branch_create(&root, &env, "hotfix/other", Some("main"), None, false).unwrap();
    vibe_wt::run_switch_in_place(
        &place,
        &env,
        &vibe_wt::InPlaceSwitchOptions {
            target: "hotfix/other".into(),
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
    std::fs::write(place.join("foreign.txt"), "foreign dirty bytes\0\n").unwrap();
    let before = std::fs::read(place.join("foreign.txt")).unwrap();
    let mut state = BranchesState::new(root.clone());
    assert!(state.refresh_from_repo(&root));
    state.selected_ref = Some("refs/heads/feat/dormant".into());
    assert!(matches!(
        state.selected_node().unwrap().home,
        BranchHome::Deferred { .. }
    ));
    state.handle_key(KeyEvent::new(K::Char('m'), M::NONE), false);
    assert!(matches!(state.overlay, Some(BranchOverlay::Merge(_))));
    let area = Rect::new(0, 0, 120, 25);
    let mut buf = Buffer::empty(area);
    state.draw_overlay(area, &mut buf, &Theme::default(), UiLang::En, 0, false);
    let text: String = (0..25)
        .map(|y| (0..120).map(|x| buf[(x, y)].symbol()).collect::<String>() + "\n")
        .collect();
    assert!(
        text.contains("from: feat/dormant") && text.contains("to: main"),
        "{text}"
    );
    assert_eq!(
        state.handle_key(KeyEvent::new(K::Enter, M::NONE), false),
        BranchActionOutcome::RefreshAll
    );
    assert_eq!(git(&root, &["rev-parse", "main"]), tip);
    assert!(git(&root, &["branch", "--list", "feat/dormant"]).is_empty());
    assert_eq!(std::fs::read(place.join("foreign.txt")).unwrap(), before);
    assert_eq!(git(&place, &["branch", "--show-current"]), "hotfix/other");
}

#[test]
fn branch_merge_surfaces_shelf_refusal_and_preserves_manifest() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    git(root, &["init", "-qb", "main"]);
    git(root, &["config", "user.name", "Tester"]);
    git(root, &["config", "user.email", "tester@example.invalid"]);
    git(root, &["commit", "--allow-empty", "-qm", "base"]);
    let env = vibe_wt::WtEnv::empty();
    vibe_wt::run_branch_create(root, &env, "shelved", Some("main"), None, false).unwrap();
    let switch = |target: &str| {
        vibe_wt::run_switch_in_place(
            root,
            &env,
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
    };
    switch("shelved");
    std::fs::write(root.join("private.txt"), "unsaved shelf bytes").unwrap();
    switch("main");
    let repo = vibe_wt::RepoContext::discover(root).unwrap();
    let doc = vibe_wt::family::FamilyStore::new(&repo.git_common_dir)
        .read()
        .unwrap();
    let id = doc.branches["refs/heads/shelved"]
        .shelf_id
        .as_ref()
        .unwrap();
    let store = vibe_wt::ShelfStore::new(&repo.git_common_dir);
    let before = serde_json::to_value(store.read_manifest(id).unwrap()).unwrap();
    let refs = git(root, &["show-ref"]);
    let mut state = BranchesState::new(root.into());
    assert!(state.refresh_from_repo(root));
    state.selected_ref = Some("refs/heads/shelved".into());
    state.handle_key(KeyEvent::new(K::Char('m'), M::NONE), false);
    assert!(matches!(state.overlay, Some(BranchOverlay::Merge(_))));
    let result = state.handle_key(KeyEvent::new(K::Enter, M::NONE), false);
    assert!(
        matches!(result, BranchActionOutcome::Notice(s) if s.contains("branch has shelved uncommitted changes; switch to it and commit or discard before merging"))
    );
    assert_eq!(git(root, &["show-ref"]), refs);
    assert_eq!(
        serde_json::to_value(store.read_manifest(id).unwrap()).unwrap(),
        before
    );
}
