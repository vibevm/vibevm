specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;

#[test]
fn p3b1_step0_branches_tab_and_d4_viewer_compile_red() {
    let state = BranchesState::new(std::path::PathBuf::from("/tmp/demo"));
    let _: Option<BranchSnapshotViewer> = state.snapshot_viewer;
    assert_eq!(state.dual.left.kind, slot_engine::SlotKind::Branches);
    assert_eq!(state.dual.right.kind, slot_engine::SlotKind::Places);
}

use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{
    KeyCode as K, KeyEvent, KeyEventKind, KeyModifiers as M,
};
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
fn repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-b", "main"]);
    git(dir.path(), &["config", "user.name", "Branch Tester"]);
    git(dir.path(), &["config", "user.email", "branch@example.test"]);
    git(dir.path(), &["config", "commit.gpgsign", "false"]);
    git(dir.path(), &["commit", "--allow-empty", "-m", "initial"]);
    dir
}
fn select(state: &mut BranchesState, name: &str) {
    state.selected_ref = Some(format!("refs/heads/{name}"));
    assert!(state.selected_node().is_some(), "missing {name}");
}
fn press(state: &mut BranchesState, code: K, mods: M) -> BranchActionOutcome {
    state.handle_key(KeyEvent::new(code, mods), false)
}
fn text(state: &mut BranchesState, value: &str) {
    for c in value.chars() {
        press(state, K::Char(c), M::NONE);
    }
}
fn rendered(state: &BranchesState, width: u16) -> String {
    let area = Rect::new(0, 0, width, 24);
    let mut buf = Buffer::empty(area);
    state.draw(area, &mut buf, &Theme::default(), UiLang::En);
    state.draw_overlay(area, &mut buf, &Theme::default(), UiLang::En, 3, false);
    (0..24)
        .map(|y| (0..width).map(|x| buf[(x, y)].symbol()).collect::<String>() + "\n")
        .collect()
}
fn create(path: &Path, name: &str, base: &str) {
    vibe_wt::run_branch_create(
        path,
        &vibe_wt::WtEnv::empty(),
        name,
        Some(base),
        None,
        false,
    )
    .unwrap();
}
fn loaded(path: &Path) -> BranchesState {
    let mut state = BranchesState::new(path.to_path_buf());
    assert!(state.refresh_from_repo(path), "{:?}", state.last_error);
    state
}
#[test]
fn branches_columns_and_list_left_right_navigation() {
    let dir = repo();
    create(dir.path(), "topic", "main");
    let mut state = loaded(dir.path());
    select(&mut state, "main");
    let parent = "refs/heads/main";
    let child = "refs/heads/topic";
    let child_visible = |state: &BranchesState| {
        state
            .visible_rows()
            .iter()
            .any(|(i, _, _)| state.inventory.as_ref().unwrap().nodes[*i].full_ref == child)
    };
    assert!(!state.columns_mode);
    assert!(child_visible(&state));
    press(&mut state, K::Left, M::NONE);
    assert!(state.collapsed.contains(parent));
    assert!(!child_visible(&state));
    assert_eq!(state.selected_ref.as_deref(), Some(parent));
    press(&mut state, K::Right, M::NONE);
    assert!(!state.collapsed.contains(parent));
    assert!(child_visible(&state));
    assert_eq!(state.selected_ref.as_deref(), Some(parent));
    press(&mut state, K::Right, M::NONE);
    assert_eq!(state.selected_ref.as_deref(), Some(child));
    press(&mut state, K::Left, M::NONE);
    assert_eq!(state.selected_ref.as_deref(), Some(parent));

    press(&mut state, K::Left, M::NONE);
    press(&mut state, K::Char('v'), M::NONE);
    assert!(state.columns_mode);
    press(&mut state, K::Right, M::NONE);
    assert_eq!(state.selected_ref.as_deref(), Some(child));
    assert!(!state.collapsed.contains(parent));
    let view = rendered(&state, 180);
    assert!(view.contains("Columns · main ▸ topic"), "{view}");
    assert!(
        view.lines().any(|line| {
            let columns: Vec<_> = line.split('▌').collect();
            columns.len() == 3 && columns[1].contains("main") && columns[2].contains("topic")
        }),
        "{view}"
    );
    press(&mut state, K::Left, M::NONE);
    assert_eq!(state.selected_ref.as_deref(), Some(parent));
}
#[test]
fn branches_tree_where_home_highlight_columns_b5_and_narrow_fallback() {
    let dir = repo();
    let p = dir.path();
    create(p, "feat/base", "main");
    create(p, "feat/child", "feat/base");
    let wt = p.join("wt1");
    git(p, &["worktree", "add", wt.to_str().unwrap(), "feat/base"]);
    git(p, &["update-ref", "refs/remotes/origin/srv", "main"]);
    let mut state = loaded(p);
    select(&mut state, "feat/base");
    let view = rendered(&state, 180);
    for expected in [
        "WHERE",
        "open in wt1",
        "shelved",
        "remote (origin)",
        "★ active",
        "feat/child",
    ] {
        assert!(view.contains(expected), "{expected}\n{view}");
    }
    let area = Rect::new(0, 0, 180, 24);
    let mut buf = Buffer::empty(area);
    let theme = Theme::default();
    state.draw(area, &mut buf, &theme, UiLang::En);
    assert!((90..180).any(|x| {
        (0..24).any(|y| buf[(x, y)].symbol() == "★" && Some(buf[(x, y)].bg) == theme.selection().bg)
    }));
    select(&mut state, "feat/child");
    assert!(rendered(&state, 180).contains("shelved — no active place"));
    for _ in 0..12 {
        press(&mut state, K::Char('t'), M::CONTROL);
        press(&mut state, K::Tab, M::NONE);
        assert!(
            !(state.dual.left.kind == slot_engine::SlotKind::Files
                && state.dual.right.kind == slot_engine::SlotKind::Files)
        );
    }
    state.dual = slot_engine::DualSlotState::for_branches(p.join(".git"), "repo".into());
    press(&mut state, K::Char('v'), M::NONE);
    let view = rendered(&state, 180);
    assert!(view.contains("Columns ·") && view.contains('▌'));
    assert!(rendered(&state, 58).lines().next().unwrap().trim() == "Tab: switch slot");
    state.dual.marks.toggle("refs/heads/feat/child");
    let frame = state.capture_return_frame(return_stack::NavReturnReason::OpenInFiles);
    assert!(state.refresh_from_repo(p));
    assert_eq!(frame.dual.as_ref().unwrap(), &state.dual);
    state.restore_return_frame(&frame);
    assert_eq!(state.capture_return_frame(frame.reason), frame);
}
#[test]
fn d4_f3_on_deferred_and_shelved_opens_readonly_snapshot_without_foreign_dirty_leak() {
    let dir = repo();
    let p = dir.path();
    create(p, "feat/deferred", "main");
    let wt = p.join("wt1");
    git(
        p,
        &["worktree", "add", wt.to_str().unwrap(), "feat/deferred"],
    );
    std::fs::write(wt.join("app.txt"), "deferred-committed").unwrap();
    std::fs::create_dir(wt.join("sub")).unwrap();
    std::fs::write(wt.join("sub/info.txt"), "nested-info").unwrap();
    git(&wt, &["add", "."]);
    git(&wt, &["commit", "-m", "snapshot"]);
    create(p, "feat/shelved", "feat/deferred");
    create(p, "hotfix/live", "feat/deferred");
    vibe_wt::run_switch_in_place(
        &wt,
        &vibe_wt::WtEnv::empty(),
        &vibe_wt::InPlaceSwitchOptions {
            target: "hotfix/live".into(),
            in_place: None,
            create: false,
            base: None,
            execute: Vec::new(),
            no_cd: true,
            yes: false,
            is_tty: false,
        },
    )
    .unwrap();
    std::fs::write(wt.join("app.txt"), "FOREIGN-DIRTY").unwrap();
    std::fs::write(wt.join("secret.txt"), "SECRET").unwrap();
    let mut state = loaded(p);
    select(&mut state, "feat/deferred");
    assert!(matches!(
        state.selected_node().unwrap().home,
        BranchHome::Deferred { .. }
    ));
    for branch in ["feat/deferred", "feat/shelved"] {
        select(&mut state, branch);
        assert_eq!(
            press(&mut state, K::F(3), M::NONE),
            BranchActionOutcome::Handled
        );
        assert!(state.snapshot_viewer.as_ref().unwrap().read_only);
        let view = rendered(&state, 180);
        for expected in ["read-only · branch snapshot", "app.txt", "sub/"] {
            assert!(view.contains(expected), "{view}");
        }
        assert!(!view.contains("secret.txt"));
        let viewer = state.snapshot_viewer.as_mut().unwrap();
        viewer.cursor = viewer
            .listing
            .entries
            .iter()
            .position(|e| e.name == "app.txt")
            .unwrap();
        press(&mut state, K::Enter, M::NONE);
        let view = rendered(&state, 180);
        assert!(view.contains("deferred-committed") && !view.contains("FOREIGN-DIRTY"));
        press(&mut state, K::Backspace, M::NONE);
        let viewer = state.snapshot_viewer.as_mut().unwrap();
        viewer.cursor = viewer
            .listing
            .entries
            .iter()
            .position(|e| e.name == "sub")
            .unwrap();
        press(&mut state, K::Enter, M::NONE);
        press(&mut state, K::Enter, M::NONE);
        assert!(rendered(&state, 180).contains("nested-info"));
        press(&mut state, K::Esc, M::NONE);
        press(&mut state, K::Esc, M::NONE);
        assert!(state.snapshot_viewer.is_none());
    }
    assert_eq!(
        std::fs::read_to_string(wt.join("secret.txt")).unwrap(),
        "SECRET"
    );
    select(&mut state, "hotfix/live");
    assert_eq!(
        press(&mut state, K::F(3), M::NONE),
        BranchActionOutcome::OpenLiveFiles(wt)
    );
}
#[test]
fn branch_f7_create_shift_f6_rename_f6_switch_f8_merged_vs_unmerged_and_ctrl_z_undo() {
    let dir = repo();
    let p = dir.path();
    create(p, "feat/merged", "main");
    create(p, "feat/unmerged", "main");
    git(p, &["checkout", "feat/unmerged"]);
    git(p, &["commit", "--allow-empty", "-m", "unmerged"]);
    git(p, &["checkout", "main"]);
    let mut state = loaded(p);
    select(&mut state, "main");
    press(&mut state, K::F(7), M::NONE);
    text(&mut state, "feat/new");
    assert_eq!(
        press(&mut state, K::Enter, M::NONE),
        BranchActionOutcome::RefreshAll
    );
    select(&mut state, "feat/new");
    press(&mut state, K::F(6), M::SHIFT);
    text(&mut state, "feat/renamed");
    assert_eq!(
        press(&mut state, K::Enter, M::NONE),
        BranchActionOutcome::RefreshAll
    );
    select(&mut state, "feat/merged");
    assert!(
        matches!(press(&mut state, K::F(8), M::NONE), BranchActionOutcome::Notice(s) if s.contains("Ctrl+Z undo"))
    );
    assert!(state.overlay.is_none());
    assert!(!git(p, &["branch", "--list", "feat/merged"]).contains("feat/merged"));
    press(&mut state, K::Char('z'), M::CONTROL);
    assert!(
        matches!(&state.overlay, Some(BranchOverlay::UndoConfirm { state, .. }) if !state.confirmed_selected)
    );
    press(&mut state, K::Right, M::NONE);
    assert_eq!(
        press(&mut state, K::Enter, M::NONE),
        BranchActionOutcome::RefreshAll
    );
    assert!(git(p, &["branch", "--list", "feat/merged"]).contains("feat/merged"));
    select(&mut state, "feat/unmerged");
    let mut repeat = KeyEvent::new(K::F(8), M::SHIFT);
    repeat.kind = KeyEventKind::Repeat;
    state.handle_key(repeat, false);
    assert!(state.overlay.is_none());
    press(&mut state, K::F(8), M::NONE);
    assert!(
        matches!(&state.overlay, Some(BranchOverlay::DeleteConfirm { state, .. }) if !state.confirmed_selected)
    );
    let view = rendered(&state, 100);
    assert!(view.contains("[ Cancel ]") && view.contains("[ Delete branch ]"));
    assert!(git(p, &["branch", "--list", "feat/unmerged"]).contains("feat/unmerged"));
    press(&mut state, K::Enter, M::NONE);
    assert!(state.overlay.is_none());
    press(&mut state, K::F(6), M::NONE);
    assert!(matches!(
        state.overlay,
        Some(BranchOverlay::SwitchInPlace { .. })
    ));
    press(&mut state, K::Enter, M::NONE);
    assert!(matches!(
        state.selected_node().unwrap().home,
        BranchHome::Active { .. }
    ));
    press(&mut state, K::F(8), M::NONE);
    press(&mut state, K::Right, M::NONE);
    assert!(
        matches!(press(&mut state, K::Enter, M::NONE), BranchActionOutcome::Notice(s) if s.contains("checked out"))
    );
    assert!(git(p, &["branch", "--list", "feat/unmerged"]).contains("feat/unmerged"));
    for code in [
        K::F(4),
        K::F(5),
        K::F(6),
        K::F(7),
        K::F(8),
        K::Char('n'),
        K::Char('d'),
    ] {
        assert_eq!(
            state.handle_key(KeyEvent::new(code, M::NONE), true),
            BranchActionOutcome::Notice("Selection mode: inspection only".into())
        );
    }
    select(&mut state, "main");
    press(&mut state, K::F(6), M::NONE);
    assert_eq!(
        press(&mut state, K::Enter, M::NONE),
        BranchActionOutcome::RefreshAll
    );
    select(&mut state, "feat/unmerged");
    press(&mut state, K::F(8), M::NONE);
    assert!(matches!(
        state.overlay,
        Some(BranchOverlay::DeleteConfirm { .. })
    ));
    press(&mut state, K::Right, M::NONE);
    assert_eq!(
        press(&mut state, K::Enter, M::NONE),
        BranchActionOutcome::RefreshAll
    );
    assert!(git(p, &["branch", "--list", "feat/unmerged"]).is_empty());
}
#[test]
fn header_coords_resolves_branch_node_for_branches_screen() {
    let dir = repo();
    create(dir.path(), "topic", "main");
    let mut app = super::super::WorkspaceApp::new(
        Screen::Branches,
        None,
        dir.path().to_path_buf(),
        None,
        true,
    );
    assert!(app.branches.refresh_from_repo(dir.path()));
    select(&mut app.branches, "topic");
    press(&mut app.branches, K::Enter, M::NONE);
    // Removing access to the repository proves header projection performs no Git/disk work.
    std::fs::rename(dir.path().join(".git"), dir.path().join("hidden-git")).unwrap();
    app.refresh_header_coords();
    let line = app.header_coords.get().format_line(false, 160);
    assert!(line.contains(" ▸ topic"), "{line}");
}
#[test]
fn p4a3_wave3_designer_polish_red_witness() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().canonicalize().unwrap();
    for args in [
        vec!["init", "-q", "-b", "main"],
        vec![
            "-c",
            "user.name=T",
            "-c",
            "user.email=t@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "--allow-empty",
            "-qm",
            "init",
        ],
    ] {
        assert!(
            std::process::Command::new("git")
                .current_dir(&repo)
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    }
    let mut state = BranchesState::new(repo.clone());
    assert!(state.refresh_from_repo(&repo));
    let area = Rect::new(0, 0, 120, 26);
    let mut buf = Buffer::empty(area);
    let theme = Theme::new(
        crate::commands::tree::tui::theme::PaletteName::RosePine,
        crate::commands::tree::tui::theme::Tier::T3,
    );
    state.draw(area, &mut buf, &theme, UiLang::En);
    let rendered: String = (0..area.height)
        .map(|y| {
            (0..area.width)
                .map(|x| buf[(x, y)].symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        !rendered.contains("[+0/-0]"),
        "default/zero-delta branches must not render [+0/-0]:\n{rendered}"
    );
    assert!(
        rendered.contains("clean") && rendered.contains("remote"),
        "Branches bottom bar must include glyph legend:\n{rendered}"
    );
}

#[test]
fn switch_creation_records_two_level_tree_and_respects_explicit_base() {
    let dir = repo();
    let destinations = tempfile::tempdir().unwrap();
    let p = dir.path().canonicalize().unwrap();
    let switch = |cwd: &Path, name: &str, base: Option<&str>, create: bool| {
        vibe_wt::ops_switch::run_switch(
            cwd,
            &vibe_wt::WtEnv::empty(),
            &vibe_wt::ops_switch::SwitchOptions {
                target: name.into(),
                create,
                base: base.map(str::to_owned),
                path: Some(destinations.path().join(name)),
                no_init: true,
                no_cd: true,
                ..Default::default()
            },
        )
        .unwrap()
        .target_path
    };
    let first = switch(&p, "first", None, true);
    switch(&first, "second", None, true);
    switch(&first, "explicit", Some("main"), true);
    let oid = git(&p, &["rev-parse", "main"]);
    switch(&first, "from-oid", Some(&oid), true);
    git(&p, &["branch", "existing"]);
    switch(&first, "existing", None, false);
    let state = loaded(&p);
    let inv = state.inventory.as_ref().unwrap();
    for (name, parent) in [
        ("first", Some("main")),
        ("second", Some("first")),
        ("explicit", Some("main")),
        ("from-oid", None),
        ("existing", None),
    ] {
        let n = inv.nodes.iter().find(|n| n.name == name).unwrap();
        assert_eq!(
            n.parent_index.map(|i| inv.nodes[i].name.as_str()),
            parent,
            "{name}"
        );
    }
    let doc = vibe_wt::family::FamilyStore::new(&inv.common_dir)
        .read()
        .unwrap();
    assert_eq!(
        doc.branches["refs/heads/second"].merge_target.as_deref(),
        Some("refs/heads/first")
    );
}

#[test]
fn branch_polish_where_ellipsis_places_and_single_columns_bar() {
    let dir = repo();
    create(dir.path(), "topic", "main");
    let mut state = loaded(dir.path());
    state.places[0].label = "feat/dormant".into();
    state.places[0].branch = Some("hotfix/other".into());
    let view = rendered(&state, 180);
    assert!(view.contains("wt0  feat/dormant : hotfix/other"), "{view}");
    state.places[0].label = "hotfix/other".into();
    let view = rendered(&state, 180);
    assert!(view.contains("wt0  hotfix/other ★ active"), "{view}");
    assert!(!view.contains("hotfix/other : hotfix/other"));
    let node = &mut state.inventory.as_mut().unwrap().nodes[0];
    node.where_label = "open in wt0 (a-very-long-physical-place-name)".into();
    node.ahead_of_target = 2;
    assert!(!rendered(&state, 120).contains("[+2/-0]"));
    let view = rendered(&state, 120);
    assert!(view.contains("open in wt0 (a-very-long-physi…"), "{view}");
    assert!(!view.contains("[+0/-0]"));
    select(&mut state, "topic");
    state.columns_mode = true;
    state.tree_columns = 3;
    let view = rendered(&state, 80);
    assert!(
        view.lines()
            .next()
            .unwrap()
            .contains("Columns · main ▸ topic · Cols 3→2"),
        "{view}"
    );
    assert_eq!(view.matches("Columns ·").count(), 1);
    assert!(view.lines().nth(1).unwrap().starts_with('╭'), "{view}");
    let ascii = Theme::new(
        crate::commands::tree::tui::theme::PaletteName::RosePine,
        crate::commands::tree::tui::theme::Tier::T0,
    );
    assert_eq!(super::render::ellipsize("界界界界", 7, &ascii), "界界...");
}

#[test]
fn branch_delete_copy_is_human_and_names_merge_target_and_shelf() {
    let dir = repo();
    create(dir.path(), "topic", "main");
    let mut state = loaded(dir.path());
    select(&mut state, "topic");
    for (ahead, shelf, expected) in [
        (1, false, "1 commit is not merged into main"),
        (2, true, "2 commits are not merged into main"),
        (0, true, "No unmerged commits ahead of main"),
    ] {
        let node = state
            .inventory
            .as_mut()
            .unwrap()
            .nodes
            .iter_mut()
            .find(|n| n.name == "topic")
            .unwrap();
        node.ahead_of_target = ahead;
        node.has_shelf = shelf;
        node.shelf_summary = Some("2 modified files".into());
        press(&mut state, K::F(8), M::NONE);
        let view = rendered(&state, 120);
        assert!(view.contains(expected), "{view}");
        assert!(
            view.contains(if shelf {
                "Shelf: 2 modified files will be deleted too"
            } else {
                "No shelved changes"
            }),
            "{view}"
        );
        assert!(
            view.contains("A backup ref is kept. Ctrl+Z restores the branch."),
            "{view}"
        );
        assert!(!view.contains("backend") && !view.contains("shelf: false"));
        press(&mut state, K::Esc, M::NONE);
    }
}
#[test]
fn g4a_frozen_branch_tree_and_graph_exports_exist() {
    use super::super::branch_tree::{BranchTreeGroup, BranchTreeItem, BranchTreeModel};
    use super::super::log::graph::{GraphCommitInput, GraphLayouter, GraphRow};
    let mut layouter = GraphLayouter::new();
    let rows: Vec<GraphRow> = layouter.push_batch(&[GraphCommitInput {
        oid: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
        parents: vec![],
    }]);
    assert_eq!(rows.len(), 1);
    let model = BranchTreeModel::from_items(vec![BranchTreeItem {
        id: "refs/tags/v1.0.0".into(),
        group: BranchTreeGroup::Tags,
        label: "v1.0.0".into(),
        badge: None,
        delta: None,
        where_label: "aaaaaaa".into(),
        glyph_ascii: "t",
        glyph_unicode: "🏷",
        needs_alignment: false,
    }]);
    assert!(!model.is_empty());
}
