//! Screen tabs and input arbitration, shared by live and headless rendering.

use anyhow::Result;
use rat_salsa::Control;
use ratatui_core::{
    buffer::Buffer,
    layout::{Constraint, Direction, Layout, Rect},
    style::Modifier,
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
    let (tree_label, repos_label) = match app.lang {
        UiLang::En => ("[1] Project Tree", "[2] Repositories"),
        UiLang::Ru => ("[1] Дерево проекта", "[2] Репозитории"),
    };
    let tree_label = if app.tree.is_none() {
        format!(
            "{} {}",
            tree_label,
            match app.lang {
                UiLang::En => "(no project)",
                UiLang::Ru => "(нет проекта)",
            }
        )
    } else {
        tree_label.to_owned()
    };
    let tree_label = if app.from_contrib && app.active == Screen::Tree {
        format!(
            "{tree_label} {}",
            app.lang.tr("← [4] Contribute", "← [4] Контрибьютор")
        )
    } else {
        tree_label
    };
    let theme = app.tree.as_ref().map_or(&app.theme, |tree| &tree.theme);
    let base = theme.status_bar();
    let active = theme.status_value().add_modifier(Modifier::BOLD);
    let tree_style = if app.tree.is_none() {
        base.add_modifier(Modifier::DIM)
    } else if app.active == Screen::Tree {
        active
    } else {
        base
    };
    let bar = regions[0];
    if bar.height > 0 {
        buf.set_style(bar, base);
        let (end, _) = buf.set_stringn(bar.x, bar.y, &tree_label, bar.width as usize, tree_style);
        let mut x = end;
        for (screen, label) in [
            (Screen::Repos, repos_label),
            (Screen::Network, app.lang.tr("[3] Network", "[3] Сеть")),
            (
                Screen::Contribute,
                app.lang.tr("[4] Contribute", "[4] Контрибьютор"),
            ),
            (
                Screen::Settings,
                app.lang.tr("[5] Settings", "[5] Настройки"),
            ),
        ] {
            if x >= bar.right() {
                break;
            }
            x = buf
                .set_stringn(
                    x,
                    bar.y,
                    format!("  {label}"),
                    bar.right().saturating_sub(x) as usize,
                    if app.active == screen { active } else { base },
                )
                .0;
        }
        if app.active == Screen::Tree && app.flash.is_none() {
            app.draw_published_pill(bar, x, buf, theme);
        }
        if let Some(notice) = &app.flash {
            let x = x.saturating_add(2);
            if x < bar.right() {
                buf.set_stringn(
                    x,
                    bar.y,
                    notice,
                    bar.right().saturating_sub(x) as usize,
                    active,
                );
            }
        }
    }
    if app.active != Screen::Tree {
        buf.set_style(regions[1], theme.panel());
    }
    match app.active {
        Screen::Tree => {
            if let Some(tree) = &mut app.tree {
                tui::render::draw(regions[1], buf, tree);
            }
        }
        Screen::Network => app.tg.draw(regions[1], buf, theme, app.lang),
        Screen::Repos => app.repos.draw(regions[1], buf, theme, app.lang),
        Screen::Contribute => app.contrib.draw(regions[1], buf, theme, app.lang),
        Screen::Settings => {
            if let Some(settings) = &mut app.settings {
                super::super::prefs::tui::render::draw(regions[1], buf, settings);
            }
        }
    }
    app.draw_project_picker(area, buf);
    app.draw_composer(area, buf);
    app.draw_navigation(area, buf);
    app.draw_cache(area, buf);
    app.draw_jobs(area, buf);
}

pub(super) fn handle(event: &Event, app: &mut WorkspaceApp) -> Result<Control<AppEvent>> {
    if matches!(event, Event::Resize(..)) {
        return Ok(Control::Changed);
    }
    if let Some(result) = app.job_event(event) {
        return Ok(result);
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
    let captures = match app.active {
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
    };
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
            && ((app.active == Screen::Network && !captures)
                || (app.active == Screen::Repos && app.repos.cache_shortcut_available()))
        {
            app.open_cache();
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
                    app.flash = Some(
                        app.lang
                            .tr(
                                "Save or discard settings before switching",
                                "Сохраните или отмените изменения перед переходом",
                            )
                            .to_owned(),
                    );
                    return Ok(Control::Changed);
                }
                if target == Screen::Tree && app.tree.is_none() {
                    app.flash = Some(
                        match app.lang {
                            UiLang::En => {
                                "No Vibe project in current directory · Ctrl+O: open project"
                            }
                            UiLang::Ru => {
                                "В текущей директории нет проекта Vibe · Ctrl+O: открыть проект"
                            }
                        }
                        .to_owned(),
                    );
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
        app.flash = None;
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
