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
    assert!(Screen::Projects.is_stub() && Screen::Branches.is_stub());
    let _ = shell::handle(
        &Event::Key(KeyEvent::new(KeyCode::Char('0'), KeyModifiers::NONE)),
        &mut app,
    )?;
    assert_eq!(app.active, Screen::Settings);
    let snap = snapshot_headless(&mut app, 130, 26, &[])?;
    let lines: Vec<&str> = snap.lines().collect();
    assert!(lines[1].contains("1 Projects") && lines[1].contains("0 Settings"));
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
fn two_line_header_four_block_roles_t0_to_t3_and_projects_subrow() {
    use screens::ScreenBlock::*;
    for (block, role) in [
        (Projects, Role::Gold),
        (Worktrees, Role::Foam),
        (Packages, Role::Accent),
        (Settings, Role::Rose),
    ] {
        assert_eq!(block.role(), role);
    }
    let mut a = app(Screen::Files);
    for tier in [Tier::T0, Tier::T1, Tier::T2, Tier::T3] {
        a.theme = Theme::new(PaletteName::RosePine, tier);
        assert_eq!(a.chrome_height(), 2);
        let b = header(&mut a, 160);
        let text = row(&b, 1);
        assert!(text.contains(if tier == Tier::T0 { " | " } else { " │ " }));
        for (label, screen) in [
            ("1 Projects", Screen::Projects),
            ("3 Commit", Screen::Commit),
            ("8 Repos", Screen::Repos),
            ("0 Settings", Screen::Settings),
        ] {
            let x = text.find(label).map(|n| text[..n].chars().count()).unwrap() as u16;
            assert_eq!(b[(x, 1)].fg, a.theme.color(screen.block().role()));
            if screen == Screen::Commit {
                assert!(b[(x, 1)].modifier.contains(Modifier::DIM));
            }
        }
        let x = text
            .find("2 Files")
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
    a.mode = ShellMode::Zen;
    assert_eq!(a.chrome_height(), 0);
}
#[test]
fn four_layer_shift_digit_dispatch_and_foreign_punctuation_hint() -> Result<()> {
    let mut a = app(Screen::Files);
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
            assert_eq!(Some(a.active), Screen::from_shift_digit(d));
            assert!(a.physical_supported && !a.keyboard_hint_shown);
        }
    }
    a.active = Screen::Files;
    for expected in [
        Screen::Contribute,
        Screen::Projects,
        Screen::Bookmarks,
        Screen::Contribute,
    ] {
        press(&mut a, KeyCode::Char('1'), M::NONE)?;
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
        ('1', M::NONE, Screen::Contribute, 1),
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
        assert!(
            snap.lines()
                .nth(a.chrome_height() as usize)
                .unwrap()
                .contains(screen.stub_description(UiLang::En).unwrap())
        );
        assert!(
            snap.lines()
                .skip(a.chrome_height() as usize + 1)
                .all(|s| s.trim().is_empty())
        );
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
        "KeyboardAssistant",
        "TerminalKeyProbe",
    ] {
        assert!(items.iter().any(|i| i.subtitle.contains(chord)), "{chord}");
    }
    a.active = Screen::Settings;
    a.settings.as_mut().unwrap().open_page_focused(
        "vibe.prefs.appearance.keyboard",
        "vibe.ui.keyboard_hint_dismissed",
    );
    for code in [KeyCode::Enter, KeyCode::Char('a')] {
        press(&mut a, code, M::NONE)?;
        assert!(matches!(
            a.keyboard_modal,
            Some(KeyboardModal::Assistant(_))
        ));
        press(&mut a, KeyCode::Esc, M::NONE)?;
        assert!(a.keyboard_modal.is_none());
    }
    press(&mut a, KeyCode::Char('a'), M::NONE)?;
    press(&mut a, KeyCode::Char('a'), M::NONE)?;
    for c in ['@', '#', '!'] {
        press(&mut a, KeyCode::Char(c), M::NONE)?;
    }
    assert!(snapshot_headless(&mut a, 120, 26, &[])?.contains("Confirm: us"));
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
