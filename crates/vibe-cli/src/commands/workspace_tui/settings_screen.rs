#![deny(unsafe_code)]
//! Settings screen integration with the workspace shell.

use anyhow::Result;
use rat_salsa::Control;
use ratatui_crossterm::crossterm::event::Event;
use vibe_settings::resolver;

use super::{AppEvent, Screen, WorkspaceApp};
use crate::commands::prefs::tui::settings::{PAGE_KEYBOARD_TERMINAL_KEYS, canonical_page_id};
use crate::commands::prefs::tui::state::{PrefsApp, PrefsCtx};
use crate::commands::prefs::{self, tui};
use crate::commands::tree::tui::{settings::parse_palette, theme::Theme};

pub(super) fn activate(app: &mut WorkspaceApp) -> Result<()> {
    if app.settings.is_none() {
        let loaded = prefs::load(&app.root)?;
        let resolved = resolver::resolve(
            loaded.raw,
            &loaded.schema,
            toml::Table::new(),
            toml::Table::new(),
        );
        let mut settings = PrefsApp::new(
            resolved,
            loaded.schema,
            PrefsCtx::new(app.tree.is_some() || app.root.join(".vibe").is_dir()),
        );
        settings.bind_paths(loaded.paths.l1, loaded.paths.l2, loaded.paths.l3);
        settings.select_first();
        app.settings = Some(settings);
    } else if let Some(settings) = &mut app.settings {
        settings.refresh_inventory();
    }
    if let Some(settings) = &mut app.settings {
        settings.sync_mux();
        settings.focus_key = super::actions_catalog::sync::live_label(
            &app.user_keymap,
            &app.actions.keymap,
            "vibe.prefs",
            "focus",
            "Tab",
        );
        settings.lang = app.lang;
        settings.theme = Theme::new_with_syntax(
            parse_palette(Some(app.theme.palette_name())),
            app.theme.syntax_theme(),
            app.theme.tier(),
        );
        settings.agents.sync(&app.roster.pult.stage.settings);
    }
    Ok(())
}

pub(super) fn open_external_diff_setting(app: &mut WorkspaceApp) -> Result<()> {
    use crate::commands::tree::tui::settings::ui_prefs::DIFF_EXTERNAL_TOOL;
    if app.navigate(Screen::Settings, super::NavIntent::Plain) {
        activate(app)?;
        if let Some(settings) = &mut app.settings {
            settings.select_search_target("vibe.prefs.appearance.editor", Some(DIFF_EXTERNAL_TOOL));
        }
    }
    Ok(())
}

