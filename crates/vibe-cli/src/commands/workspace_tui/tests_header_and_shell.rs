#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

#[test]
fn p2b1_step0_header_blocks_and_plain_zero_settings() -> Result<()> {
    let mut app = WorkspaceApp::new(Screen::Files, None, PathBuf::from("/tmp/demo"), None, true);
    app.lang = UiLang::En;
    assert_eq!(Screen::Settings.digit(), '0');
    assert_eq!(Screen::Worktrees.digit(), '5');
    assert_eq!(Screen::Branches.block(), screens::ScreenBlock::Worktrees);
    assert!(!Screen::Projects.is_stub() && !Screen::Branches.is_stub());
    let _ = shell::handle(
        &Event::Key(KeyEvent::new(KeyCode::Char('0'), KeyModifiers::NONE)),
        &mut app,
    )?;
    assert_eq!(app.active, Screen::Settings);
    let snap = snapshot_headless(&mut app, 130, 26, &[])?;
    let lines: Vec<&str> = snap.lines().collect();
    assert!(
        lines[1].contains(&format!("{} Projects", Screen::Projects.digit()))
            && lines[1].contains(&format!("{} Settings", Screen::Settings.digit()))
    );
    Ok(())
}

use crate::commands::tree::tui::{
    settings::{keyboard_layout::EffectiveLayoutMap, physical_input::*},
    theme::{PaletteName, Role, Tier},
    ui::hit_map::HitTarget,
};
use KeyModifiers as M;
use ratatui_core::{style::Modifier, text::Span};
fn app(screen: Screen) -> WorkspaceApp {
    let mut app = WorkspaceApp::new(screen, None, "/tmp/demo".into(), None, true);
    app.lang = UiLang::En;
    app.layout_map = EffectiveLayoutMap::from_ids(&["us".into()], None);
    app.keyboard_prefs.hint_dismissed = false;
    app
}
fn press(app: &mut WorkspaceApp, code: KeyCode, mods: M) -> Result<()> {
    shell::handle(&Event::Key(KeyEvent::new(code, mods)), app).map(drop)
}
fn header(app: &mut WorkspaceApp, width: u16) -> Buffer {
    let area = Rect::new(0, 0, width, app.chrome_height());
    let mut buf = Buffer::empty(area);
    app.mouse.hits.clear();
    app.draw_chrome(area, &mut buf);
    buf
}
fn row(buf: &Buffer, y: u16) -> String {
    (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect()
}
#[test]
fn two_line_header_five_block_roles_t0_to_t3_and_projects_subrow() {
    use screens::ScreenBlock::*;
    let mut a = app(Screen::Files);
    for tier in [Tier::T0, Tier::T1, Tier::T2, Tier::T3] {
        a.theme = Theme::new(PaletteName::RosePine, tier);
        assert_eq!(a.chrome_height(), 2);
        let b = header(&mut a, 160);
        let text = row(&b, 1);
        assert!(text.contains(if tier == Tier::T0 { " | " } else { " │ " }));
        for (label, screen) in [
            ("Agents", Screen::Agents),
            ("Projects", Screen::Projects),
            ("Commit", Screen::Commit),
            ("Log", Screen::Log),
            ("Repos", Screen::Repos),
            ("Settings", Screen::Settings),
        ] {
            let x = text
                .find(&format!("{} {label}", screen.digit()))
                .map(|n| text[..n].chars().count())
                .unwrap() as u16;
            assert_eq!(
                b[(x, 1)].fg,
                match screen.block() {
                    Agents => a.theme.color(Role::Iris),
                    Projects => a.theme.color(Role::Gold),
                    Worktrees => a.theme.color(Role::Foam),
                    Packages => a.theme.block3_tab().fg.unwrap(),
                    Settings => a.theme.settings_tab().fg.unwrap(),
                }
            );
            if matches!(screen, Screen::Log | Screen::Commit) {
                assert!(!b[(x, 1)].modifier.contains(Modifier::DIM));
            }
        }
        let x = text
            .find(&format!("{} Files", Screen::Files.digit()))
            .map(|n| text[..n].chars().count())
            .unwrap() as u16;
        assert!(b[(x, 1)].modifier.contains(Modifier::BOLD));
    }
    for (ids, badge) in [("us", "⇧2"), ("fr-azerty", "é")] {
        a.active = Screen::Projects;
        a.layout_map = EffectiveLayoutMap::from_ids(&[ids.into()], None);
        assert_eq!(a.chrome_height(), 3);
        let b = header(&mut a, 160);
        assert!(row(&b, 2).contains(&format!("{badge} Bookmarks")));
    }
    for width in [0, 1, 9, 40, 63, 80, 100, 120] {
        let _ = header(&mut a, width);
    }
    a.mode = ShellMode::FullScreen;
    assert_eq!(a.chrome_height(), 0);
}
#[test]
fn four_layer_shift_digit_dispatch_and_foreign_punctuation_hint() -> Result<()> {
    let mut a = app(Screen::Projects);
    for d in 1..=3 {
        let seq = format!("\u{1b}[167:167:{};2u", b'0' + d);
        for hint in [
            parse_kitty_csi_u_physical_digit(&seq),
            from_win32_vk(0x30 + u16::from(d), true, false),
        ] {
            assert!(hint.is_some());
            let _ = shell::handle_with_hint(
                &Event::Key(KeyEvent::new(KeyCode::Char('§'), M::SHIFT)),
                hint,
                &mut a,
            )?;
            assert_eq!(Some(a.active), Screen::from_shift_digit(d, a.active));
            assert!(a.physical_supported && !a.keyboard_hint_shown);
        }
    }
    a.active = Screen::Files;
    for expected in [Screen::Projects, Screen::Bookmarks, Screen::Contribute] {
        press(&mut a, KeyCode::Char(Screen::Projects.digit()), M::NONE)?;
        assert_eq!(a.active, expected);
    }
    a.layout_map = EffectiveLayoutMap::from_ids(&["us".into(), "ru".into()], None);
    for (c, expected) in [
        ('@', Screen::Bookmarks),
        ('№', Screen::Contribute),
        ('!', Screen::Projects),
    ] {
        press(&mut a, KeyCode::Char(c), M::NONE)?;
        assert_eq!(a.active, expected);
    }
    a.physical_supported = false;
    press(&mut a, KeyCode::Char('§'), M::NONE)?;
    assert!(a.keyboard_hint_shown && a.flash.is_some());
    a.flash = None;
    press(&mut a, KeyCode::Char('§'), M::NONE)?;
    assert!(a.flash.is_none());
    press(&mut a, KeyCode::F(1), M::NONE)?;
    for c in "§!123".chars() {
        press(&mut a, KeyCode::Char(c), M::NONE)?;
    }
    assert_eq!(a.omni.search.query, "§!123");
    press(&mut a, KeyCode::Esc, M::NONE)?;
    for (code, mods, expected, y) in [
        ('0', M::NONE, Screen::Settings, 1),
        (Screen::Projects.digit(), M::NONE, Screen::Projects, 1),
        ('2', M::SHIFT, Screen::Bookmarks, 2),
    ] {
        let b = header(&mut a, 160);
        let target = HitTarget::Key(KeyCode::Char(code), mods);
        let x = (0..b.area.width)
            .find(|x| a.mouse.hits.hit(*x, y) == Some(target))
            .unwrap();
        use ratatui_crossterm::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
        let _ = shell::handle(
            &Event::Mouse(MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: x,
                row: y,
                modifiers: M::NONE,
            }),
            &mut a,
        )?;
        assert_eq!(a.active, expected);
    }
    Ok(())
}
#[test]
fn serde_contribute_backward_compat_and_stub_screens() -> Result<()> {
    for name in ["contribute", "contributions"] {
        assert_eq!(
            serde_json::from_value::<Screen>(serde_json::json!(name))?,
            Screen::Contribute
        );
    }
    assert_eq!(serde_json::to_value(Screen::Contribute)?, "contributions");
    for screen in Screen::ORDER.into_iter().filter(|s| s.is_stub()) {
        let mut a = app(screen);
        let snap = snapshot_headless(&mut a, 160, 20, &[])?;
        let rows: Vec<_> = snap
            .lines()
            .skip(a.chrome_height() as usize)
            .filter(|s| !s.trim().is_empty())
            .collect();
        assert_eq!(rows.len(), 1, "{snap}");
        assert_eq!(rows[0].trim(), screen.stub_description(UiLang::En).unwrap());
    }
    Ok(())
}
#[test]
fn o1_cached_header_coords_slot_anchor_relabel_swap_and_cursor_invariance() -> Result<()> {
    use slot_engine::SlotRootAnchor as A;
    let mut a = app(Screen::Worktrees);
    let common = PathBuf::from("/tmp/repo/.git");
    let path = PathBuf::from("/tmp/place-folder");
    let place = |label: &str| A::PlaceNode {
        common_dir: common.clone(),
        place_id: "wt2".into(),
        place_label: label.into(),
        branch: Some("topic".into()),
        path: path.clone(),
    };
    a.set_slot_header_anchor(Some(place("authoritative")));
    assert!(row(&header(&mut a, 160), 0).contains("authoritative : topic"));
    a.set_slot_header_anchor(Some(place("renamed")));
    assert!(row(&header(&mut a, 160), 0).contains("renamed : topic"));
    a.set_slot_header_anchor(Some(place("topic")));
    assert!(
        !a.header_coords
            .get()
            .format_line(false, 160)
            .contains("topic : topic")
    );
    let before = a.header_coords.get().clone();
    for k in [KeyCode::Down, KeyCode::Up] {
        press(&mut a, k, M::NONE)?;
    }
    assert_eq!(&before, a.header_coords.get());
    a.set_slot_header_anchor(Some(A::RepoRoot {
        common_dir: common.clone(),
        repo_name: "Repo".into(),
    }));
    assert_eq!(a.header_coords.get().repo_name, "Repo");
    assert!(a.header_coords.get().place_label.is_empty());
    a.dir_cache.insert(tui_store::dir_meta_cache::DirMeta {
        path: path.clone(),
        git_common_dir: Some(common.clone()),
        worktree_branch: Some("branch".into()),
        ..Default::default()
    });
    a.update_checkout_index();
    a.checkouts
        .set_place_label(path.clone(), "label\nclean".into());
    a.set_slot_header_anchor(Some(A::Directory {
        path: path.join("sub/界"),
    }));
    let coords = a.header_coords.get();
    assert_eq!(coords.repo_name, "repo");
    assert_eq!(coords.branch, "branch");
    assert_eq!(coords.rel_path, "sub/界");
    assert!(!coords.place_label.contains('\n'));
    let cached = coords.clone();
    a.checkouts = Default::default();
    let _ = header(&mut a, 160);
    assert_eq!(&cached, a.header_coords.get());
    for width in 0..60 {
        assert!(Span::raw(cached.format_line(false, width)).width() <= width);
    }
    assert!(!include_str!("chrome.rs").contains(".containing("));
    a.set_slot_header_anchor(Some(A::BranchNode {
        common_dir: common,
        full_ref: "refs/heads/topic".into(),
        name: "topic".into(),
    }));
    assert_eq!(a.header_coords.get().branch, "topic");
    Ok(())
}
#[test]
fn slot_screens_keep_f4_f9_f1_modifier_actions_and_settings_keyboard_modals() -> Result<()> {
    use keyboard_modal::KeyboardModal;
    use search_everywhere::{Action, Target};
    let mut a = app(Screen::Branches);
    for screen in [Screen::Files, Screen::Worktrees, Screen::Branches] {
        a.active = screen;
        for key in [KeyCode::F(4), KeyCode::F(9)] {
            press(&mut a, key, M::NONE)?;
            assert_eq!(a.active, screen);
            press(&mut a, KeyCode::Esc, M::NONE)?;
        }
    }
    let items = quick_actions::items(&a);
    for chord in [
        "Shift+F3",
        "Shift+F6",
        "Shift+F8",
        "Alt+>",
        "Alt+<",
        "Ctrl+\\",
        "Shift+1",
        "Shift+2",
        "Shift+3",
        "Settings · Keyboard → Terminal keys",
        "?",
    ] {
        assert!(items.iter().any(|i| i.subtitle.contains(chord)), "{chord}");
    }
    a.active = Screen::Settings;
    a.settings.as_mut().unwrap().open_page_focused(
        "vibe.prefs.appearance.keyboard",
        "vibe.ui.keyboard_hint_dismissed",
    );
    press(&mut a, KeyCode::Enter, M::NONE)?;
    assert!(matches!(
        a.keyboard_modal,
        Some(KeyboardModal::Assistant(_))
    ));
    press(&mut a, KeyCode::Esc, M::NONE)?;
    assert!(a.keyboard_modal.is_none());
    press(&mut a, KeyCode::Char('a'), M::NONE)?;
    assert!(a.keyboard_modal.is_none());
    // Apply resets focus to the first text field. Return to the non-text row.
    a.settings.as_mut().unwrap().open_page_focused(
        "vibe.prefs.appearance.keyboard",
        "vibe.ui.keyboard_hint_dismissed",
    );
    press(&mut a, KeyCode::Enter, M::NONE)?;
    press(&mut a, KeyCode::Char('a'), M::NONE)?;
    for c in ['@', '#', '!'] {
        press(&mut a, KeyCode::Char(c), M::NONE)?;
    }
    let snapshot = snapshot_headless(&mut a, 120, 26, &[])?;
    assert!(snapshot.contains("Confirm: us"), "{snapshot}");
    press(&mut a, KeyCode::Esc, M::NONE)?;
    press(&mut a, KeyCode::Char('t'), M::NONE)?;
    press(&mut a, KeyCode::F(6), M::SHIFT)?;
    assert!(matches!(&a.keyboard_modal,Some(KeyboardModal::KeyProbe(p)) if p.received("Shift+F6")));
    press(&mut a, KeyCode::Esc, M::NONE)?;
    a.purpose = Purpose::SelectWorktree {
        originating_common: "/tmp/demo/.git".into(),
        selected: None,
    };
    assert!(!a.allow_action(&Action::KeyboardAssistant));
    assert!(!a.allow_action(&Action::SlotRelabel));
    assert!(!a.allow_action(&Action::SlotPurge));
    assert!(a.allow_action(&Action::TerminalKeyProbe));
    assert!(a.allow_action(&Action::SlotMoreColumns));
    assert!(
        !quick_actions::items(&a)
            .iter()
            .any(|i| i.target == Target::Action(Action::KeyboardAssistant))
    );
    let _ = quick_actions::run(&mut a, Action::KeyboardAssistant)?;
    assert!(a.keyboard_modal.is_none());
    let _ = quick_actions::run(&mut a, Action::TerminalKeyProbe)?;
    assert!(matches!(a.keyboard_modal, Some(KeyboardModal::KeyProbe(_))));
    Ok(())
}

