//! Screen tabs and input arbitration, shared by live and headless rendering.

use anyhow::Result;
use rat_salsa::Control;
use ratatui_core::{
    buffer::Buffer,
    layout::{Constraint, Direction, Layout, Rect},
};
use ratatui_crossterm::crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers};

use super::{AppEvent, Screen, UiLang, WorkspaceApp};
use crate::commands::tree::tui;

pub(super) fn draw(area: Rect, buf: &mut Buffer, app: &mut WorkspaceApp) {
    if app.active == Screen::Repos {
        app.repos.set_return_hint(
            app.tree
                .as_ref()
                .map(|t| t.tree.project.self_coord.as_str()),
        );
    }
    let regions = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Min(0)])
        .split(area);
    app.mouse.hits.clear();
    app.draw_chrome(regions[0], buf);
    let theme = app.tree.as_ref().map_or(&app.theme, |tree| &tree.theme);
    if app.active != Screen::Tree {
        buf.set_style(regions[1], theme.panel());
    }
    if captures(app) {
        app.mouse.hits.block(area);
    }
    match app.active {
        Screen::Tree => {
            if let Some(tree) = &mut app.tree {
                tui::render::draw_with_hits(regions[1], buf, tree, &mut app.mouse.hits)
            }
        }
        Screen::Network => {
            app.tg
                .draw_with_hits(regions[1], buf, theme, app.lang, &mut app.mouse.hits)
        }
        Screen::Repos => {
            app.repos
                .draw_with_hits(regions[1], buf, theme, app.lang, &mut app.mouse.hits);
            if app.repos.draw_editor_overlay(area, buf, theme, app.lang) {
                app.mouse.hits.block(area);
            }
        }
        Screen::Contribute => {
            app.contrib
                .draw_with_hits(regions[1], buf, theme, app.lang, &mut app.mouse.hits)
        }
        Screen::Settings => {
            if let Some(settings) = &mut app.settings {
                super::super::prefs::tui::render::draw_with_hits(
                    regions[1],
                    buf,
                    settings,
                    &mut app.mouse.hits,
                )
            }
        }
    }
    if app.project_picker.is_some() {
        app.mouse.hits.block(area);
    }
    app.draw_project_picker(area, buf);
    if app.composer_open() {
        app.mouse.hits.block(area);
    }
    app.draw_composer(area, buf);
    if app.navigation_open() {
        app.mouse.hits.block(area);
    }
    app.draw_navigation(area, buf);
    if app.cache_open() {
        app.mouse.hits.block(area);
    }
    app.draw_cache(area, buf);
    if app.help.open {
        app.mouse.hits.block(area);
    }
    app.help.draw(
        area,
        buf,
        &app.theme,
        app.lang,
        app.active,
        &mut app.mouse.hits,
    );
    if app.jobs_open() {
        app.mouse.hits.block(area);
    }
    let mut hits = std::mem::take(&mut app.mouse.hits);
    app.draw_jobs_with_hits(area, buf, &mut hits);
    app.mouse.hits = hits;
    if let Some(toast) = &app.flash
        && !toast.is_expired()
        && !area.is_empty()
    {
        app.mouse
            .hits
            .push(toast.pill(area), tui::ui::hit_map::HitTarget::DismissToast);
        toast.render(toast.pill(area), buf, &app.theme);
    }
}