pub(super) fn handle(event: &Event, app: &mut WorkspaceApp) -> Result<Control<AppEvent>> {
    use ratatui_crossterm::crossterm::event::{KeyCode, KeyEventKind, KeyModifiers};
    let keyboard = app.local_action(event, "settings.keyboard");
    if app.settings.as_ref().is_some_and(|s| {
        s.form_focused
            && !s.captures_keys()
            && !s.has_unsaved_changes()
            && s.open_page.as_deref().map(canonical_page_id) == Some(PAGE_KEYBOARD_TERMINAL_KEYS)
    }) && let Some(action) = keyboard
    {
        let probe = action.name() == "keyboard.probe";
        if !probe && app.is_selector() {
            return Ok(app.inspection_only());
        }
        app.keyboard_modal = Some(if probe {
            super::keyboard_modal::KeyboardModal::key_probe()
        } else {
            super::keyboard_modal::KeyboardModal::assistant()
        });
        return Ok(Control::Changed);
    }
    if app.is_selector() && !matches!(event, Event::Key(k) if app.allow_tab_key(*k)) {
        return Ok(app.inspection_only());
    }
    let mapped;
    let native_key = app
        .settings
        .as_ref()
        .is_some_and(|s| s.form_focused && s.mux_page().is_some())
        || matches!(event,Event::Key(k) if k.modifiers.is_empty() && matches!(k.code,KeyCode::F(1|2|3|5|7|10)|KeyCode::PageUp|KeyCode::PageDown|KeyCode::Home|KeyCode::End));
    let event = if !native_key && !super::shell_dispatch::captures(app) {
        let Some(local) = app.local_event(event, "settings") else {
            return Ok(Control::Continue);
        };
        mapped = local;
        &mapped
    } else {
        event
    };
    let Some(settings) = &mut app.settings else {
        return Ok(Control::Continue);
    };
    if !settings.form_focused
        && !settings.captures_keys()
        && matches!(event, Event::Key(k) if k.code == KeyCode::Esc)
    {
        return Ok(Control::Continue);
    }
    if matches!(event, Event::Key(k) if k.kind == KeyEventKind::Press && k.code == KeyCode::Enter && k.modifiers == KeyModifiers::NONE)
        && settings.form_focused
        && !settings.captures_keys()
        && !settings.has_unsaved_changes()
    {
        match settings.open_page.as_deref() {
            Some("vibe.prefs.spot.cache") => {
                app.open_cache();
                return Ok(Control::Changed);
            }
            Some("vibe.prefs.spot.accounts") => {
                app.navigate(Screen::Network, super::NavIntent::Plain);
                return Ok(Control::Changed);
            }
            Some("vibe.prefs.spot.repositories" | "vibe.prefs.spot.packages") => {
                app.navigate(Screen::Repos, super::NavIntent::Plain);
                return Ok(Control::Changed);
            }
            _ => {}
        }
    }
    let git_mode = |s: &PrefsApp| s.form.as_ref()?.saved_git_mode().map(str::to_owned);
    let previous_mode = git_mode(settings);
    let dirty = settings.has_unsaved_changes();
    let result = tui::input::handle(event, settings)?;
    let stage = &mut app.roster.pult.stage;
    if settings.agents.flush(&mut stage.settings) {
        stage
            .requests
            .push_back(super::agents_stage::Request::SaveSettings);
    }
    let saved = dirty && !settings.has_unsaved_changes();
    // Clearing a repository override applies immediately, without a dirty draft.
    if previous_mode.is_some() && (saved || previous_mode != git_mode(settings)) {
        app.commit.refresh_settings();
    }
    app.lang = settings.lang;
    let sync_theme = |theme: &mut Theme| {
        let desired = &settings.theme;
        if theme.palette_name() != desired.palette_name()
            || theme.syntax_theme() != desired.syntax_theme()
            || theme.tier() != desired.tier()
        {
            *theme = Theme::new_with_syntax(
                parse_palette(Some(desired.palette_name())),
                desired.syntax_theme(),
                desired.tier(),
            );
        }
    };
    sync_theme(&mut app.theme);
    if let Some(tree) = &mut app.tree {
        sync_theme(&mut tree.theme);
    }
    if saved {
        let loaded = prefs::load(&app.root)?;
        let resolved = resolver::resolve(
            loaded.raw,
            &loaded.schema,
            Default::default(),
            Default::default(),
        );
        app.apply_editor_prefs(super::read_editor_prefs(&resolved));
        app.apply_worktree_prefs(super::read_ui_prefs(&resolved).1);
        app.keyboard_prefs =
            crate::commands::tree::tui::settings::ui_prefs::read_keyboard_prefs(&resolved);
        app.layout_map =
            crate::commands::tree::tui::settings::keyboard_layout::EffectiveLayoutMap::from_ids(
                &app.keyboard_prefs.layouts,
                app.keyboard_prefs.custom_shift_digits,
            );
    }
    Ok(match result {
        Control::Quit => {
            app.quit = true;
            Control::Quit
        }
        Control::Changed => Control::Changed,
        Control::Unchanged => Control::Unchanged,
        Control::Event(tui::AppEvent::Event(event)) => Control::Event(AppEvent::Terminal(event)),
        _ => Control::Continue,
    })
}

