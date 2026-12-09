//! Settings screen integration with the workspace shell.

use anyhow::Result;
use rat_salsa::Control;
use ratatui_crossterm::crossterm::event::Event;
use vibe_settings::resolver;

use super::{AppEvent, Screen, WorkspaceApp};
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
        settings.preview_leaf();
        app.settings = Some(settings);
    } else if let Some(settings) = &mut app.settings {
        settings.refresh_inventory();
    }
    Ok(())
}

pub(super) fn handle(event: &Event, app: &mut WorkspaceApp) -> Result<Control<AppEvent>> {
    if app.is_selector() && !matches!(event, Event::Key(k) if app.allow_tab_key(*k)) {
        return Ok(app.inspection_only());
    }
    let Some(settings) = &mut app.settings else {
        return Ok(Control::Continue);
    };
    use ratatui_crossterm::crossterm::event::{KeyCode, KeyEventKind, KeyModifiers};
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
    let dirty = settings.has_unsaved_changes();
    let result = tui::input::handle(event, settings)?;
    let saved = dirty && !settings.has_unsaved_changes();
    app.lang = settings.lang;
    let palette = parse_palette(Some(settings.theme.palette_name()));
    let tier = settings.theme.tier();
    app.theme = Theme::new(palette, tier);
    if let Some(tree) = &mut app.tree {
        tree.theme = Theme::new(palette, tier);
    }
    if saved {
        let loaded = prefs::load(&app.root)?;
        let resolved = resolver::resolve(
            loaded.raw,
            &loaded.schema,
            Default::default(),
            Default::default(),
        );
        app.apply_worktree_prefs(super::read_ui_prefs(&resolved).1);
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
