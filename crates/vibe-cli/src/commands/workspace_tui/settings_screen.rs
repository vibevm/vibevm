//! Settings screen integration with the workspace shell.

use anyhow::Result;
use rat_salsa::Control;
use ratatui_crossterm::crossterm::event::Event;
use vibe_settings::resolver;

use super::{AppEvent, WorkspaceApp};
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
    }
    Ok(())
}

pub(super) fn handle(event: &Event, app: &mut WorkspaceApp) -> Result<Control<AppEvent>> {
    let Some(settings) = &mut app.settings else {
        return Ok(Control::Continue);
    };
    let result = tui::input::handle(event, settings)?;
    app.lang = settings.lang;
    let palette = parse_palette(Some(settings.theme.palette_name()));
    let tier = settings.theme.tier();
    app.theme = Theme::new(palette, tier);
    if let Some(tree) = &mut app.tree {
        tree.theme = Theme::new(palette, tier);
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