#[test]
fn embedded_mouse_respects_checkout_overrides_on_revisit() {
    use super::{NavIntent, prefs_effects_tests::World};
    use crate::{
        cli::{AgentModeArg, PrefsArgs, PrefsSetArgs, PrefsSubcommand},
        output,
    };
    use ratatui_core::{buffer::Buffer, layout::Rect};
    use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyEvent};
    use std::fs;
    use std::{path::PathBuf, process::Command};
    use vibe_settings::loader::load_layer;

    struct Live(PathBuf, PathBuf);
    impl Live {
        fn command(&self) -> Command {
            let mut cmd = Command::new(&self.0);
            cmd.env_remove("VIBEMUX_SETTINGS").arg("-S").arg(&self.1);
            cmd
        }
        fn run(&self, args: &[&str]) -> String {
            let out = self.command().args(args).output().unwrap();
            assert!(out.status.success(), "{args:?}: {out:?}");
            String::from_utf8(out.stdout).unwrap()
        }
    }
    impl Drop for Live {
        fn drop(&mut self) {
            let _ = self.command().arg("kill-server").output();
        }
    }
    fn press(app: &mut WorkspaceApp, key: K) {
        let _ = handle(&Event::Key(KeyEvent::from(key)), app).unwrap();
    }
    fn check_row(app: &WorkspaceApp, value: &str) {
        let s = app.settings.as_ref().unwrap();
        let area = Rect::new(0, 0, 80, 20);
        let mut buf = Buffer::empty(area);
        tui::vibemux_render::body(
            area,
            &mut buf,
            &s.vibemux,
            s.mux_page().unwrap(),
            &s.theme,
            crate::commands::tg_i18n::UiLang::En,
        );
        let rows = buf
            .content
            .chunks(80)
            .map(|row| row.iter().map(|c| c.symbol()).collect::<String>());
        let mouse = rows.into_iter().find(|r| r.contains("▸ Mouse")).unwrap();
        assert!(mouse.contains(&format!(" {value} ▾")), "{mouse}");
    }
    let binary = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/debug")
        .join(format!("vibemux{}", std::env::consts::EXE_SUFFIX));
    if !binary.is_file() {
        let mut cargo = Command::new(env!("CARGO"));
        cargo.args(["build", "--locked", "--offline", "-p", "vibemux"]);
        assert!(cargo.status().unwrap().success());
    }
    World::run(|World(root)| {
        fs::create_dir(root.join(".git")).unwrap();
        let set_off = |layer: &str| {
            let ctx = output::Context::from_flags(true, false, None, false, AgentModeArg::Auto);
            let args = PrefsSetArgs {
                key: "vibemux.mouse".into(),
                value: "false".into(),
                path: root.clone(),
                layer: Some(layer.into()),
            };
            prefs::run(
                &ctx,
                PrefsArgs {
                    command: Some(PrefsSubcommand::Set(args)),
                },
                true,
            )
            .unwrap();
        };
        set_off("L2");
        let paths = prefs::load(&root).unwrap().paths;
        let shared = fs::read(&paths.l2).unwrap();
        let mouse = |path: &std::path::Path| {
            load_layer(path)
                .unwrap()
                .get("vibemux")
                .and_then(|v| v.get("mouse")?.as_bool())
        };
        assert_eq!(mouse(&paths.l2), Some(false));
        assert!(!paths.l3.exists());
        let server = Live(binary, root.join("run/mux.sock"));
        server.run(&["start-server"]);
        let verify = |local: Option<bool>| {
            assert!(!paths.l1.exists());
            assert_eq!(fs::read(&paths.l2).unwrap(), shared);
            if let Some(on) = local {
                assert_eq!(mouse(&paths.l3), Some(on));
            }
            let actual = server.run(&["show-options", "-gv", "mouse"]);
            assert_eq!(
                actual.trim(),
                if local == Some(true) { "on" } else { "off" }
            );
        };
        verify(None);
        let mut app = WorkspaceApp::new(Screen::Repos, None, root.clone(), None, true);
        for visit in 0..2 {
            if visit == 1 {
                set_off("L3");
                verify(Some(false));
            }
            assert!(app.navigate(Screen::Settings, NavIntent::Plain));
            assert!(
                app.settings
                    .as_mut()
                    .unwrap()
                    .select_search_target("vibe.prefs.vibemux.appearance", None)
            );
            for k in [K::Home, K::Down, K::Down, K::Down, K::Down] {
                press(&mut app, k);
            }
            check_row(&app, "no");
            press(&mut app, K::Enter);
            check_row(&app, "yes");
            press(&mut app, K::F(2));
            verify(Some(true));
            if visit == 1 {
                press(&mut app, K::Enter);
                press(&mut app, K::F(2));
                verify(Some(false));
            }
            for layer in [&paths.l3, &paths.l1] {
                for key in [K::Delete, K::Tab, K::Enter, K::F(2)] {
                    press(&mut app, key);
                }
                assert_eq!(mouse(layer), None);
                if layer == &paths.l1 {
                    check_row(&app, "yes");
                    assert_eq!(server.run(&["show-options", "-gv", "mouse"]).trim(), "on");
                    break;
                }
                verify(None);
                check_row(&app, "no");
                if visit == 0 {
                    break;
                }
                fs::remove_file(&paths.l2).unwrap();
                set_off("L1");
            }
            press(&mut app, K::Esc);
            assert!(!app.settings.as_ref().unwrap().form_focused);
            assert!(app.navigate(Screen::Repos, NavIntent::Plain));
        }
    });
}

