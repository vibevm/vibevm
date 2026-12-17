specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;

#[test]
fn p3a2_step0_return_stack_and_header_polish_compile_red() {
    let mut stack = return_stack::NavReturnStack::default();
    let frame = return_stack::NavReturnFrame {
        screen: Screen::Worktrees,
        reason: return_stack::NavReturnReason::OpenInFiles,
        dual: None,
        filter: "pay".into(),
        columns_mode: true,
        common_dir: None,
        selected_path: None,
        selected_branch: Some("feat/billing".into()),
        files_left: None,
        files_right: None,
        files_focus: 0,
    };
    stack.push(frame.clone());
    assert_eq!(stack.pop(), Some(frame));
}

use crate::commands::tree::tui::ui::hit_map::HitTarget;
use ratatui_core::style::Modifier;
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers as M};
use return_stack::{MAX_RETURN_DEPTH, NavReturnFrame, NavReturnReason};

fn app() -> WorkspaceApp {
    let mut app = WorkspaceApp::new(Screen::Worktrees, None, "/tmp/demo".into(), None, true);
    app.lang = UiLang::En;
    app.theme = Theme::default();
    app
}

#[test]
fn return_stack_preserves_dual_slots_marks_filter_dedups_and_caps_depth() {
    use slot_engine::{DualSlotState, SlotRootAnchor, history::SlotViewKind};
    let mut app = app();
    assert!(app.return_stack.is_empty());
    assert_eq!(app.pop_return_frame(), None);
    let mut dual =
        DualSlotState::for_worktrees("/repo/.git".into(), "repo".into(), "/place".into());
    dual.left.enter_node(SlotRootAnchor::PlaceNode {
        common_dir: "/repo/.git".into(),
        place_id: "billing".into(),
        place_label: "Billing".into(),
        branch: Some("feat/billing".into()),
        path: "/place".into(),
    });
    dual.left.cursor = Some("billing".into());
    dual.right.enter_node(SlotRootAnchor::Directory {
        path: "/place/src".into(),
    });
    dual.right.cursor = Some("invoice.rs".into());
    dual.right.view_mode = SlotViewKind::Columns;
    dual.marks.toggle("billing");
    dual.marks.toggle("invoice.rs");
    dual.link.relative_subdir = "src".into();
    dual.focus = 1;
    dual.tree_columns = 3;
    let frame = NavReturnFrame {
        screen: Screen::Worktrees,
        reason: NavReturnReason::OpenInFiles,
        dual: Some(dual),
        filter: "pay".into(),
        columns_mode: true,
        common_dir: Some("/repo/.git".into()),
        selected_path: Some("/place/src/invoice.rs".into()),
        selected_branch: Some("feat/billing".into()),
        files_left: Some("/place/src".into()),
        files_right: Some("/repo/src".into()),
        files_focus: 1,
    };
    app.push_return_frame(frame.clone());
    app.push_return_frame(frame.clone());
    assert_eq!(app.return_stack.len(), 1);
    assert_eq!(app.return_stack.peek(), Some(&frame));
    let mut second = frame.clone();
    second.reason = NavReturnReason::SearchJump;
    second.filter = "invoice".into();
    app.push_return_frame(second.clone());
    app.push_return_frame(frame.clone());
    assert_eq!(
        app.return_stack.len(),
        3,
        "only consecutive duplicates collapse"
    );
    assert_eq!(app.pop_return_frame(), Some(frame.clone()));
    assert_eq!(app.pop_return_frame(), Some(second));
    assert_eq!(app.pop_return_frame(), Some(frame.clone()));
    assert!(app.return_stack.is_empty());
    assert_eq!(MAX_RETURN_DEPTH, 64);
    for i in 0..MAX_RETURN_DEPTH + 3 {
        let mut next = frame.clone();
        next.filter = i.to_string();
        app.push_return_frame(next);
    }
    assert_eq!(app.return_stack.len(), MAX_RETURN_DEPTH);
    for i in (3..MAX_RETURN_DEPTH + 3).rev() {
        let mut expected = frame.clone();
        expected.filter = i.to_string();
        assert_eq!(app.pop_return_frame(), Some(expected));
    }
    assert_eq!(app.pop_return_frame(), None);
    app.push_return_frame(frame);
    app.return_stack.clear();
    assert!(app.return_stack.is_empty());
    assert_eq!(app.return_stack.peek(), None);
}

