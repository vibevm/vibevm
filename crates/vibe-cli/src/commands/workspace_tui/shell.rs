#![deny(unsafe_code)]
//! Screen tabs and input arbitration, shared by live and headless rendering.
mod view_prefs;
use super::{AppEvent, Screen, WorkspaceApp};
use crate::commands::tree::tui;
use anyhow::Result;
use rat_salsa::Control;
use ratatui_core::{
    buffer::Buffer,
    layout::{Constraint, Direction, Layout, Rect},
};
use ratatui_crossterm::crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers};
use tui::settings::physical_input::PhysicalKeyHint;
pub(super) use view_prefs::ViewPrefs;
pub(super) fn sync_workspace_cache(app: &mut WorkspaceApp) -> bool {
    let Some(worker) = &mut app.workspace_worker else {
        return false;
    };
    for row in app.prober.accepted.drain(..) {
        worker.enqueue_upsert(row);
    }
    if let Some(rows) = worker.try_drain_remote() {
        app.dir_cache.apply_remote(rows);
        app.update_checkout_index();
        return true;
    }
    false
}
pub(super) fn draw(area: Rect, buf: &mut Buffer, app: &mut WorkspaceApp) {
    app.roster.refresh();
    app.view_prefs.group(&mut app.roster.pult.sets);
    app.sync_stage_search();
    if app.omni.search.is_open() {
        app.sync_agent_hits();
    }
    app.sync_blame();
    app.mouse.hits.clear();
    let editing = app.file_edit_open() && app.active != Screen::Settings;
    #[cfg(test)]
    {
        app.last_draw_skipped_background = editing;
    }
    if editing {
        let editor_area = app.draw_adjacent_log(area, buf);
        app.draw_edit(editor_area, buf);
        app.draw_pane_origin(editor_area, buf);
    } else {
        if app.active == Screen::Repos {
            app.repos.set_return_hint(
                app.tree
                    .as_ref()
                    .map(|t| t.tree.project.self_coord.as_str()),
            );
        }
        let content = if app.mode == super::ShellMode::FullScreen {
            area
        } else {
            let r = Layout::default()
                .direction(Direction::Vertical)
                .constraints([
                    Constraint::Length(app.chrome_height_for(area.width)),
                    Constraint::Min(0),
                ])
                .split(area);
            app.draw_chrome(r[0], buf);
            r[1]
        };
        let content = view_prefs::status(app, content, buf);
        let content = app.selector_frame(content, buf);
        let theme = app.tree.as_ref().map_or(&app.theme, |tree| &tree.theme);
        if app.active != Screen::Tree {
            buf.set_style(content, theme.panel());
        }
        if super::shell_dispatch::captures(app) {
            app.mouse.hits.block(area);
        }
        super::shell_dispatch::draw_active_screen(area, content, buf, app);
        if app.active == Screen::Settings
            && app.help.page.editing()
            && !app.help.page.reset_open()
            && !content.is_empty()
            && let Some(settings) = &app.settings
            && settings.open_page.as_deref()
                == Some(crate::commands::prefs::tui::settings::PAGE_KEYBOARD_SHORTCUTS)
        {
            let y = content.bottom() - 1;
            for x in content.x..content.right() {
                buf[(x, y)].reset();
                buf[(x, y)].set_style(settings.theme.status_bar());
            }
            buf.set_stringn(
                content.x,
                y,
                settings.lang.tr(" Esc Cancel", " Esc Отмена"),
                usize::from(content.width),
                settings.theme.key_desc(),
            );
        }
        app.draw_lifecycle(area, buf);
        if app.project_picker.is_some() {
            app.mouse.hits.block(area);
        }
        app.draw_project_picker(area, buf);
        if app.composer_open() {
            app.mouse.hits.block(area);
        }
        app.draw_composer(area, buf);
    }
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
        super::shortcuts_view::refresh(app, true);
        super::help_modal::draw(area, buf, app);
    }
    if app.jobs_open() {
        app.mouse.hits.block(area);
    }
    let mut hits = std::mem::take(&mut app.mouse.hits);
    app.draw_jobs_with_hits(area, buf, &mut hits);
    app.mouse.hits = hits;
    if let Some(modal) = &app.keyboard_modal {
        app.mouse.hits.block(area);
        modal.draw(area, buf, &app.theme, app.lang);
    }
    if let Some(toast) = &app.flash
        && !toast.is_expired()
        && !area.is_empty()
    {
        app.mouse
            .hits
            .push(toast.pill(area), tui::ui::hit_map::HitTarget::DismissToast);
        toast.render(toast.pill(area), buf, &app.theme);
    }
    if let Some(error) = &app.external_error {
        app.mouse.hits.block(area);
        let mut spec = error
            .error
            .to_message_modal(app.lang, app.theme.tier() == tui::theme::Tier::T0);
        spec.focused_button = usize::from(error.close_selected);
        tui::ui::system::modal::Modal::paint(area, &spec, &app.theme, buf);
    }
    app.draw_blame(area, buf);
    if app.tree.as_ref().map_or(&app.theme, |t| &t.theme).tier() == tui::theme::Tier::T0 {
        super::agents_bridge::ascii_chrome(buf);
    }
}
pub(super) fn handle(event: &Event, app: &mut WorkspaceApp) -> Result<Control<AppEvent>> {
    handle_with_hint(event, None, app)
}
pub(super) fn handle_with_hint(
    event: &Event,
    hint: Option<PhysicalKeyHint>,
    app: &mut WorkspaceApp,
) -> Result<Control<AppEvent>> {
    if view_prefs::notice_key(app, event) {
        return Ok(Control::Changed);
    }
    let before = (
        app.active,
        app.inventory_gen,
        app.files.active_root().to_owned(),
        app.embedded_files.active_root().to_owned(),
        app.embedded_focused(),
        app.root.clone(),
        app.worktrees.active_root_anchor().clone(),
        app.branches.active_root_anchor().cloned(),
    );
    let revision = app.user_keymap.revision;
    if app.blame_event(event) {
        return Ok(Control::Changed);
    }
    let action = handle_input(event, hint, app);
    app.roster.refresh();
    app.view_prefs.group(&mut app.roster.pult.sets);
    if app.omni.search.is_open() {
        app.sync_agent_hits();
    }
    app.sync_blame();
    if revision != app.user_keymap.revision {
        super::actions_catalog::sync::sync_all_screen_keymaps(app);
    }
    let after = (
        app.active,
        app.inventory_gen,
        app.files.active_root().to_owned(),
        app.embedded_files.active_root().to_owned(),
        app.embedded_focused(),
        app.root.clone(),
        app.worktrees.active_root_anchor().clone(),
        app.branches.active_root_anchor().cloned(),
    );
    if before != after {
        app.refresh_header_coords();
    }
    if app.sync_fts() && app.omni.search.is_open() {
        app.refresh_search_items();
    }
    action
}
fn handle_input(
    event: &Event,
    hint: Option<PhysicalKeyHint>,
    app: &mut WorkspaceApp,
) -> Result<Control<AppEvent>> {
    if let Some(modal) = &mut app.external_error
        && !matches!(event, Event::Resize(..))
    {
        if let Some(open_settings) = modal.handle(event) {
            app.external_error = None;
            if open_settings {
                super::settings_screen::open_external_diff_setting(app)?;
            }
        }
        return Ok(Control::Changed);
    }
    if super::keyboard_modal::handle(event, hint, app) {
        return Ok(Control::Changed);
    }
    if !matches!(event, Event::Resize(..)) {
        if app.help.open {
            return super::shortcuts_view::handle(event, app, true);
        }
        if super::settings_screen::shortcuts_focused(app, event) {
            return super::shortcuts_view::handle(event, app, false);
        }
    }
    if app.is_selector()
        && matches!(event, Event::Paste(_))
        && !matches!(app.active, Screen::Worktrees | Screen::Files)
    {
        return Ok(app.inspection_only());
    }
    if let Some(result) = app.lifecycle_event(event) {
        return Ok(result);
    }
    if let Some(result) = super::shell_dispatch::personal(event, app) {
        return result;
    }
    if let Some(result) = app.stage_event(event) {
        return Ok(result);
    }
    let double_shift = app.shift.observe(event, std::time::Instant::now());
    if !double_shift && matches!(event, Event::Key(k) if k.kind == KeyEventKind::Release) {
        return Ok(Control::Continue);
    }
    if matches!(event, Event::FocusGained) && app.file_edit_open() {
        app.on_focus_gained();
        return Ok(Control::Changed);
    }
    if matches!(event, Event::FocusGained | Event::FocusLost) {
        return Ok(Control::Continue);
    }
    let resolved = app.shell_action(event, double_shift);
    let action = resolved.as_ref().map(|a| a.name());
    if !app.navigation_open()
        && app.active != Screen::Settings
        && (app.file_edit_open() || app.embedded_focused() || app.active == Screen::Files)
        && !app.jobs_open()
        && !app.help.open
        && !app.cache_open()
        && !app.composer_open()
        && app.project_picker.is_none()
    {
        if action == Some("search") {
            return Ok(app.open_search_action(false)?.unwrap_or(Control::Changed));
        }
        if app.file_edit_open() {
            if matches!(event, Event::Key(k) if k.code==KeyCode::F(11) && action==Some("zen")) {
                app.toggle_mode();
                return Ok(Control::Changed);
            }
            if matches!(event, Event::Mouse(m) if m.kind == MouseEventKind::Moved) {
                return Ok(Control::Continue);
            }
            app.edit_event(event, app.worktree_job_running());
            return Ok(Control::Changed);
        }
    }
    if action == Some("subshell")
        && let Some(result) = super::subshell::handle_ctrl_o(app)
    {
        return Ok(result);
    }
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
    if matches!(event, Event::Mouse(_))
        && app.active == Screen::Files
        && !app.navigation_open()
        && !app.jobs_open()
        && !app.help.open
        && !app.cache_open()
        && !app.composer_open()
        && app.project_picker.is_none()
        && (app.files.captures() || app.files.mouse_hit(event))
    {
        return Ok(app.file_input(event));
    }
    use ratatui_crossterm::crossterm::event::{MouseButton, MouseEventKind};
    if let Event::Mouse(mouse) = event
        && app.active == Screen::Log
        && mouse.kind == MouseEventKind::Down(MouseButton::Left)
        && mouse.modifiers.is_empty()
        && !app.log.captures()
        && !app.help.open
        && !app.navigation_open()
        && !app.jobs_open()
        && !app.cache_open()
        && !app.composer_open()
        && !app.file_edit_open()
        && app.project_picker.is_none()
        && app.keyboard_modal.is_none()
        && app.mouse.hits.hit(mouse.column, mouse.row).is_none()
        && app
            .log
            .handle_branch_click(mouse.column, mouse.row, app.lang)
    {
        return Ok(Control::Changed);
    }
    if let Event::Mouse(m) = event
        && !app.file_edit_open()
        && !app.help.open
        && !app.navigation_open()
        && !app.jobs_open()
        && !app.cache_open()
        && !app.composer_open()
        && app.project_picker.is_none()
        && app.keyboard_modal.is_none()
    {
        let comparison = match app.active {
            Screen::Branches => Some(&mut app.branches.comparison),
            Screen::Log => Some(&mut app.log.comparison),
            _ => None,
        };
        if let Some(c) = comparison
            && c.active()
        {
            c.mouse(*m);
            return Ok(Control::Changed);
        }
    }
    if let Some(result) = super::mouse::handle(event, app) {
        return result;
    }
    // Approval, editing and unsaved-change decisions keep their original Esc behavior.
    let normalized;
    let event = if let Event::Key(k) = event
        && action == Some("back")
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
        app.worktrees.clear_geometry();
        app.mouse.hits.clear();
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
    if app.embedded_focused()
        && !app.navigation_open()
        && (matches!(event, Event::Paste(_))
            || (app.embedded_files.captures() && matches!(event, Event::Key(_))))
    {
        return Ok(app.embedded_input(event));
    }
    if app.active == Screen::Files && matches!(event, Event::Paste(_)) && !app.navigation_open() {
        return Ok(app.file_input(event));
    }
    if action == Some("commit")
        && !app.navigation_open()
        && !app.help.open
        && !app.jobs_open()
        && !app.cache_open()
        && !app.composer_open()
        && app.project_picker.is_none()
        && app.keyboard_modal.is_none()
        && !super::shell_dispatch::captures(app)
    {
        // Commit owns its local message binding, distinct from core/commit.
        if matches!(
            app.active,
            Screen::Files | Screen::Worktrees | Screen::Branches | Screen::Log
        ) && !app.worktrees.has_blocking_overlay()
            && !app.file_edit_open()
        {
            let target = match app.active {
                Screen::Log => Some(app.log.worktree_root().unwrap_or(&app.root).to_owned()),
                Screen::Files => Some(app.active_files_cwd()),
                Screen::Worktrees => app.worktrees.selected_worktree_path(),
                Screen::Branches => app.branches.selected_node().and_then(|n| {
                    let vibe_wt::family::BranchHome::Active { place_id } = &n.home else {
                        return None;
                    };
                    app.branches
                        .places
                        .iter()
                        .find(|p| &p.id == place_id)
                        .map(|p| p.path.clone())
                }),
                _ => None,
            }
            .unwrap_or_else(|| app.root.clone());
            app.navigate(Screen::Commit, super::NavIntent::OpenCommit(target));
            return Ok(Control::Changed);
        }
    }
    let captures = super::shell_dispatch::captures(app);
    if !app.navigation_open()
        && !app.is_selector()
        && let Event::Key(k) = event
        && k.kind == KeyEventKind::Press
        && let Some(control) = app.agent_input(*k, captures)
    {
        return Ok(control);
    }
    // Modal editors and search fields retain literal input. Only the command layer uses physical keys.
    let command_event;
    let event = if !captures
        && !app.navigation_open()
        && let Event::Key(k) = event
        && let KeyCode::Char(c) = k.code
    {
        command_event = Event::Key(ratatui_crossterm::crossterm::event::KeyEvent {
            code: KeyCode::Char(super::screens::normalize_command_char(c)),
            ..*k
        });
        &command_event
    } else {
        event
    };
    if double_shift && action == Some("search") && !captures {
        return Ok(app.open_search_action(false)?.unwrap_or(Control::Changed));
    }
    if let Some(result) = app.navigation_event(event, captures)? {
        return Ok(result);
    }
    if let Event::Key(key) = event {
        if !captures && action == Some("zen") {
            app.toggle_mode();
            return Ok(Control::Changed);
        }
        if key.kind == KeyEventKind::Release
            || (key.kind != KeyEventKind::Press && key.code == KeyCode::Enter)
        {
            return Ok(Control::Continue);
        }
        if key.kind == KeyEventKind::Press && app.diff_focused() {
            if app
                .local_action(event, "diff")
                .is_some_and(|a| a.name() == "external")
            {
                return Ok(app.open_external_diff());
            }
            if action == Some("shortcuts") {
                super::help_modal::open(app);
                return Ok(Control::Changed);
            }
        }
        if !captures && key.kind == KeyEventKind::Press {
            let plain_q = key.modifiers.is_empty() && key.code == KeyCode::Char('q');
            if app.is_selector()
                && (action == Some("quit") || key.modifiers.is_empty() && key.code == KeyCode::Esc)
            {
                return Ok(Control::Quit);
            }
            // Preserve screen-specific exit confirmation and unsaved-change checks.
            if action == Some("quit") && !plain_q && key.code != KeyCode::F(10) {
                return super::shell_dispatch::handle_active_screen_event(
                    &Event::Key(ratatui_crossterm::crossterm::event::KeyEvent::new(
                        KeyCode::Char('q'),
                        KeyModifiers::NONE,
                    )),
                    app,
                );
            }
            if (plain_q || key.code == KeyCode::F(10))
                && action.is_none()
                && !matches!(app.active, Screen::Tree | Screen::Settings)
            {
                return Ok(Control::Continue);
            }
        }
        if let Some(result) = app.return_stack_key(*key, captures) {
            return Ok(result);
        }
        if !app.is_selector()
            && key.kind == KeyEventKind::Press
            && action == Some("cache")
            && ((app.active == Screen::Network && !captures && app.tg.telegram_selected())
                || (app.active == Screen::Repos && app.repos.cache_shortcut_available()))
        {
            app.open_cache();
            return Ok(Control::Changed);
        }
        if (!captures || super::compare_ui::current(app).is_some_and(|c| c.commands()))
            && action == Some("shortcuts")
        {
            super::help_modal::open(app);
            return Ok(Control::Changed);
        }
        if !captures && key.kind == KeyEventKind::Press {
            let origin = app.active == Screen::Tree
                && app
                    .local_action(event, "tree")
                    .is_some_and(|a| a.name() == "origin");
            let intent = match action {
                _ if origin => match &app.tree_origin {
                    Some(super::TreeOrigin::Worktrees { common_dir, path }) => {
                        Some(super::NavIntent::FocusWorktree {
                            common_dir: common_dir.clone(),
                            path: path.clone(),
                        })
                    }
                    _ => None,
                },
                Some("containing") => {
                    if let Some(row) = app.checkouts.containing(&app.root) {
                        Some(row.intent())
                    } else {
                        app.worktree_notice("No known containing worktree");
                        return Ok(Control::Changed);
                    }
                }
                _ => None,
            };
            if let Some(intent) = intent {
                app.navigate(Screen::Worktrees, intent);
                return Ok(Control::Changed);
            }
        }
        if !captures {
            if !app.is_selector() && action == Some("picker") {
                app.project_picker = Some(Default::default());
                return Ok(Control::Changed);
            }
            let layout = super::keyboard_modal::resolve_header_screen(app, *key, hint);
            if layout.is_none()
                && key.modifiers == KeyModifiers::SHIFT
                && matches!(key.code, KeyCode::Char('0'..='9'))
            {
                return Ok(Control::Changed);
            }
            let target = app.header_target(layout, action);
            if let Some(target) = target {
                app.navigate(target, super::NavIntent::Plain);
                return Ok(Control::Changed);
            }
        }
        if !app.allow_tab_key(*key) {
            return Ok(app.inspection_only());
        }
    }
    super::shell_dispatch::handle_active_screen_event(event, app)
}
