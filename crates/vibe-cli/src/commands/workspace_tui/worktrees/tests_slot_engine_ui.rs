#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::{tests_views::*, *};
use ratatui_crossterm::crossterm::event::{
    KeyCode as K, KeyEvent, KeyEventKind, KeyModifiers as M,
};

#[test]
fn p2b2_step0_worktrees_slot_engine_and_purge_modal_gate() {
    let mut a = app(3, true);
    let _ = a.worktrees.active_root_anchor();
    assert_eq!(
        a.worktrees.slot_state().left.kind,
        slot_engine::SlotKind::Places
    );
    assert_eq!(
        a.worktrees.slot_state().right.kind,
        slot_engine::SlotKind::Files
    );
    let repeat_purge = KeyEvent {
        kind: KeyEventKind::Repeat,
        ..KeyEvent::new(K::F(8), M::SHIFT)
    };
    let _ = a.worktree_key(repeat_purge);
    assert!(a.worktrees.dialog.is_none() && !a.jobs_open());
}

fn press(a: &mut WorkspaceApp, code: K, mods: M) {
    let _ = a.worktree_key(KeyEvent::new(code, mods));
}
fn text(b: Buffer) -> String {
    b.content.iter().map(|c| c.symbol()).collect()
}
#[test]
fn columns_view_sliding_chain_auto_clamp_and_narrow_fallback() {
    let mut a = app(5, true);
    a.theme = Theme::new(
        crate::commands::tree::tui::theme::PaletteName::RosePine,
        crate::commands::tree::tui::theme::Tier::T3,
    );
    a.purpose = Purpose::SelectWorktree {
        originating_common: "repo/.git".into(),
        selected: None,
    };
    a.worktree_prefs.default_view = View::List;
    press(&mut a, K::Char('v'), M::NONE);
    assert!(a.worktrees.columns_mode);
    a.worktrees.select(2);
    for cols in [2, 3] {
        a.worktree_prefs.tree_columns = cols;
        assert!(text(draw(&mut a, 120, 30)).contains('▌'));
    }
    assert!(text(draw(&mut a, 70, 30)).contains("Cols 3→2"));
    assert_eq!(a.worktree_prefs.tree_columns, 3);
    assert!(text(draw(&mut a, 58, 24)).contains("Tab: switch slot"));
    press(&mut a, K::Tab, M::NONE);
    draw(&mut a, 58, 24);
    assert!(a.worktrees.layout.places_rect.is_empty());
    assert_eq!(a.worktrees.layout.files_rect.width, 58);
    press(&mut a, K::Tab, M::NONE);
    for mods in [M::ALT, M::ALT | M::SHIFT] {
        press(&mut a, K::Char('<'), mods);
        assert_eq!(a.worktree_prefs.tree_columns, 2);
        press(&mut a, K::Char('>'), mods);
        assert_eq!(a.worktree_prefs.tree_columns, 3);
    }
    for expected in [View::Bricks, View::Treemap, View::List] {
        press(&mut a, K::Char('v'), M::NONE);
        assert_eq!(a.worktree_prefs.default_view, expected);
        assert!(!a.worktrees.columns_mode);
    }
}