#[test]
fn designer_remark5_stubs_never_expose_internal_campaign_ids() {
    assert!(!Screen::Commit.is_stub());
    assert!(Screen::Commit.stub_description(UiLang::En).is_none());
    assert!(!Screen::Log.is_stub());
    assert!(Screen::Log.stub_description(UiLang::En).is_none());
    for screen in [Screen::Projects, Screen::Bookmarks] {
        assert!(screen.is_stub());
        for lang in [UiLang::En, UiLang::Ru] {
            let description = screen.stub_description(lang).unwrap();
            for internal in ["vwt-", "2026", "Wave", "planned:"] {
                assert!(!description.contains(internal), "{description}");
            }
            assert!(description.contains(lang.tr("not available yet", "пока недоступно")));
        }
    }
}

fn row(buf: &Buffer, y: u16) -> String {
    (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect()
}

#[test]
fn designer_remark6_key_probe_is_single_language_and_highlights_received() {
    use keyboard_modal::KeyboardModal;
    let mut modal = KeyboardModal::key_probe();
    let KeyboardModal::KeyProbe(probe) = &mut modal else {
        unreachable!()
    };
    probe.record(KeyEvent::new(KeyCode::F(6), M::SHIFT), None);
    let theme = Theme::default();
    for lang in [UiLang::En, UiLang::Ru] {
        let area = Rect::new(0, 0, 120, 30);
        let mut buf = Buffer::empty(area);
        modal.draw(area, &mut buf, &theme, lang);
        let text = (0..area.height)
            .map(|y| row(&buf, y))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(text.contains(lang.tr(
            "Terminal Key Probe · Esc: close",
            "Проба клавиш терминала · Esc: закрыть",
        )));
        assert!(text.contains(lang.tr("received", "получено")));
        assert!(!text.contains(lang.tr("получено", "received")));
        for (needle, style) in [
            ("Shift+F6", theme.success().add_modifier(Modifier::BOLD)),
            ("Shift+F3", theme.text()),
            (lang.tr("Press each", "Нажмите"), theme.dim()),
            (lang.tr("Menu fallback", "Запасной способ"), theme.dim()),
        ] {
            let y = (0..area.height)
                .find(|y| row(&buf, *y).contains(needle))
                .unwrap();
            let line = row(&buf, y);
            let offset = line.find(needle).unwrap();
            let x = line[..offset].chars().count() as u16;
            assert_eq!(Some(buf[(x, y)].fg), style.fg);
            if needle == "Shift+F6" {
                assert!(buf[(x, y)].modifier.contains(Modifier::BOLD));
            }
        }
        let mut buf = Buffer::empty(area);
        KeyboardModal::assistant().draw(area, &mut buf, &theme, lang);
        let text = (0..area.height).map(|y| row(&buf, y)).collect::<String>();
        assert!(text.contains(lang.tr(
            "Keyboard Layout Assistant · Esc: close",
            "Помощник раскладки · Esc: закрыть",
        )));
    }
}

#[test]
fn designer_remarks7_and_8_narrow_active_tab_and_clear_top_right_pills() {
    let mut app = app();
    for width in [58, 120, 80] {
        let area = Rect::new(0, 0, width, 2);
        let mut buf = Buffer::empty(area);
        app.mouse.hits.clear();
        app.draw_chrome(area, &mut buf);
        let top = row(&buf, 0);
        assert!(!top.contains("FULL"));
        if width == 58 {
            let tabs = row(&buf, 1);
            assert!(tabs.contains("5 Worktrees") && tabs.contains('0'), "{tabs}");
            for digit in '0'..='9' {
                assert!((0..width).any(|x| app.mouse.hits.hit(x, 1)
                    == Some(HitTarget::Key(KeyCode::Char(digit), M::NONE))));
            }
        }
        if width >= 80 {
            assert!(top.contains("? Help") && top.contains("F1 Search"), "{top}");
        }
        assert_eq!(top.contains("F11 Full screen"), width >= 116);
        if width < 116 {
            assert!(!top.contains("F11"));
        }
        for code in [KeyCode::Char('?'), KeyCode::F(1), KeyCode::F(11)] {
            let found =
                (0..width).any(|x| app.mouse.hits.hit(x, 0) == Some(HitTarget::Key(code, M::NONE)));
            assert_eq!(found, code != KeyCode::F(11) || width >= 116);
        }
    }
}

#[test]
fn p3b2_step0_cross_tab_return_and_recover_compile_red() {
    let mut app = WorkspaceApp::new(
        Screen::Worktrees,
        None,
        PathBuf::from("/tmp/demo"),
        None,
        true,
    );
    let _ = search_everywhere::Action::WorktreeRecover;
    let _ = search_everywhere::Action::ReturnPrevious;
    assert!(!app.return_to_previous_frame());
}

fn press_return(app: &mut WorkspaceApp, code: KeyCode, mods: M) -> Result<()> {
    shell::handle(&Event::Key(KeyEvent::new(code, mods)), app).map(drop)
}

fn return_fixture(root: &std::path::Path) -> WorkspaceApp {
    let mut a = WorkspaceApp::new(Screen::Worktrees, None, root.into(), None, true);
    a.lang = UiLang::En;
    a.worktree_prefs.default_view =
        crate::commands::tree::tui::settings::ui_prefs::WorktreeViewMode::List;
    a.worktrees.seed_test_checkout(root.into());
    let mut frame = a
        .worktrees
        .capture_return_frame(NavReturnReason::OpenInFiles);
    frame.filter = "pay".into();
    frame.columns_mode = true;
    frame.dual.as_mut().unwrap().marks.toggle("marked-place");
    a.worktrees.restore_return_frame(&frame);
    a
}

#[test]
fn shift_f3_to_files_and_esc_or_alt_backspace_restores_worktrees_slots_marks_filter_and_columns()
-> Result<()> {
    let tmp = tempfile::tempdir()?;
    for (code, mods) in [(KeyCode::Esc, M::NONE), (KeyCode::Backspace, M::ALT)] {
        let mut a = return_fixture(tmp.path());
        press_return(&mut a, KeyCode::Enter, M::NONE)?;
        assert!(matches!(
            a.worktrees.active_root_anchor(),
            slot_engine::SlotRootAnchor::PlaceNode { .. }
        ));
        let before = a
            .worktrees
            .capture_return_frame(NavReturnReason::OpenInFiles);
        let coords = a.header_coords.get().clone();
        press_return(&mut a, KeyCode::F(3), M::SHIFT)?;
        assert_eq!(a.active, Screen::Files);
        assert_eq!(a.return_stack.len(), 1);
        assert_eq!(a.return_stack.peek(), Some(&before));
        // Disturb cached coordinates so the assertion proves return refreshed them.
        a.set_slot_header_anchor(Some(slot_engine::SlotRootAnchor::RepoRoot {
            common_dir: "/wrong/.git".into(),
            repo_name: "wrong".into(),
        }));
        press_return(&mut a, code, mods)?;
        assert_eq!(a.active, Screen::Worktrees);
        assert!(a.return_stack.is_empty());
        assert_eq!(
            a.worktrees
                .capture_return_frame(NavReturnReason::OpenInFiles),
            before
        );
        assert_eq!(a.header_coords.get(), &coords);
    }
    Ok(())
}

#[test]
fn backspace_at_repo_root_to_repos_and_esc_returns_exact_worktrees_context() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut a = return_fixture(tmp.path());
    assert!(matches!(
        a.worktrees.active_root_anchor(),
        slot_engine::SlotRootAnchor::RepoRoot { .. }
    ));
    let before = a
        .worktrees
        .capture_return_frame(NavReturnReason::AboveRepoToRepos);
    press_return(&mut a, KeyCode::Backspace, M::NONE)?;
    assert_eq!(a.active, Screen::Repos);
    assert_eq!(a.return_stack.peek(), Some(&before));
    press_return(&mut a, KeyCode::Esc, M::NONE)?;
    assert_eq!(a.active, Screen::Worktrees);
    assert!(a.return_stack.is_empty());
    assert_eq!(
        a.worktrees
            .capture_return_frame(NavReturnReason::AboveRepoToRepos),
        before
    );
    Ok(())
}

