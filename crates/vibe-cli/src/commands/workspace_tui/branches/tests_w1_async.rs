use super::*;
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyEvent, KeyModifiers as M};
use std::{
    process::Command,
    time::{Duration, Instant},
};

fn make_repo_with_branches(prefix: &str, count: usize) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let git = |args: &[&str]| {
        assert!(
            Command::new("git")
                .current_dir(dir.path())
                .args([
                    "-c",
                    "user.name=Test",
                    "-c",
                    "user.email=test@example.invalid",
                    "-c",
                    "commit.gpgsign=false",
                ])
                .args(args)
                .status()
                .unwrap()
                .success(),
            "git {args:?} failed"
        );
    };
    git(&["init", "-q", "-b", "main"]);
    std::fs::write(dir.path().join("README.md"), "hello\n").unwrap();
    git(&["add", "."]);
    git(&["commit", "-qm", "init"]);
    for i in 0..count {
        git(&["branch", &format!("{prefix}/b-{i:02}")]);
    }
    dir
}

#[test]
fn w1_branches_start_refresh_is_nonblocking_and_latest_repo_wins() {
    let repo_a = make_repo_with_branches("alpha", 10);
    let repo_b = make_repo_with_branches("beta", 30);
    let mut state = BranchesState::new(repo_a.path().to_path_buf());

    // Starting refresh on repo_a must not synchronously populate inventory.
    state.start_refresh(repo_a.path());
    assert!(state.is_loading());
    assert!(state.inventory.is_none());

    // Rendering while loading must succeed and display localized loading state.
    let area = Rect::new(0, 0, 100, 24);
    let mut buf = Buffer::empty(area);
    state.draw(area, &mut buf, &Theme::default(), UiLang::En);
    let view: String = (0..24)
        .flat_map(|y| (0..100).map(move |x| (x, y)))
        .map(|(x, y)| buf[(x, y)].symbol())
        .collect();
    assert!(
        view.contains("Loading"),
        "expected Loading state before poll, got:\n{view}"
    );

    // Immediately supersede with distinct repo_b: only repo_b may commit.
    state.start_refresh(repo_b.path());
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut applied = false;
    while Instant::now() < deadline {
        if state.poll() && !state.is_loading() {
            applied = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(applied, "BranchesState::poll did not complete within 10s");
    let inv = state.inventory.as_ref().expect("inventory populated");
    assert!(
        inv.nodes.iter().any(|n| n.name == "beta/b-29"),
        "latest refresh (repo_b) must win"
    );
    assert!(
        !inv.nodes.iter().any(|n| n.name.starts_with("alpha/")),
        "stale refresh (repo_a) must not leak into inventory"
    );

    // Sync refresh supersedes an in-flight async refresh of repo_a.
    state.start_refresh(repo_a.path());
    assert!(state.is_loading());
    assert!(state.refresh_from_repo(repo_b.path()));
    assert!(!state.is_loading());
    assert!(!state.poll());
    assert!(
        state
            .inventory
            .as_ref()
            .unwrap()
            .nodes
            .iter()
            .any(|n| n.name == "beta/b-29")
    );
}

#[test]
fn w1_branches_page_down_and_page_up_move_selection_and_ctrl_page_up_goes_up() {
    let dir = make_repo_with_branches("feat", 30);
    let mut state = BranchesState::new(dir.path().to_path_buf());
    assert!(state.refresh_from_repo(dir.path()));

    let area = Rect::new(0, 0, 120, 20);
    let mut buf = Buffer::empty(area);
    state.draw(area, &mut buf, &Theme::default(), UiLang::En);

    let rows = state.visible_rows();
    let idx = |s: &BranchesState| -> usize {
        let sel = s.selected_ref.as_deref().unwrap_or("");
        rows.iter()
            .position(|(i, _, _)| s.inventory.as_ref().unwrap().nodes[*i].full_ref == sel)
            .unwrap_or(0)
    };
    let start = idx(&state);
    let _ = state.handle_key(KeyEvent::new(K::PageDown, M::NONE), false);
    let after_pgdn = idx(&state);
    assert!(
        after_pgdn > start + 1,
        "PageDown must advance by more than 1 row: start={start}, after={after_pgdn}"
    );

    let _ = state.handle_key(KeyEvent::new(K::PageUp, M::NONE), false);
    let after_pgup = idx(&state);
    assert!(
        after_pgup < after_pgdn,
        "PageUp must move selection back up: after_pgdn={after_pgdn}, after_pgup={after_pgup}"
    );

    // Verify Ctrl+PageUp still reaches go_up() at RepoRoot (returns JumpToRepos)
    // and pops back to RepoRoot when anchored inside a BranchNode.
    assert!(matches!(
        state.handle_key(KeyEvent::new(K::PageUp, M::CONTROL), false),
        BranchActionOutcome::JumpToRepos
    ));
    let _ = state.handle_key(KeyEvent::new(K::Enter, M::NONE), false);
    assert!(matches!(
        state.active_slot_mut().root_anchor,
        slot_engine::SlotRootAnchor::BranchNode { .. }
    ));
    assert!(matches!(
        state.handle_key(KeyEvent::new(K::PageUp, M::CONTROL), false),
        BranchActionOutcome::Handled
    ));
    assert!(matches!(
        state.active_slot_mut().root_anchor,
        slot_engine::SlotRootAnchor::RepoRoot { .. }
    ));
}

#[test]
fn column_shortcuts_accept_optional_shift() {
    let mut state = BranchesState::new("/tmp/demo".into());
    state.tree_columns = 2;
    for mods in [M::ALT, M::ALT | M::SHIFT] {
        state.handle_key(KeyEvent::new(K::Char('>'), mods), false);
        assert_eq!(state.tree_columns, 3);
        state.handle_key(KeyEvent::new(K::Char('<'), mods), false);
        assert_eq!(state.tree_columns, 2);
    }
}