#[test]
fn native_agent_settings_save_and_revoke() -> Result<()> {
    use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyEvent, KeyModifiers};
    let root = tempfile::tempdir()?;
    let mut app = WorkspaceApp::new(Screen::Settings, None, root.path().into(), None, true);
    app.roster
        .pult
        .stage
        .settings
        .grants
        .insert("claude".into());
    activate(&mut app)?;
    assert!(
        app.settings
            .as_mut()
            .unwrap()
            .select_search_target("vibe.prefs.agents.delivery", None)
    );
    let press =
        |app: &mut WorkspaceApp, k| handle(&Event::Key(KeyEvent::new(k, KeyModifiers::NONE)), app);
    let _ = press(&mut app, K::Right)?;
    assert!(app.settings.as_ref().unwrap().has_unsaved_changes());
    assert_eq!(app.roster.pult.stage.settings.threshold, 32768);
    let _ = press(&mut app, K::F(2))?;
    assert_eq!(app.roster.pult.stage.settings.threshold, 65536);
    for k in [K::End, K::Enter, K::Tab, K::Enter] {
        let _ = press(&mut app, k)?;
    }
    assert!(app.roster.pult.stage.settings.grants.is_empty());
    Ok(())
}
#[test]
fn native_save_shortcut_and_save_on_leave_queue_once() -> Result<()> {
    use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyEvent, KeyModifiers};
    for keys in [vec![K::Char('a')], vec![K::Esc, K::Right, K::Enter]] {
        let root = tempfile::tempdir()?;
        let mut app = WorkspaceApp::new(Screen::Settings, None, root.path().into(), None, true);
        activate(&mut app)?;
        assert!(
            app.settings
                .as_mut()
                .unwrap()
                .select_search_target("vibe.prefs.agents.delivery", None)
        );
        for k in std::iter::once(K::Right).chain(keys) {
            let _ = handle(&Event::Key(KeyEvent::new(k, KeyModifiers::NONE)), &mut app)?;
        }
        let stage = &app.roster.pult.stage;
        assert_eq!(stage.settings.threshold, 65536);
        assert_eq!(
            stage
                .requests
                .iter()
                .filter(|r| matches!(r, super::agents_stage::Request::SaveSettings))
                .count(),
            1
        );
    }
    Ok(())
}
#[test]
fn workspace_root_escape_stays_and_q_quits() -> Result<()> {
    use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    let press = |code| Event::Key(KeyEvent::new(code, KeyModifiers::NONE));
    for screen in [
        Screen::Repos,
        Screen::Network,
        Screen::Contribute,
        Screen::Settings,
    ] {
        let root = tempfile::tempdir()?;
        let mut app = WorkspaceApp::new(screen, None, root.path().into(), None, true);
        if screen == Screen::Settings {
            activate(&mut app)?;
        }
        let result = super::shell::handle(&press(KeyCode::Esc), &mut app)?;
        assert!(!matches!(result, Control::Quit) && !app.quit, "{screen:?}");
        assert_eq!(app.active, screen);
        let result = super::shell::handle(&press(KeyCode::Char('q')), &mut app)?;
        assert!(matches!(result, Control::Quit), "{screen:?}");
    }
    Ok(())
}

#[test]
fn terminal_keys_open_assistant_and_probe_after_direct_or_legacy_navigation() -> Result<()> {
    use super::keyboard_modal::KeyboardModal;
    use crate::commands::prefs::tui::settings::{
        LEGACY_PAGE_APPEARANCE_KEYBOARD, PAGE_KEYBOARD_SHORTCUTS,
    };
    use crate::commands::tree::tui::settings::ui_prefs::{
        KEYBOARD_HINT_DISMISSED, KEYBOARD_LAYOUTS,
    };
    use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    let root = tempfile::tempdir()?;
    let mut app = WorkspaceApp::new(Screen::Settings, None, root.path().into(), None, true);
    activate(&mut app)?;
    let press = |code| Event::Key(KeyEvent::new(code, KeyModifiers::NONE));
    for id in [LEGACY_PAGE_APPEARANCE_KEYBOARD, PAGE_KEYBOARD_TERMINAL_KEYS] {
        let settings = app.settings.as_mut().unwrap();
        assert!(settings.select_search_target(id, Some(KEYBOARD_LAYOUTS)));
        assert_eq!(
            settings.open_page.as_deref(),
            Some(PAGE_KEYBOARD_TERMINAL_KEYS)
        );
        assert!(settings.captures_keys());
        assert!(settings.select_search_target(id, Some(KEYBOARD_HINT_DISMISSED)));
        let _ = handle(&press(KeyCode::Enter), &mut app)?;
        assert!(matches!(
            app.keyboard_modal.take(),
            Some(KeyboardModal::Assistant(_))
        ));
        let _ = handle(&press(KeyCode::Char('t')), &mut app)?;
        assert!(matches!(
            app.keyboard_modal.take(),
            Some(KeyboardModal::KeyProbe(_))
        ));
        let apply = press(KeyCode::Char('a'));
        assert_eq!(
            app.local_action(&apply, "settings").unwrap().name(),
            "apply"
        );
        assert!(matches!(handle(&apply, &mut app)?, Control::Changed));
        assert!(app.keyboard_modal.is_none());
    }
    assert!(
        app.settings
            .as_mut()
            .unwrap()
            .select_search_target(PAGE_KEYBOARD_SHORTCUTS, None)
    );
    let _ = handle(&press(KeyCode::Enter), &mut app)?;
    assert!(app.keyboard_modal.is_none());
    Ok(())
}