pub(super) fn handle(event: &Event, app: &mut WorkspaceApp) -> Result<Control<AppEvent>> {
    if let Event::Mouse(mouse) = event
        && !app.jobs_open()
        && !app.cache_open()
        && !app.help.open
        && !app.navigation_open()
        && (app.composer_editor_mouse(*mouse)
            || (!app.composer_open()
                && app.active == Screen::Repos
                && app.repos.editor_mouse(*mouse)))
    {
        return Ok(
            if mouse.kind == ratatui_crossterm::crossterm::event::MouseEventKind::Moved {
                Control::Continue
            } else {
                Control::Changed
            },
        );
    }
    if let Some(result) = super::mouse::handle(event, app) {
        return result;
    }
    let double_shift = app.shift.observe(event, std::time::Instant::now());
    // Approval, editing and unsaved-change decisions keep their original Esc behavior.
    let normalized;
    let event = if let Event::Key(k) = event
        && k.modifiers == KeyModifiers::CONTROL
        && matches!(k.code, KeyCode::Char('w' | 'W'))
    {
        normalized = Event::Key(ratatui_crossterm::crossterm::event::KeyEvent {
            code: KeyCode::Esc,
            modifiers: KeyModifiers::NONE,
            ..*k
        });
        &normalized
    } else {
        event
    };
    if matches!(event, Event::Resize(..)) {
        app.mouse.hits.clear();
        return Ok(Control::Changed);
    }
    if let Some(result) = app.job_event(event) {
        return Ok(result);
    }
    if app.help.handle(event) {
        return Ok(Control::Changed);
    }
    if let Some(result) = app.cache_event(event) {
        return Ok(result);
    }
    if let Some(result) = app.composer_event(event)? {
        return Ok(result);
    }
    if let Some(result) = app.project_picker_event(event) {
        return Ok(result);
    }
    if let Event::Paste(text) = event
        && app.active == Screen::Contribute
        && app.contrib.paste(text)
    {
        return Ok(Control::Changed);
    }
    let captures = captures(app);
    if double_shift && !captures {
        let open = Event::Key(ratatui_crossterm::crossterm::event::KeyEvent::new(
            KeyCode::F(1),
            KeyModifiers::NONE,
        ));
        if let Some(result) = app.navigation_event(&open, false)? {
            return Ok(result);
        }
    }
    if let Some(result) = app.navigation_event(event, captures)? {
        return Ok(result);
    }
    if let Event::Key(key) = event {
        if key.kind == KeyEventKind::Release
            || (key.kind != KeyEventKind::Press && key.code == KeyCode::Enter)
        {
            return Ok(Control::Continue);
        }
        if key.kind == KeyEventKind::Press
            && key.code == KeyCode::Char('C')
            && !key
                .modifiers
                .intersects(KeyModifiers::ALT | KeyModifiers::CONTROL)
            && ((app.active == Screen::Network && !captures && app.tg.telegram_selected())
                || (app.active == Screen::Repos && app.repos.cache_shortcut_available()))
        {
            app.open_cache();
            return Ok(Control::Changed);
        }
        if !captures
            && key.kind == KeyEventKind::Press
            && key.code == KeyCode::Char('?')
            && !key
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        {
            app.help.open = true;
            return Ok(Control::Changed);
        }
        if !captures {
            if key.code == KeyCode::Char('o')
                && key.modifiers == KeyModifiers::CONTROL
                && matches!(
                    app.active,
                    Screen::Tree | Screen::Repos | Screen::Contribute
                )
            {
                app.project_picker = Some(Default::default());
                return Ok(Control::Changed);
            }
            let target = match (key.code, key.modifiers) {
                (KeyCode::Char('1'), KeyModifiers::NONE | KeyModifiers::ALT) => Some(Screen::Tree),
                (KeyCode::Char('2'), KeyModifiers::NONE | KeyModifiers::ALT) => Some(Screen::Repos),
                (KeyCode::Char('3'), KeyModifiers::NONE | KeyModifiers::ALT) => {
                    Some(Screen::Network)
                }
                (KeyCode::Char('4'), KeyModifiers::NONE | KeyModifiers::ALT) => {
                    Some(Screen::Contribute)
                }
                (KeyCode::Char('5'), KeyModifiers::NONE | KeyModifiers::ALT)
                | (KeyCode::F(9), KeyModifiers::NONE) => Some(Screen::Settings),
                (KeyCode::F(4), KeyModifiers::NONE) => Some(match app.active {
                    Screen::Tree => Screen::Repos,
                    Screen::Repos => Screen::Network,
                    Screen::Network => Screen::Contribute,
                    Screen::Contribute => Screen::Settings,
                    Screen::Settings if app.tree.is_some() => Screen::Tree,
                    Screen::Settings => Screen::Repos,
                }),
                _ => None,
            };
            if let Some(target) = target {
                if target != Screen::Settings
                    && app.active == Screen::Settings
                    && app
                        .settings
                        .as_ref()
                        .is_some_and(|settings| settings.has_unsaved_changes())
                {
                    app.flash = Some(crate::commands::tree::tui::ui::Toast::new(
                        app.lang.tr(
                            "Save or discard settings before switching",
                            "Сохраните или отмените изменения перед переходом",
                        ),
                        crate::commands::tree::tui::ui::ToastKind::Warning,
                        std::time::Duration::from_secs(4),
                    ));
                    return Ok(Control::Changed);
                }
                if target == Screen::Tree && app.tree.is_none() {
                    app.flash = Some(crate::commands::tree::tui::ui::Toast::new(
                        match app.lang {
                            UiLang::En => {
                                "No Vibe project in current directory · Ctrl+O: open project"
                            }
                            UiLang::Ru => {
                                "В текущей директории нет проекта Vibe · Ctrl+O: открыть проект"
                            }
                        },
                        crate::commands::tree::tui::ui::ToastKind::Warning,
                        std::time::Duration::from_secs(4),
                    ));
                } else {
                    app.flash = None;
                    if target == Screen::Contribute {
                        app.activate_contrib();
                    }
                    if target == Screen::Settings {
                        super::settings_screen::activate(app)?;
                    }
                    app.active = target;
                    if target == Screen::Network {
                        app.tg.activate();
                    }
                    if target == Screen::Repos {
                        app.repos.activate();
                    }
                }
                return Ok(Control::Changed);
            }
        }
        if app.active == Screen::Contribute {
            return app.contrib_key(*key);
        }
        if app.active == Screen::Settings {
            return super::settings_screen::handle(event, app);
        }
        if app.active == Screen::Network {
            use super::tg::Outcome;
            match app.tg.handle(*key, app.lang) {
                Outcome::None => {}
                Outcome::Quit => {
                    app.quit = true;
                    return Ok(Control::Quit);
                }
                Outcome::Jump(repo) => app.jump_to_repo(&repo),
                Outcome::CreateSpot(alias) => {
                    app.active = Screen::Repos;
                    app.repos.activate();
                    app.repos.create_for_account(&alias, app.lang);
                }
                Outcome::RepoToggle(repo, enabled) => {
                    if let Some(a) = app.repos.network_action(&repo, Some(enabled)) {
                        return Ok(app.submit(super::PendingAction::Repo(a)));
                    }
                    app.unavailable();
                }
                Outcome::RepoInfo(repo) => {
                    if let Some(a) = app.repos.network_action(&repo, None) {
                        return Ok(app.submit(super::PendingAction::Repo(a)));
                    }
                    app.unavailable();
                }
                Outcome::Action(a) => {
                    return Ok(app.submit(super::PendingAction::Tg(a)));
                }
            }
            return Ok(Control::Changed);
        }
        if app.active == Screen::Repos {
            let quit = app.repos.handle(*key, app.lang);
            if let Some(plan) = app.repos.take_copy_plan() {
                if let Some(layout) = &app.layout {
                    return Ok(app.submit(super::PendingAction::Copy(
                        layout.settings_dir().into(),
                        Box::new(plan),
                    )));
                }
                app.unavailable();
                return Ok(Control::Changed);
            }
            if let Some(batch) = app.repos.take_profile_batch() {
                return Ok(app.submit(super::PendingAction::ProfileBatch(batch)));
            }
            if let Some(action) = app.repos.take_action() {
                return Ok(app.submit(super::PendingAction::Repo(action)));
            }
            if quit {
                app.quit = true;
                return Ok(Control::Quit);
            }
            return Ok(Control::Changed);
        }
    }
    if app.active == Screen::Tree
        && let Some(tree) = &mut app.tree
    {
        return Ok(match tui::input::handle(event, tree)? {
            Control::Quit => {
                app.quit = true;
                Control::Quit
            }
            Control::Changed => Control::Changed,
            Control::Unchanged => Control::Unchanged,
            Control::Event(tui::AppEvent::Event(event)) => {
                Control::Event(AppEvent::Terminal(event))
            }
            _ => Control::Continue,
        });
    }
    Ok(Control::Continue)
}

fn captures(app: &WorkspaceApp) -> bool {
    match app.active {
        Screen::Contribute => app.contrib.captures_keys(),
        Screen::Network => app.tg.captures_keys(),
        Screen::Repos => app.repos.captures_keys(),
        Screen::Settings => app
            .settings
            .as_ref()
            .is_some_and(|settings| settings.captures_keys()),
        Screen::Tree => app.tree.as_ref().is_some_and(|tree| {
            tree.modal_open
                || tree.search.is_some()
                || tree.menu.is_some()
                || tree.copy_settings.is_some()
                || tree.file_dest.is_some()
                || tree.confirm_quit
        }),
    }
}
