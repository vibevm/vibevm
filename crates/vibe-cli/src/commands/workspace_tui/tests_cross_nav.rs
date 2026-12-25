#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-WORKTREES");
use super::*;
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers as M};
use search_everywhere::Target;
use std::path::Path;
use tui_store::dir_meta_cache::DirMeta;
fn key(app: &mut WorkspaceApp, code: KeyCode, mods: M) -> Result<()> {
    let _ = shell::handle(&Event::Key(KeyEvent::new(code, mods)), app)?;
    Ok(())
}
fn select(app: &mut WorkspaceApp, target: &Target) -> Result<()> {
    key(app, KeyCode::F(1), M::NONE)?;
    assert!(app.omni.search.is_open());
    app.omni.search.selected = app
        .omni
        .search
        .matches
        .iter()
        .position(|m| &m.item.target == target)
        .expect("target in palette");
    Ok(())
}
fn project(path: &Path) -> Result<()> {
    std::fs::write(
        path.join("vibe.toml"),
        "[package]\ngroup='org.demo'\nname='example'\nversion='1.0.0'\nkind='feat'\nlicense='UPL-1.0'\n",
    )?;
    Ok(())
}
#[test]
fn wtw4_palette_resolves_checkouts_and_directories_without_losing_refused_queries() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().canonicalize()?;
    project(&root)?;
    let dir = root.join("普通目録");
    std::fs::create_dir(&dir)?;
    let common = root.join(".git");
    let wt = Target::Worktree {
        common_dir: common.clone(),
        path: root.clone(),
    };
    let plain = Target::Dir { path: dir.clone() };
    let vibe = Target::Dir { path: root.clone() };
    let mut app = WorkspaceApp::new(Screen::Files, None, root.clone(), None, true);
    app.dir_cache.insert(DirMeta {
        path: root.clone(),
        git_common_dir: Some(common),
        rainbow_slot: Some(2),
        worktree_branch: Some("界\nescape\u{1b}bad".into()),
        vibe_coord: Some("org.demo/example".into()),
        ..Default::default()
    });
    app.dir_cache.insert(DirMeta {
        path: dir.clone(),
        ..Default::default()
    });
    app.mode = ShellMode::FullScreen;
    select(&mut app, &wt)?;
    let item = app.omni.search.selected_item().unwrap();
    assert!(item.title.contains('界'));
    assert!(!item.title.chars().any(char::is_control));
    for kind in [KeyEventKind::Repeat, KeyEventKind::Release] {
        let mut k = KeyEvent::new(KeyCode::Enter, M::NONE);
        k.kind = kind;
        let _ = shell::handle(&Event::Key(k), &mut app)?;
        assert!(app.omni.search.is_open());
    }
    key(&mut app, KeyCode::Enter, M::NONE)?;
    assert_eq!((app.active, app.mode), (Screen::Worktrees, ShellMode::Full));
    select(&mut app, &wt)?;
    key(&mut app, KeyCode::Enter, M::ALT)?;
    assert_eq!(app.active, Screen::Tree);
    assert_eq!(app.root, root);
    select(&mut app, &plain)?;
    key(&mut app, KeyCode::Enter, M::ALT)?;
    assert!(app.omni.search.is_open());
    assert!(app.flash.is_some());
    assert_eq!(app.active, Screen::Tree);
    key(&mut app, KeyCode::Enter, M::NONE)?;
    assert_eq!(app.active, Screen::Files);
    select(&mut app, &vibe)?;
    key(&mut app, KeyCode::Enter, M::ALT)?;
    assert_eq!(app.active, Screen::Tree);
    Ok(())
}

#[test]
fn wtw4_palette_failed_project_and_unsupported_alternate_leave_context_intact() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().canonicalize()?;
    project(&root)?;
    let absent = root.join("absent");
    let mut app = WorkspaceApp::new(Screen::Files, None, root.clone(), None, true);
    app.open_project_in_tree(&root)?;
    app.mode = ShellMode::FullScreen;
    checkout(&mut app, &absent);
    let target = Target::Worktree {
        common_dir: absent.join(".git"),
        path: absent,
    };
    select(&mut app, &target)?;
    key(&mut app, KeyCode::Enter, M::ALT)?;
    assert_eq!(app.root, root);
    assert!(app.tree.is_some());
    assert_eq!(
        (app.active, app.mode),
        (Screen::Tree, ShellMode::FullScreen)
    );
    assert!(app.omni.search.is_open() && app.flash.is_some());
    let state = &mut app.omni.search;
    state.selected = state
        .matches
        .iter()
        .position(|m| m.item.target == Target::Action(search_everywhere::Action::ToggleShellMode))
        .unwrap();
    key(&mut app, KeyCode::Enter, M::ALT)?;
    assert!(app.omni.search.is_open());
    assert_eq!(app.mode, ShellMode::FullScreen);
    Ok(())
}