fn shortcuts_visible(app: &WorkspaceApp) -> bool {
    app.active == Screen::Settings
        && app.settings.as_ref().is_some_and(|s| {
            s.open_page.as_deref() == Some(tui::settings::PAGE_KEYBOARD_SHORTCUTS)
                && (s.form_focused || app.help.page.editing())
                && s.lint.is_none()
                && s.search.is_none()
                && s.unsaved_choice().is_none()
        })
}
pub(super) fn shortcuts_focused(app: &WorkspaceApp, event: &Event) -> bool {
    if !shortcuts_visible(app)
        || app.navigation_open()
        || app.jobs_open()
        || app.cache_open()
        || app.composer_open()
        || app.project_picker.is_some()
    {
        return false;
    }
    match event {
        Event::Mouse(_) if app.help.page.editing() => true,
        Event::Mouse(m) => app.help.page.contains(m.column, m.row),
        _ => app.settings.as_ref().is_some_and(|s| s.form_focused),
    }
}
pub(super) fn draw_shortcuts(
    area: ratatui_core::layout::Rect,
    buf: &mut ratatui_core::buffer::Buffer,
    app: &mut WorkspaceApp,
) {
    if !shortcuts_visible(app) {
        app.help.page = Default::default();
        return;
    }
    super::shortcuts_view::refresh(app, false);
    let left = if area.width < 72 {
        0
    } else {
        (area.width / 3).clamp(18, 34) + 1
    };
    let pane = ratatui_core::layout::Rect::new(
        area.x + left,
        area.y + 1,
        area.width - left,
        area.height.saturating_sub(4),
    );
    app.help.page.draw(pane, buf, &app.theme, app.lang);
    if app.help.page.reset_open() && area.height > 3 {
        let y = area.bottom() - 3;
        let msg = app.lang.tr(
            "Confirmation: dangerous action — Cancel focused by default",
            "Подтверждение: опасное действие — фокус по умолчанию на «Отмена»",
        );
        buf.set_stringn(
            area.x,
            y,
            format!("{msg:width$}", width = area.width as usize),
            area.width as usize,
            app.theme
                .role_fg(crate::commands::tree::tui::theme::Role::Love),
        );
    }
    // The shared table reserves its penultimate row for its standalone hints.
    // Settings owns the actions; keep only the persistence notice here.
    if !app.help.page.editing() && pane.width >= 12 && pane.height >= 8 {
        let y = pane.bottom() - 2;
        let width = usize::from(pane.width - 2);
        let notice = app.lang.tr("Saves immediately", "Сохраняется сразу");
        buf.set_stringn(
            pane.x + 1,
            y,
            format!("{notice:width$}"),
            width,
            app.theme.dim(),
        );
    }
}

#[test]
fn embedded_shortcuts_keep_notice_without_duplicate_actions() -> Result<()> {
    use crate::commands::{tg_i18n::UiLang, tree::tui::ui::hit_map::HitMap};
    use ratatui_core::{buffer::Buffer, layout::Rect};
    let root = tempfile::tempdir()?;
    let mut app = WorkspaceApp::new(Screen::Settings, None, root.path().into(), None, true);
    activate(&mut app)?;
    for lang in [UiLang::En, UiLang::Ru] {
        app.lang = lang;
        let settings = app.settings.as_mut().unwrap();
        settings.lang = lang;
        assert!(settings.select_search_target(tui::settings::PAGE_KEYBOARD_SHORTCUTS, None));
        let area = Rect::new(0, 0, 64, 24);
        let mut buf = Buffer::empty(area);
        tui::render::draw_with_hits(area, &mut buf, settings, &mut HitMap::default());
        draw_shortcuts(area, &mut buf, &mut app);
        let text: String = buf.content().iter().map(|c| c.symbol()).collect();
        assert!(
            text.contains(lang.tr("Saves immediately", "Сохраняется сразу")),
            "{text}"
        );
        assert_eq!(text.matches("F2:").count(), 1, "{text}");
        assert!(
            !text.contains(lang.tr("Enter Edit", "Enter правка")),
            "{text}"
        );
        assert!(text.ends_with(lang.tr("F10: Exit", "F10: Выход")));
    }
    Ok(())
}