#[test]
fn f1_search_jump_single_push_no_push_on_return_previous_and_files_right_focus_roundtrip()
-> Result<()> {
    use search_everywhere::{Action, Target};
    let tmp = tempfile::tempdir()?;
    let left = tmp.path().to_path_buf();
    let distinct = left.join("right");
    std::fs::create_dir(&distinct)?;
    for right in [&left, &distinct] {
        let mut a = WorkspaceApp::new(Screen::Files, None, left.clone(), None, true);
        assert!(a.files.retarget_dual(left.clone(), right.clone()));
        a.files.set_focus_index(1);
        assert_eq!(a.files.focus_index(), 1);
        a.dir_cache.insert(tui_store::dir_meta_cache::DirMeta {
            path: left.clone(),
            git_common_dir: Some(left.join(".git")),
            worktree_branch: Some("topic".into()),
            ..Default::default()
        });
        press_return(&mut a, KeyCode::F(1), M::NONE)?;
        a.omni.search.selected = a
            .omni
            .search
            .matches
            .iter()
            .position(|m| {
                m.item.target
                    == Target::Worktree {
                        common_dir: left.join(".git"),
                        path: left.clone(),
                    }
            })
            .expect("checkout in F1 search");
        press_return(&mut a, KeyCode::Enter, M::NONE)?;
        assert_eq!(a.active, Screen::Worktrees);
        assert_eq!(a.return_stack.len(), 1);
        assert_eq!(
            a.return_stack.peek().unwrap().reason,
            NavReturnReason::FileToWorktree
        );
        let _ = quick_actions::run(&mut a, Action::ReturnPrevious)?;
        assert_eq!(a.active, Screen::Files);
        assert_eq!(a.files.focus_index(), 1);
        assert_eq!(
            (a.files.root(0), a.files.root(1)),
            (left.as_path(), right.as_path())
        );
        assert!(a.return_stack.is_empty());
        assert!(a.navigate(
            Screen::Worktrees,
            NavIntent::FocusWorktree {
                common_dir: left.join(".git"),
                path: left.clone()
            }
        ));
        let frame = a.return_stack.peek().cloned();
        let coords = a.header_coords.get().clone();
        a.files.set_busy_for_test();
        assert!(!a.return_to_previous_frame());
        assert_eq!(a.active, Screen::Worktrees);
        assert_eq!(a.return_stack.peek(), frame.as_ref());
        assert_eq!(a.header_coords.get(), &coords);
    }
    let mut a = WorkspaceApp::new(Screen::Files, None, left.clone(), None, true);
    let frame = a.capture_current_return_frame(NavReturnReason::SearchJump);
    a.push_return_frame(frame.clone());
    assert!(a.navigate(Screen::Settings, NavIntent::Plain));
    a.settings
        .as_mut()
        .unwrap()
        .open_page_focused("vibe.prefs.appearance.language", "vibe.ui.language");
    let _ = settings_screen::handle(&Event::Key(KeyEvent::new(KeyCode::Right, M::NONE)), &mut a)?;
    assert!(a.settings.as_ref().unwrap().has_unsaved_changes());
    assert!(!a.return_to_previous_frame());
    assert_eq!(a.active, Screen::Settings);
    assert_eq!(a.return_stack.peek(), Some(&frame));
    Ok(())
}