#[test]
fn linked_files_slot_preserves_subdir_and_same_repo_refresh_preserves_entered_relabel_and_unlinked()
{
    use slot_engine::SlotRootAnchor as A;
    let tmp = tempfile::tempdir().unwrap();
    let left = tmp.path().join("left");
    let right = tmp.path().join("right");
    for p in [&left, &right] {
        std::fs::create_dir_all(p.join("src")).unwrap();
    }
    let mut a = app(2, true);
    let model = || {
        let mut m = tests_views::model(2, true);
        m.nodes[0].key.path = left.clone();
        m.nodes[1].key.path = right.clone();
        m.nodes[1].place_label = "label".into();
        m.nodes[1].branch = Some("topic".into());
        m
    };
    a.worktrees.install(model());
    a.worktrees.select(0);
    a.sync_embedded();
    a.embedded_files.retarget_left(left.join("src"));
    a.notify_embedded_navigated(left.clone(), left.join("src"));
    assert!(a.worktrees.dual.link.linked);
    a.worktrees.select(1);
    a.sync_embedded();
    assert_eq!(a.embedded_files.active_root(), right.join("src"));
    a.worktree_prefs.default_view = View::List;
    press(&mut a, K::Enter, M::NONE);
    let history = a.worktrees.active_slot().history.clone();
    let mut renamed = model();
    renamed.nodes[1].place_label = "renamed".into();
    a.worktrees.install(renamed);
    assert!(
        matches!(a.worktrees.active_root_anchor(), A::PlaceNode { place_label, branch, path, .. }
        if place_label == "renamed" && branch.as_deref() == Some("topic") && path == &right)
    );
    assert_eq!(a.worktrees.active_slot().history, history);
    press(&mut a, K::Char('y'), M::ALT);
    assert!(matches!(
        a.worktrees.active_root_anchor(),
        A::RepoRoot { .. }
    ));
    press(&mut a, K::Char('u'), M::ALT);
    assert!(
        matches!(a.worktrees.active_root_anchor(), A::PlaceNode { path, .. } if path == &right)
    );
    a.worktrees.install(model());
    assert!(matches!(
        a.worktrees.active_root_anchor(),
        A::PlaceNode { .. }
    ));
    let outside = tmp.path().join("outside");
    std::fs::create_dir(&outside).unwrap();
    a.embedded_files.retarget_left(outside.clone());
    a.notify_embedded_navigated(right.clone(), outside.clone());
    assert!(!a.worktrees.dual.link.linked);
    a.worktrees.install(model());
    a.sync_embedded();
    assert_eq!(a.embedded_files.active_root(), outside);
    assert!(
        matches!(&a.worktrees.dual.right.root_anchor, A::Directory { path } if path == &outside)
    );
    press(&mut a, K::F(3), M::NONE);
    assert!(a.worktrees.dual.link.linked);
    assert_eq!(a.embedded_files.active_root(), right);
}

#[test]
fn ctrl_u_swap_preserves_active_provider_focus_from_both_slots_and_b5_cycle() {
    let mut a = app(3, true);
    a.worktree_prefs.default_view = View::List;
    a.worktree_prefs.right_pane_visible = true;
    draw(&mut a, 120, 30);
    press(&mut a, K::Insert, M::NONE);
    a.worktrees.select(1);
    press(&mut a, K::Insert, M::NONE);
    assert_eq!(a.worktrees.dual.marks.ids().len(), 2);
    assert_eq!(a.worktrees.marked_roots(), ["id-000".to_owned()].into());
    a.worktrees.select(0);
    press(&mut a, K::Char('u'), M::CONTROL);
    assert_eq!(a.worktrees.dual.focus, 1);
    assert_eq!(a.worktrees.files_slot_index(), Some(0));
    assert!(!a.worktrees.is_files_focused());
    draw(&mut a, 120, 30);
    assert!(a.worktrees.layout.files_rect.x < a.worktrees.layout.places_rect.x);
    press(&mut a, K::Down, M::NONE);
    assert_eq!(a.worktrees.cursor(), Some(1));
    press(&mut a, K::F(8), M::NONE);
    assert!(!a.embedded_files.captures());
    press(&mut a, K::Tab, M::NONE);
    assert!(a.worktrees.is_files_focused());
    press(&mut a, K::Char('u'), M::CONTROL);
    assert_eq!(a.worktrees.dual.focus, 1);
    assert!(a.worktrees.is_files_focused());
    assert_eq!(a.worktrees.files_slot_index(), Some(1));
    a.embedded_files.visible_probe_requests(&mut a.prober);
    let file = a.embedded_files.root(0).join("file");
    a.embedded_files.apply_probe_updates(
        ProbeOwner::EmbeddedLeft,
        Update::Files(vec![(file, false)], false),
    );
    press(&mut a, K::F(8), M::NONE);
    assert!(a.embedded_files.captures());
    press(&mut a, K::Esc, M::NONE);
    a.set_embedded_focus(false);
    for _ in 0..8 {
        press(&mut a, K::Char('t'), M::CONTROL);
        assert!(
            !(a.worktrees.dual.left.kind == slot_engine::SlotKind::Files
                && a.worktrees.dual.right.kind == slot_engine::SlotKind::Files)
        );
    }
    assert_eq!(a.worktrees.dual.marks.ids().len(), 2);
    assert_eq!(a.worktrees.marked_roots().len(), 1);
}