#[test]
fn keyboard_l1_writer_preserves_other_keys_and_rejects_non_keyboard_keys() -> Result<()> {
    use crate::commands::tree::tui::settings::ui_prefs::*;
    let tmp = tempfile::tempdir()?;
    let mut paths = crate::commands::prefs::load(tmp.path())?.paths;
    paths.l1 = tmp.path().join("user.toml");
    paths.l2 = tmp.path().join("project.toml");
    paths.l3 = tmp.path().join("local.toml");
    std::fs::write(&paths.l1, "[vibe.ui]\nlanguage='ru'\n")?;
    set_keyboard_pref_key(&paths, KEYBOARD_LAYOUTS, "us,ru".into())?;
    set_keyboard_pref_key(&paths, KEYBOARD_CUSTOM_SHIFT_DIGITS, "!@界".into())?;
    let raw = std::fs::read_to_string(&paths.l1)?;
    assert!(raw.contains("language") && raw.contains("us,ru") && raw.contains("!@界"));
    assert!(set_keyboard_pref_key(&paths, "vibe.ui.language", "en".into()).is_err());
    assert_eq!(std::fs::read_to_string(&paths.l1)?, raw);
    assert!(!paths.l2.exists() && !paths.l3.exists());
    Ok(())
}

#[test]
fn p2b4_combined_shell_f4_f9_shift_menu_and_live_relabel_header_coords() -> Result<()> {
    use slot_engine::actions::{ActionContext, resolve_actions};
    use slot_engine::{SlotKind, SlotRootAnchor as A};
    let mut a = app(Screen::Worktrees);
    a.purpose = Purpose::SelectWorktree {
        originating_common: "/tmp/demo/.git".into(),
        selected: None,
    };
    press(&mut a, KeyCode::F(9), M::NONE)?;
    assert_eq!(a.active, Screen::Worktrees);
    assert!(snapshot_headless(&mut a, 160, 50, &[])?.contains("Projects"));
    press(&mut a, KeyCode::Esc, M::NONE)?;
    press(&mut a, KeyCode::F(4), M::NONE)?;
    assert_eq!(a.active, Screen::Worktrees);
    assert!(snapshot_headless(&mut a, 160, 50, &[])?.contains("inspection only"));
    assert!(a.foreground.is_none() && !a.jobs_open());
    a.purpose = Purpose::Browse;
    for (screen, menu) in [
        (Screen::Worktrees, 2),
        (Screen::Files, 2),
        (Screen::Files, 9),
    ] {
        for (digit, target) in [
            ('1', Screen::Projects),
            ('2', Screen::Bookmarks),
            ('3', Screen::Contribute),
        ] {
            a.navigate(screen, NavIntent::Plain);
            press(&mut a, KeyCode::F(menu), M::NONE)?;
            if screen == Screen::Files {
                // Slot is the final entry in both Files menus.
                press(&mut a, KeyCode::Up, M::NONE)?;
                press(&mut a, KeyCode::Enter, M::NONE)?;
            }
            let index = resolve_actions(ActionContext::default())
                .iter()
                .position(|item| item.id.key() == KeyEvent::new(KeyCode::Char(digit), M::SHIFT))
                .expect("Shift digit action in unified menu");
            for _ in 0..index {
                press(&mut a, KeyCode::Down, M::NONE)?;
            }
            press(&mut a, KeyCode::Enter, M::NONE)?;
            assert_eq!(a.active, target, "{screen:?} F{menu} Shift+{digit}");
        }
    }
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().join("main");
    let leaf = tmp.path().join("leaf");
    std::fs::create_dir(&root)?;
    let git = |args: &[&str]| -> Result<()> {
        let output = std::process::Command::new("git")
            .arg("-C")
            .arg(&root)
            .args([
                "-c",
                "user.name=Tester",
                "-c",
                "user.email=test@example.invalid",
            ])
            .args(args)
            .output()?;
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        Ok(())
    };
    git(&["init", "-qb", "main"])?;
    git(&["commit", "--allow-empty", "-qm", "base"])?;
    git(&["worktree", "add", "-qb", "topic", leaf.to_str().unwrap()])?;
    let mut a = WorkspaceApp::new(Screen::Worktrees, None, root.clone(), None, true);
    a.lang = UiLang::En;
    a.worktree_prefs.default_view =
        crate::commands::tree::tui::settings::ui_prefs::WorktreeViewMode::List;
    a.worktree_prefs.right_pane_visible = true;
    a.refresh_worktrees(Some((root.join(".git"), leaf.clone())));
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while a.worktrees.pending_focus().is_some() || a.worktrees.checkouts().count() != 2 {
        a.probe_tick();
        assert!(
            std::time::Instant::now() < deadline,
            "inventory load timed out"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    snapshot_headless(&mut a, 160, 30, &[])?;
    assert!(matches!(
        a.worktrees.active_root_anchor(),
        A::RepoRoot { .. }
    ));
    press(&mut a, KeyCode::Enter, M::NONE)?;
    assert!(matches!(a.worktrees.active_root_anchor(), A::PlaceNode { path, .. } if path == &leaf));
    assert_eq!(
        a.header_coords.get().branch,
        "topic",
        "Enter must refresh cached coordinates"
    );
    press(&mut a, KeyCode::F(6), M::SHIFT)?;
    let old_label = a
        .worktrees
        .place_labels()
        .find(|(p, _)| p == &leaf)
        .map(|(_, l)| l)
        .unwrap_or_default();
    for _ in old_label.chars() {
        press(&mut a, KeyCode::Backspace, M::NONE)?;
    }
    for ch in "authoritative-new".chars() {
        press(&mut a, KeyCode::Char(ch), M::NONE)?;
    }
    press(&mut a, KeyCode::Enter, M::NONE)?;
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while a.header_coords.get().place_label != "authoritative-new" {
        a.probe_tick();
        assert!(
            std::time::Instant::now() < deadline,
            "relabel inventory refresh timed out"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(leaf.is_dir() && !tmp.path().join("authoritative-new").exists());
    snapshot_headless(&mut a, 160, 30, &[])?;
    let line = row(&header(&mut a, 160), 0);
    assert!(line.contains("authoritative-new : topic"));
    let coords = a.header_coords.get().clone();
    for code in [KeyCode::Up, KeyCode::Down] {
        press(&mut a, code, M::NONE)?;
        assert_eq!(a.header_coords.get(), &coords);
        assert_eq!(row(&header(&mut a, 160), 0), line);
    }
    for files in [false, true] {
        snapshot_headless(&mut a, 160, 30, &[])?;
        if files {
            press(&mut a, KeyCode::Tab, M::NONE)?;
            assert_eq!(a.header_coords.get().place_label, "authoritative-new");
        }
        let anchor = a.worktrees.active_root_anchor().clone();
        let state = a.worktrees.slot_state();
        let kind = if state.focus == 0 {
            state.left.kind
        } else {
            state.right.kind
        };
        assert_eq!(
            kind,
            if files {
                SlotKind::Files
            } else {
                SlotKind::Places
            }
        );
        let coords = a.header_coords.get().clone();
        press(&mut a, KeyCode::Char('u'), M::CONTROL)?;
        assert_eq!(a.worktrees.active_root_anchor(), &anchor);
        assert_eq!(a.header_coords.get(), &coords);
        assert_eq!(a.test_files_focus(), files);
    }
    snapshot_headless(&mut a, 160, 30, &[])?;
    press(&mut a, KeyCode::Tab, M::NONE)?;
    assert!(!a.test_files_focus());
    press(&mut a, KeyCode::Backspace, M::NONE)?;
    assert!(matches!(a.worktrees.active_root_anchor(), A::PlaceNode { path, .. } if path == &root));
    assert_eq!(a.header_coords.get().branch, "main");
    press(&mut a, KeyCode::Backspace, M::NONE)?;
    assert!(
        matches!(a.worktrees.active_root_anchor(), A::RepoRoot { .. }),
        "{:?}",
        a.worktrees.active_root_anchor()
    );
    assert!(a.header_coords.get().place_label.is_empty());
    press(&mut a, KeyCode::F(3), M::SHIFT)?;
    assert_eq!(a.active, Screen::Files);
    assert_eq!(a.files.active_root(), leaf);
    assert_eq!(a.header_coords.get().place_label, "authoritative-new");
    assert!(row(&header(&mut a, 160), 0).contains("authoritative-new : topic"));
    let checkout = a.checkouts.containing(&leaf).unwrap();
    assert_eq!(
        a.checkouts.place_display_label(checkout),
        "authoritative-new"
    );
    Ok(())
}

#[test]
fn ascii_status_has_no_standalone_dot() {
    let mut a = app(Screen::Log);
    a.theme = Theme::new(PaletteName::MisanthropicDark, Tier::T0);
    for lang in [UiLang::En, UiLang::Ru] {
        a.lang = lang;
        for offline in [true, false] {
            a.offline = offline;
            let text = row(&header(&mut a, 120), 0);
            assert!(!text.contains(" . "), "{text}");
            assert!(text.contains(lang.tr("F1 Search", "F1 Поиск")));
            assert_eq!(
                text.contains(lang.tr("OFFLINE | F1", "АВТОНОМНО | F1")),
                offline,
                "{text}"
            );
        }
    }
}

#[test]
fn header_coordinates_never_end_in_a_separator() {
    let mut coords = header_coords::HeaderCoords {
        repo_name: "workspace".into(),
        place_label: "workspace".into(),
        branch: "main".into(),
        rel_path: "src".into(),
    };
    assert_eq!(coords.format_line(false, 60), " workspace ▸ main ▸ src");
    coords.place_label = "checkout".into();
    for ascii in [false, true] {
        for width in 1..=60 {
            let line = coords.format_line(ascii, width);
            assert!(!line.ends_with([' ', ':', '▸', '>']), "{width}: {line:?}");
        }
    }
}