#[test]
fn quick_action_worktree_recover_healthy_and_missing_app_root_with_healthy_process_cwd()
-> Result<()> {
    use search_everywhere::Action;
    let tmp = tempfile::tempdir()?;
    let primary = tmp.path().join("primary");
    let linked = tmp.path().join("linked");
    std::fs::create_dir(&primary)?;
    let git = |args: &[&str]| -> Result<()> {
        let out = std::process::Command::new("git")
            .arg("-C")
            .arg(&primary)
            .args([
                "-c",
                "user.name=Tester",
                "-c",
                "user.email=test@example.invalid",
            ])
            .args(args)
            .output()?;
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        Ok(())
    };
    git(&["init", "-qb", "main"])?;
    git(&["commit", "--allow-empty", "-qm", "base"])?;
    git(&["worktree", "add", "-qb", "topic", linked.to_str().unwrap()])?;
    let cwd = std::env::current_dir()?;
    let mut a = WorkspaceApp::new(Screen::Worktrees, None, linked.clone(), None, true);
    a.lang = UiLang::En;
    let _ = quick_actions::run(&mut a, Action::WorktreeRecover)?;
    assert!(snapshot_headless(&mut a, 200, 30, &[])?.contains("Worktree directory is healthy"));
    a.refresh_worktrees(Some((primary.join(".git"), linked.clone())));
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while a.worktrees.common_dir().is_none() {
        a.probe_tick();
        assert!(
            std::time::Instant::now() < deadline,
            "inventory load timed out"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    std::fs::remove_dir_all(&linked)?;
    assert!(cwd.is_dir());
    let _ = quick_actions::run(&mut a, Action::WorktreeRecover)?;
    assert_eq!(a.root, primary);
    assert_eq!(std::env::current_dir()?, cwd);
    assert!(snapshot_headless(&mut a, 200, 30, &[])?.contains("Recovered to"));
    let mut unknown = WorkspaceApp::new(Screen::Worktrees, None, linked, None, true);
    unknown.lang = UiLang::En;
    let _ = quick_actions::run(&mut unknown, Action::WorktreeRecover)?;
    assert!(
        snapshot_headless(&mut unknown, 200, 30, &[])?
            .contains("Current worktree directory is missing")
    );
    assert_eq!(std::env::current_dir()?, cwd);
    Ok(())
}

#[test]
fn live_branches_tab_shell_routing_d4_snapshot_and_cross_tab_return() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().join("repo");
    let wt = tmp.path().join("wt1");
    std::fs::create_dir(&root)?;
    let git = |args: &[&str]| -> Result<()> {
        let output = std::process::Command::new("git")
            .current_dir(&root)
            .args(args)
            .output()?;
        anyhow::ensure!(
            output.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        Ok(())
    };
    git(&["init", "-b", "main"])?;
    git(&["config", "user.name", "Test User"])?;
    git(&["config", "user.email", "test@example.invalid"])?;
    git(&["commit", "--allow-empty", "-m", "initial"])?;
    git(&["checkout", "-b", "feat/shelved"])?;
    std::fs::write(root.join("only_shelved.txt"), "shelved-ok")?;
    git(&["add", "only_shelved.txt"])?;
    git(&["commit", "-m", "shelved content"])?;
    git(&["checkout", "main"])?;
    git(&["worktree", "add", "-b", "feat/active", wt.to_str().unwrap()])?;
    let mut app = WorkspaceApp::new(Screen::Worktrees, None, root, None, true);
    app.lang = UiLang::En;
    let press = |app: &mut WorkspaceApp, code, modifiers| -> Result<()> {
        let _ = shell::handle(&Event::Key(KeyEvent::new(code, modifiers)), app)?;
        Ok(())
    };
    let draw = |app: &mut WorkspaceApp| {
        let area = Rect::new(0, 0, 180, 40);
        let mut buf = Buffer::empty(area);
        shell::draw(area, &mut buf, app);
        (0..area.height)
            .map(|y| row(&buf, y))
            .collect::<Vec<_>>()
            .join("\n")
    };
    press(&mut app, KeyCode::Char('6'), M::NONE)?;
    assert_eq!(app.active, Screen::Branches);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while app.branches.is_loading() && std::time::Instant::now() < deadline {
        if !app.branches.poll() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
    assert!(
        app.branches.inventory.is_some(),
        "{:?}",
        app.branches.last_error
    );
    assert!(!Screen::Branches.is_stub());
    assert_eq!(Screen::Branches.stub_description(UiLang::En), None);
    let rendered = draw(&mut app);
    for expected in ["feat/active", "feat/shelved", "shelved"] {
        assert!(rendered.contains(expected), "{rendered}");
    }
    app.branches.selected_ref = Some("refs/heads/feat/shelved".into());
    press(&mut app, KeyCode::F(3), M::NONE)?;
    let rendered = draw(&mut app);
    assert!(
        rendered.contains("read-only · branch snapshot"),
        "{rendered}"
    );
    assert!(rendered.contains("only_shelved.txt"), "{rendered}");
    press(&mut app, KeyCode::Esc, M::NONE)?;
    assert!(app.branches.snapshot_viewer.is_none());
    press(&mut app, KeyCode::Enter, M::NONE)?;
    assert_eq!(app.header_coords.get().branch, "feat/shelved");
    press(&mut app, KeyCode::Char('/'), M::NONE)?;
    for c in "feat/".chars() {
        press(&mut app, KeyCode::Char(c), M::NONE)?;
    }
    press(&mut app, KeyCode::Enter, M::NONE)?;
    assert_eq!(app.branches.filter, "feat/");
    app.branches.selected_ref = Some("refs/heads/feat/active".into());
    press(&mut app, KeyCode::Insert, M::NONE)?;
    let before = app
        .branches
        .capture_return_frame(NavReturnReason::OpenInFiles);
    press(&mut app, KeyCode::F(3), M::SHIFT)?;
    assert_eq!(app.active, Screen::Files);
    assert_eq!(app.files.root(0), wt.as_path());
    assert_eq!(app.return_stack.peek(), Some(&before));
    // Disturb the inactive state so the return must restore the saved frame.
    app.branches.filter.clear();
    app.branches.dual.marks.clear();
    app.branches.selected_ref = None;
    press(&mut app, KeyCode::Esc, M::NONE)?;
    assert_eq!(app.active, Screen::Branches);
    assert_eq!(
        app.branches
            .capture_return_frame(NavReturnReason::OpenInFiles),
        before
    );
    let before = app
        .branches
        .capture_return_frame(NavReturnReason::BranchPlaceSwitch);
    press(&mut app, KeyCode::F(4), M::NONE)?;
    assert_eq!(app.active, Screen::Worktrees);
    assert_eq!(app.return_stack.peek(), Some(&before));
    app.branches.filter.clear();
    app.branches.dual.marks.clear();
    app.branches.selected_ref = None;
    press(&mut app, KeyCode::Backspace, M::ALT)?;
    assert_eq!(app.active, Screen::Branches);
    assert_eq!(
        app.branches
            .capture_return_frame(NavReturnReason::BranchPlaceSwitch),
        before
    );
    assert!(app.return_stack.is_empty());
    Ok(())
}
