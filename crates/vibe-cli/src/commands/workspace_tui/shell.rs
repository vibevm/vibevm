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
        let remaining = bar.right().saturating_sub(end);
        if remaining > 0 {
            buf.set_stringn(
                end,
                bar.y,
                format!("  {repos_label}"),
                remaining as usize,
                if app.active == Screen::Repos {
                    active
                } else {
                    base
                },
            );
        }
        if let Some(notice) = &app.flash {
            let start = end
                .saturating_add(repos_label.chars().count() as u16)
                .saturating_add(4);
            if start < bar.right() {
                buf.set_stringn(
                    start,
                    bar.y,
                    notice,
                    bar.right().saturating_sub(start) as usize,
                    active,
                );
            }
        }
    }
    match app.active {
        Screen::Tree => {
            if let Some(tree) = &mut app.tree {
                tui::render::draw(regions[1], buf, tree);
            }
        }
        Screen::Repos => app.repos.draw(regions[1], buf, theme, app.lang),
    }
}

pub(super) fn handle(event: &Event, app: &mut WorkspaceApp) -> Result<Control<AppEvent>> {
    if matches!(event, Event::Resize(..)) {
        return Ok(Control::Changed);
    }
    let captures = match app.active {
        Screen::Repos => app.repos.captures_keys(),
        Screen::Tree => app.tree.as_ref().is_some_and(|tree| {
            tree.modal_open
                || tree.search.is_some()
                || tree.menu.is_some()
                || tree.copy_settings.is_some()
                || tree.file_dest.is_some()
                || tree.confirm_quit
        }),
    };
    if let Event::Key(key) = event {
        if key.kind == KeyEventKind::Release {
            return Ok(Control::Continue);
        }
        if !captures {
            let target = match (key.code, key.modifiers) {
                (KeyCode::Char('1'), KeyModifiers::NONE | KeyModifiers::ALT) => Some(Screen::Tree),
                (KeyCode::Char('2'), KeyModifiers::NONE | KeyModifiers::ALT) => Some(Screen::Repos),
                (KeyCode::F(4), KeyModifiers::NONE) => Some(if app.active == Screen::Tree {
                    Screen::Repos
                } else {
                    Screen::Tree
                }),
                _ => None,
            };
            if let Some(target) = target {
                if target == Screen::Tree && app.tree.is_none() {
                    app.flash = Some(
                        match app.lang {
                            UiLang::En => "No Vibe project in current directory",
                            UiLang::Ru => "В текущей директории нет проекта Vibe",
                        }
                        .to_owned(),
                    );
                } else {
                    app.flash = None;
                    app.active = target;
                    if target == Screen::Repos {
                        app.repos.activate();
                    }
                }
                return Ok(Control::Changed);
            }
        }
        app.flash = None;
        if app.active == Screen::Repos {
            let quit = app.repos.handle(*key, app.lang);
            if let Some(action) = app.repos.take_action() {
                app.pending_action = Some(action);
                return Ok(Control::Quit);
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