fn draw(app: &mut WorkspaceApp, w: u16, h: u16) -> (Buffer, String) {
    let area = Rect::new(0, 0, w, h);
    let mut buf = Buffer::empty(area);
    shell::draw(area, &mut buf, app);
    let text = buf.content.iter().map(|c| c.symbol()).collect();
    (buf, text)
}
fn checkout(app: &mut WorkspaceApp, root: &Path) {
    app.dir_cache.insert(DirMeta {
        path: root.into(),
        git_common_dir: Some(root.join(".git")),
        worktree_branch: Some("topic界".into()),
        rainbow_slot: Some(3),
        ..Default::default()
    });
    app.update_checkout_index();
}
#[test]
fn wtw4_chrome_badge_breadcrumb_hits_and_bilingual_zen_shortcut() -> Result<()> {
    use crate::commands::tree::tui::{
        theme::{PaletteName, Tier},
        ui::hit_map::HitTarget,
    };
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().canonicalize()?;
    project(&root)?;
    let mut app = WorkspaceApp::new(Screen::Worktrees, None, root.clone(), None, true);
    app.lang = UiLang::En;
    checkout(&mut app, &root);
    app.open_project_in_tree(&root)?;
    let focus = (root.join(".git"), root.clone());
    assert_eq!(
        app.tree_origin,
        Some(TreeOrigin::Worktrees {
            common_dir: focus.0.clone(),
            path: focus.1.clone()
        })
    );
    for (tier, crumb, badge) in [
        (
            Tier::T3,
            &format!("← {}", Screen::Worktrees.numbered(app.lang)),
            "▎⎇ topic界",
        ),
        (
            Tier::T0,
            &format!("<- {}", Screen::Worktrees.numbered(app.lang)),
            "| WT topic界",
        ),
    ] {
        app.tree.as_mut().unwrap().theme = Theme::new(PaletteName::RosePine, tier);
        let (buf, text) = draw(&mut app, 240, 26);
        assert!(text.contains(crumb), "{text}");
        assert!(text.contains(badge));
        let b = buf
            .content
            .iter()
            .take(240)
            .position(|c| c.symbol() == if tier == Tier::T0 { "|" } else { "▎" })
            .unwrap() as u16;
        assert_eq!(
            app.mouse.hits.hit(b, 0),
            Some(HitTarget::Key(KeyCode::Char('w'), M::ALT))
        );
        assert_eq!(
            Some(buf[(b, 0)].fg),
            app.tree
                .as_ref()
                .unwrap()
                .theme
                .worktree_accent(3, 0, &app.color_policy)
                .fg
        );
        let c = buf
            .content
            .iter()
            .take(240)
            .position(|c| c.symbol() == if tier == Tier::T0 { "<" } else { "←" })
            .unwrap() as u16;
        assert_eq!(
            app.mouse.hits.hit(c, 0),
            Some(HitTarget::Key(
                KeyCode::Char(Screen::Worktrees.digit()),
                M::ALT
            ))
        );
        let (_, tiny) = draw(&mut app, 9, 10);
        assert!(!tiny.contains(badge));
        assert!(
            (0..9)
                .all(|x| app.mouse.hits.hit(x, 0)
                    != Some(HitTarget::Key(KeyCode::Char('w'), M::ALT)))
        );
    }
    key(&mut app, KeyCode::Char(Screen::Worktrees.digit()), M::ALT)?;
    assert_eq!(app.worktrees.pending_focus(), Some(&focus));
    for mode in [ShellMode::Full, ShellMode::FullScreen] {
        for letter in ['w', 'ц'] {
            app.active = Screen::Tree;
            app.mode = mode;
            key(&mut app, KeyCode::Char(letter), M::ALT)?;
            assert_eq!((app.active, app.mode), (Screen::Worktrees, ShellMode::Full));
            assert_eq!(app.worktrees.pending_focus(), Some(&focus));
        }
    }
    Ok(())
}
#[test]
fn wtw4_missing_explicit_checkout_warns_after_inventory_arrives() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().canonicalize()?;
    assert!(
        std::process::Command::new("git")
            .arg("init")
            .arg("-q")
            .arg(&root)
            .status()?
            .success()
    );
    let mut app = WorkspaceApp::new(Screen::Tree, None, root.clone(), None, true);
    let missing = root.join("gone");
    assert!(app.navigate(
        Screen::Worktrees,
        NavIntent::FocusWorktree {
            common_dir: root.join(".git"),
            path: missing
        }
    ));
    let deadline = std::time::Instant::now() + Duration::from_secs(8);
    while app.worktrees.pending_focus().is_some() && std::time::Instant::now() < deadline {
        app.probe_tick();
        std::thread::sleep(Duration::from_millis(5));
    }
    let (_, text) = draw(&mut app, 200, 30);
    assert!(
        text.contains("Requested checkout is no longer live"),
        "{text}"
    );
    Ok(())
}
#[test]
fn wtw4_repo_jumps_use_real_version_dir_and_reject_nonlocal_rows() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().canonicalize()?;
    let registry = root.join("vibepacks");
    let pkg = registry.join("org.demo/example/v1.0.0");
    std::fs::create_dir_all(&pkg)?;
    project(&pkg)?;
    let mut app = WorkspaceApp::new(Screen::Files, None, root.clone(), None, true);
    app.active = Screen::Repos;
    app.repos = repos::ReposState::local_fixture(&registry)?;
    checkout(&mut app, &root);
    let (_, text) = draw(&mut app, 200, 30);
    assert!(text.contains("WT topic界"), "{text}");
    let jump = |app: &WorkspaceApp, c| {
        app.repos
            .local_jump(KeyEvent::new(KeyCode::Char(c), M::NONE))
    };
    assert!(
        matches!(jump(&app,'f'),Some((Screen::Files,NavIntent::OpenFiles{left,..})) if left==pkg)
    );
    key(&mut app, KeyCode::Enter, M::NONE)?;
    let (_, card) = draw(&mut app, 200, 36);
    assert!(card.contains("[f] Files"), "{card}");
    key(&mut app, KeyCode::Char('w'), M::NONE)?;
    assert_eq!(
        app.worktrees.pending_focus(),
        Some(&(root.join(".git"), root.clone()))
    );
    app.active = Screen::Repos;
    key(&mut app, KeyCode::Char('f'), M::NONE)?;
    assert_eq!(app.active, Screen::Files);
    Ok(())
}
#[test]
fn wtw4_contribute_managed_package_has_badge_and_local_jumps() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().canonicalize()?;
    let pkg = root.join("pkg");
    std::fs::create_dir(&pkg)?;
    project(&pkg)?;
    let mut app = WorkspaceApp::new(Screen::Contribute, None, root.clone(), None, true);
    app.contrib
        .store
        .managed_packages
        .push(serde_json::from_value(
            serde_json::json!({"id":"demo","path":pkg,"label":"demo"}),
        )?);
    app.contrib.store.sanitize();
    let layout = tui_store::TuiStoreLayout::from_settings_dir(tmp.path().join("settings"));
    app.contrib.store.save(&layout)?;
    app.contrib.activate(&layout);
    let area = app
        .contrib
        .store
        .areas
        .iter()
        .find(|a| a.package_ids.iter().any(|id| id == "demo"))
        .expect("managed package in Everything")
        .id
        .clone();
    assert!(app.contrib.focus(&area, Some("demo")));
    checkout(&mut app, &root);
    let (_, text) = draw(&mut app, 200, 34);
    assert!(text.contains("WT topic界"), "{text}");
    assert_eq!(
        app.contrib
            .handle(KeyEvent::new(KeyCode::Char('f'), M::NONE), app.lang),
        contrib::Outcome::OpenFiles(pkg)
    );
    key(&mut app, KeyCode::Char('f'), M::NONE)?;
    assert_eq!(app.active, Screen::Files);
    app.active = Screen::Contribute;
    key(&mut app, KeyCode::Char('w'), M::NONE)?;
    assert_eq!(
        app.worktrees.pending_focus(),
        Some(&(root.join(".git"), root.clone()))
    );
    Ok(())
}