fn git(path: &std::path::Path, args: &[&str]) {
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(path)
        .args([
            "-c",
            "user.name=Tester",
            "-c",
            "user.email=test@example.invalid",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
#[path = "tests_shortcuts.rs"]
mod tests_shortcuts;

fn live() -> (tempfile::TempDir, WorkspaceApp, PathBuf, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("main");
    let leaf = tmp.path().join("leaf");
    std::fs::create_dir(&root).unwrap();
    git(&root, &["init", "-qb", "main"]);
    std::fs::write(root.join("tracked"), b"preserved").unwrap();
    git(&root, &["add", "tracked"]);
    git(&root, &["commit", "--allow-empty", "-qm", "base"]);
    git(
        &root,
        &["worktree", "add", "-qb", "topic", leaf.to_str().unwrap()],
    );
    let mut a = WorkspaceApp::new(Screen::Worktrees, None, root.clone(), None, true);
    a.refresh_worktrees(Some((root.join(".git"), leaf.clone())));
    settle(&mut a);
    (tmp, a, root, leaf)
}
fn settle(a: &mut WorkspaceApp) {
    let end = std::time::Instant::now() + Duration::from_secs(10);
    loop {
        a.probe_tick();
        if a.worktrees.focus.is_none() && !a.worktrees.model.nodes.is_empty() {
            break;
        }
        assert!(std::time::Instant::now() < end);
        std::thread::sleep(Duration::from_millis(5));
    }
}
#[test]
fn quick_preview_space_properties_card_i_and_inline_relabel_shift_f6() {
    let (_tmp, mut a, _root, leaf) = live();
    press(&mut a, K::Char(' '), M::NONE);
    assert!(a.worktrees.dual.quick_preview);
    assert!(a.worktrees.preview_cache.as_ref().unwrap().report.is_some());
    press(&mut a, K::Char('i'), M::NONE);
    let r = Rect::new(0, 0, 120, 30);
    let mut buf = Buffer::empty(r);
    a.draw_slot_overlay(r, &mut buf);
    assert!(text(buf).contains("vwt relocate"));
    press(&mut a, K::Esc, M::NONE);
    press(&mut a, K::F(6), M::SHIFT);
    if let Some(modals::WorktreeOverlay::Relabel(_, label)) = &mut a.worktrees.overlay {
        *label = "new label".into();
    } else {
        panic!("missing relabel prompt");
    }
    press(&mut a, K::Enter, M::NONE);
    assert!(leaf.exists());
    let p = vibe_wt::inspect_place_quick_preview(&leaf, &vibe_wt::WtEnv::empty(), None).unwrap();
    assert_eq!(p.place_label, "new label");
    assert_eq!(p.branch.as_deref(), Some("topic"));
}

#[test]
fn clean_leaf_d_vs_dirty_unmerged_parent_and_purge_now_modal() {
    for (code, mods) in [(K::F(8), M::SHIFT), (K::Delete, M::SHIFT)] {
        let (_tmp, mut a, _root, leaf) = live();
        let k = KeyEvent {
            kind: KeyEventKind::Repeat,
            ..KeyEvent::new(code, mods)
        };
        let _ = a.worktree_key(k);
        assert!(a.worktrees.dialog.is_none());
        press(&mut a, code, mods);
        assert!(a.worktrees.dialog.is_some());
        a.lifecycle_event(&Event::Key(KeyEvent::new(K::Enter, M::NONE)));
        assert!(a.worktrees.dialog.is_none() && !a.jobs_open());
        assert!(leaf.exists());
    }
    for dirty in [true, false] {
        let (_tmp, mut a, _root, leaf) = live();
        if dirty {
            std::fs::write(leaf.join("dirty"), "keep").unwrap();
        } else {
            git(&leaf, &["commit", "--allow-empty", "-qm", "unmerged"]);
            a.refresh_worktrees(Some((
                a.worktrees.common_dir().unwrap().clone(),
                leaf.clone(),
            )));
            settle(&mut a);
        }
        press(&mut a, K::F(8), M::NONE);
        assert!(a.worktrees.dialog.is_some() && !a.jobs_open());
    }
    let (_tmp, mut a, root, leaf) = live();
    press(&mut a, K::Char('d'), M::NONE);
    assert!(a.worktrees.dialog.is_none());
    assert!(a.jobs_open());
    let end = std::time::Instant::now() + Duration::from_secs(10);
    while a.worktree_job_running() {
        a.poll_jobs();
        assert!(std::time::Instant::now() < end);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!leaf.exists());
    a.worktrees.seed_test_checkout(root);
    press(&mut a, K::Char('z'), M::CONTROL);
    assert!(
        matches!(&a.worktrees.overlay, Some(modals::WorktreeOverlay::Undo { state, op_id: Some(_), .. }) if !state.confirmed_selected)
    );
    press(&mut a, K::Enter, M::NONE);
    assert!(a.worktrees.overlay.is_none() && !leaf.exists());
    press(&mut a, K::Char('z'), M::CONTROL);
    press(&mut a, K::Left, M::NONE);
    press(&mut a, K::Enter, M::NONE);
    assert_eq!(std::fs::read(leaf.join("tracked")).unwrap(), b"preserved");
}

#[test]
fn files_host_slot_engine_columns_narrow_fallback_unified_menu_and_danger_modal() {
    use file_manager::{FileManagerAction, FileManagerMode, FileManagerWidget};
    let mut w = FileManagerWidget::new(
        FileManagerMode::DualPane,
        "/left".into(),
        Some("/right".into()),
    );
    let press = |w: &mut FileManagerWidget, code, mods| {
        w.handle(
            &Event::Key(KeyEvent::new(code, mods)),
            &mut Default::default(),
        )
    };
    let a = app(1, false);
    let draw = |w: &mut FileManagerWidget, width| {
        let r = Rect::new(0, 0, width, 24);
        let mut b = Buffer::empty(r);
        w.draw(
            r,
            &mut b,
            &a.theme,
            &a.color_policy,
            &a.dir_cache,
            UiLang::En,
        );
        text(b)
    };
    assert!(draw(&mut w, 58).contains("Tab: switch slot"));
    press(&mut w, K::Tab, M::NONE);
    assert_eq!(w.slot_state().focus, 1);
    for mods in [M::ALT, M::ALT | M::SHIFT] {
        press(&mut w, K::Char('>'), mods);
        assert!(draw(&mut w, 70).contains("Cols 3→2"));
        press(&mut w, K::Char('<'), mods);
        assert_eq!(w.slot_state().tree_columns, 2);
    }
    let before = w.slot_state().active_root_anchor().clone();
    press(&mut w, K::Char('u'), M::CONTROL);
    assert_eq!(w.slot_state().active_root_anchor(), &before);
    w.retarget_left("/a".into());
    w.retarget_left("/a/b".into());
    press(&mut w, K::Char('y'), M::ALT);
    assert_eq!(w.active_root(), std::path::Path::new("/a"));
    press(&mut w, K::Char('u'), M::ALT);
    assert_eq!(w.active_root(), std::path::Path::new("/a/b"));
    press(&mut w, K::F(2), M::NONE);
    for _ in 0..4 {
        press(&mut w, K::Down, M::NONE);
    }
    press(&mut w, K::Enter, M::NONE);
    assert!(draw(&mut w, 120).contains("Projects"));
    assert!(matches!(
        press(&mut w, K::Enter, M::NONE),
        Some(FileManagerAction::DispatchShellKey(K::Char('1'), M::SHIFT))
    ));
    w.visible_probe_requests(&mut Default::default());
    w.apply_probe_updates(
        ProbeOwner::FilesLeft,
        Update::Files(vec![("/a/b/file".into(), false)], false),
    );
    for (code, mods) in [
        (K::F(8), M::NONE),
        (K::F(8), M::SHIFT),
        (K::Delete, M::SHIFT),
    ] {
        press(&mut w, code, mods);
        assert!(w.captures());
        assert!(press(&mut w, K::Enter, M::NONE).is_none());
        assert!(!w.captures());
    }
}

#[test]
fn worktrees_f2_f9_unified_menu_virtual_places_history_undo_and_selector_gating() {
    let mut a = app(3, true);
    a.purpose = Purpose::SelectWorktree {
        originating_common: "repo/.git".into(),
        selected: None,
    };
    for key in [K::F(2), K::F(9)] {
        press(&mut a, key, M::NONE);
        assert!(a.worktrees.overlay.is_some());
        let r = Rect::new(0, 0, 120, 40);
        let mut b = Buffer::empty(r);
        a.draw_slot_overlay(r, &mut b);
        let text = text(b);
        assert!(text.contains("Projects"));
        assert!(text.contains("Unavailable in selector mode"));
        press(&mut a, K::Esc, M::NONE);
    }
    let _ = shell::handle(&Event::Key(KeyEvent::new(K::F(2), M::NONE)), &mut a).unwrap();
    assert!(a.worktrees.overlay.is_some());
    press(&mut a, K::Esc, M::NONE);
    for (code, mods) in [
        (K::F(4), M::NONE),
        (K::F(5), M::NONE),
        (K::F(6), M::NONE),
        (K::F(6), M::SHIFT),
        (K::F(8), M::NONE),
        (K::F(8), M::SHIFT),
        (K::Char('d'), M::NONE),
        (K::Char('m'), M::NONE),
        (K::Char('z'), M::CONTROL),
    ] {
        press(&mut a, code, mods);
        assert!(a.worktrees.dialog.is_none() && a.worktrees.overlay.is_none() && !a.jobs_open());
    }
    a.worktree_prefs.right_pane_visible = true;
    draw(&mut a, 120, 30);
    a.set_embedded_focus(true);
    for swap in [false, true] {
        if swap {
            press(&mut a, K::Char('u'), M::CONTROL);
        }
        for (code, mods) in [
            (K::F(4), M::NONE),
            (K::F(8), M::NONE),
            (K::Delete, M::SHIFT),
            (K::F(6), M::SHIFT),
            (K::Char('z'), M::CONTROL),
        ] {
            press(&mut a, code, mods);
            assert!(!a.embedded_files.captures() && !a.jobs_open());
        }
    }
    a.set_embedded_focus(false);
    press(&mut a, K::Char('\\'), M::CONTROL);
    assert!(matches!(
        a.worktrees.overlay,
        Some(modals::WorktreeOverlay::Virtual(_))
    ));
    press(&mut a, K::Esc, M::NONE);
    press(&mut a, K::Char('h'), M::ALT);
    assert!(matches!(
        a.worktrees.overlay,
        Some(modals::WorktreeOverlay::History(_))
    ));
    press(&mut a, K::Esc, M::NONE);
    press(&mut a, K::F(7), M::NONE);
    assert!(a.worktrees.selector_prompt.is_some());
}

#[test]
fn p3a3_step0_worktrees_polish_red_baseline() {
    let modal = crate::commands::tree::tui::ui::DangerModal::new(
        "Purge worktree permanently?",
        vec!["Branch: feat/billing".into()],
        "Git safety checks remain enabled",
        UiLang::En,
    )
    .with_buttons("[ Cancel ]", "[ Purge permanently ]");
    let mut buf = Buffer::empty(Rect::new(0, 0, 100, 26));
    modal.render(
        Rect::new(0, 0, 100, 26),
        &mut buf,
        &Theme::default(),
        &crate::commands::tree::tui::ui::DangerModalState::new(),
    );
    let rendered = text(buf);
    assert!(rendered.contains("Purge worktree permanently?"));
    assert!(rendered.contains("[ Cancel ]"));
    assert!(rendered.contains("[ Purge permanently ]"));
}

#[test]
fn designer_remark1_action_menu_below_header_three_columns_no_clipping() {
    let mut a = app(3, true);
    a.lang = UiLang::En;
    for (width, row) in [(120, 0), (100, 13), (80, 13)] {
        a.worktrees.overlay = Some(modals::WorktreeOverlay::Menu(row));
        let r = Rect::new(0, 0, width, 30);
        let mut b = Buffer::empty(r);
        a.draw_lifecycle(r, &mut b);
        let header = &b.content[..2 * width as usize];
        assert!(header.iter().all(|c| c.symbol() == " "));
        let rendered = text(b);
        assert!(rendered.contains("Actions · Worktrees"));
        assert!(rendered.contains("unlike MC F8 deletion"));
    }
    use file_manager::{FileManagerMode::DualPane, FileManagerWidget};
    let mut w = FileManagerWidget::new(DualPane, "/a".into(), Some("/b".into()));
    for code in [K::F(2), K::Down, K::Down, K::Down, K::Down, K::Enter] {
        let event = Event::Key(KeyEvent::new(code, M::NONE));
        w.handle(&event, &mut Default::default());
    }
    let r = Rect::new(0, 0, 120, 30);
    let mut b = Buffer::empty(r);
    w.draw(
        r,
        &mut b,
        &a.theme,
        &a.color_policy,
        &a.dir_cache,
        UiLang::En,
    );
    let rendered = text(b);
    assert!(rendered.contains("Actions · Files") && rendered.contains("F1 / Shift+Shift"));
    assert!(!rendered.contains("Проекты") && !rendered.contains("Файлы"));
}
#[test]
fn designer_remark2_columns_breadcrumb_and_left_overflow_indicator() {
    let mut a = app(3, true);
    a.theme = Theme::default();
    for (i, branch) in (0..).zip(["main", "feat/billing", "feat/billing-ui"]) {
        a.worktrees.model.nodes[i].branch = Some(branch.into());
        a.worktrees.model.nodes[i].label = branch.into();
    }
    a.worktrees.model.nodes[2].parent = Some(1);
    a.worktrees.model.nodes[0].children = vec![1];
    a.worktrees.model.nodes[1].children = vec![2];
    a.worktrees.select(2);
    a.worktrees.columns_mode = true;
    a.worktree_prefs.tree_columns = 2;
    let rendered = text(draw(&mut a, 120, 30));
    for expected in ["Columns · ‹ main ▸", "feat/billing-ui", "‹▌"] {
        assert!(rendered.contains(expected), "{rendered}");
    }
    a.worktree_prefs.tree_columns = 3;
    assert!(text(draw(&mut a, 70, 30)).contains("Cols 3→2"));
}
#[test]
fn designer_remark3_quick_preview_frame_sections_and_no_relocate_line() {
    let (_tmp, mut a, _root, leaf) = live();
    std::fs::write(leaf.join("tracked"), "changed").unwrap();
    git(&leaf, &["commit", "-qam", "preview change"]);
    a.refresh_place_preview();
    a.worktrees.dual.quick_preview = true;
    a.worktree_prefs.right_pane_visible = true;
    for columns in [false, true] {
        a.worktrees.columns_mode = columns;
        let rendered = text(draw(&mut a, 120, 30));
        for expected in [
            "Quick preview · topic",
            "vs main",
            "Recent commits",
            "Changes vs main",
            "Space / Esc: close",
        ] {
            assert!(rendered.contains(expected), "{rendered}");
        }
        assert!(!rendered.contains("vwt relocate"));
    }
    a.worktrees.overlay = Some(modals::WorktreeOverlay::Properties);
    let r = Rect::new(0, 0, 120, 30);
    let mut b = Buffer::empty(r);
    a.draw_lifecycle(r, &mut b);
    assert!(text(b).contains("vwt relocate"));
}
#[test]
fn designer_remark4_purge_danger_modal_compact_and_branch_labeled() {
    let (_tmp, mut a, _root, leaf) = live();
    a.lang = UiLang::En;
    press(&mut a, K::F(8), M::SHIFT);
    let r = Rect::new(0, 0, 120, 30);
    let mut b = Buffer::empty(r);
    a.draw_lifecycle(r, &mut b);
    let occupied = (0..30)
        .filter(|&y| (0..120).any(|x| b[(x, y)].symbol() != " "))
        .count();
    assert!(occupied < 16, "{occupied}");
    let rendered = text(b);
    for expected in [
        "Purge worktree permanently?",
        "Branch: topic",
        "[ Cancel ]",
        "[ Purge permanently ]",
    ] {
        assert!(rendered.contains(expected), "{rendered}");
    }
    a.lifecycle_event(&Event::Key(KeyEvent::new(K::Enter, M::NONE)));
    assert!(a.worktrees.dialog.is_none() && !a.jobs_open() && leaf.exists());
}
