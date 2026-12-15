//! Screen tabs and input arbitration, shared by live and headless rendering.
use anyhow::Result;
use rat_salsa::Control;
use ratatui_core::{
    buffer::Buffer,
    layout::{Constraint, Direction, Layout, Rect},
};
use ratatui_crossterm::crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers};

use super::{AppEvent, Screen, WorkspaceApp};
use crate::commands::tree::tui;
use tui::settings::physical_input::PhysicalKeyHint;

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
    if app.active == Screen::Repos {
        app.repos.set_return_hint(
            app.tree
                .as_ref()
                .map(|t| t.tree.project.self_coord.as_str()),
        );
    }
    app.mouse.hits.clear();
    let content = if app.mode == super::ShellMode::Zen {
        area
    } else {
        let r = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(app.chrome_height()), Constraint::Min(0)])
            .split(area);
        app.draw_chrome(r[0], buf);
        r[1]
    };
    let content = app.selector_frame(content, buf);
    let theme = app.tree.as_ref().map_or(&app.theme, |tree| &tree.theme);
    if app.active != Screen::Tree {
        buf.set_style(content, theme.panel());
    }
    if captures(app) {
        app.mouse.hits.block(area);
    }
    match app.active {
        Screen::Projects | Screen::Bookmarks | Screen::Commit | Screen::Log => {
            super::header_coords::draw_stub_screen(content, buf, theme, app.lang, app.active)
        }
        Screen::Branches => {
            app.branches.draw(content, buf, theme, app.lang);
            app.branches.draw_overlay(
                area,
                buf,
                theme,
                app.lang,
                app.chrome_height(),
                app.is_selector(),
            );
        }
        Screen::Worktrees => app.draw_worktrees(content, buf),
        Screen::Files => app.files.draw(
            content,
            buf,
            theme,
            &app.color_policy,
            &mut app.dir_cache,
            app.lang,
        ),
        Screen::Tree => {
            if let Some(tree) = &mut app.tree {
                tui::render::draw_with_hits(content, buf, tree, &mut app.mouse.hits)
            }
        }
        Screen::Network => {
            app.tg
                .draw_with_hits(content, buf, theme, app.lang, &mut app.mouse.hits)
        }
        Screen::Repos => {
            app.repos.update_local_hint(theme);
            app.repos
                .draw_with_hits(content, buf, theme, app.lang, &mut app.mouse.hits);
            if app.repos.draw_editor_overlay(area, buf, theme, app.lang) {
                app.mouse.hits.block(area);
            }
        }
        Screen::Contribute => {
            app.contrib
                .draw_with_hits(content, buf, theme, app.lang, &mut app.mouse.hits)
        }
        Screen::Settings => {
            if let Some(settings) = &mut app.settings {
                super::super::prefs::tui::render::draw_with_hits(
                    content,
                    buf,
                    settings,
                    &mut app.mouse.hits,
                )
            }
        }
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
    app.draw_edit(area, buf);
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
}

pub(super) fn handle(event: &Event, app: &mut WorkspaceApp) -> Result<Control<AppEvent>> {
    handle_with_hint(event, None, app)
}
pub(super) fn handle_with_hint(
    event: &Event,
    hint: Option<PhysicalKeyHint>,
    app: &mut WorkspaceApp,
) -> Result<Control<AppEvent>> {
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
    let action = handle_input(event, hint, app);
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
    if super::keyboard_modal::handle(event, hint, app) {
        return Ok(Control::Changed);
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
    let double_shift = app.shift.observe(event, std::time::Instant::now());
    if !app.navigation_open()
        && (app.file_edit_open() || app.embedded_focused() || app.active == Screen::Files)
        && !app.jobs_open()
        && !app.help.open
        && !app.cache_open()
        && !app.composer_open()
        && app.project_picker.is_none()
    {
        if double_shift
            || matches!(event,Event::Key(k) if k.kind==KeyEventKind::Press && matches!((k.code,k.modifiers),(KeyCode::F(1),KeyModifiers::NONE)|(KeyCode::Char('k'|'p'),KeyModifiers::CONTROL)))
        {
            let open = Event::Key(ratatui_crossterm::crossterm::event::KeyEvent::new(
                KeyCode::F(1),
                KeyModifiers::NONE,
            ));
            return Ok(app
                .navigation_event(&open, false)?
                .unwrap_or(Control::Changed));
        }
        if app.file_edit_open() {
            app.edit_event(event, app.worktree_job_running());
            return Ok(Control::Changed);
        }
        if matches!(event,Event::Key(k) if k.kind==KeyEventKind::Press && k.code==KeyCode::Char('o')&& k.modifiers==KeyModifiers::CONTROL)
        {
            if app.worktree_job_running() {
                app.worktree_notice("Worktree operation in progress; subshell refused");
                return Ok(Control::Changed);
            }
            return Ok(
                app.request_foreground(super::ForegroundRequest::Subshell(app.active_files_cwd()))
            );
        }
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
    if let Some(result) = super::mouse::handle(event, app) {
        return result;
    }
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
        app.worktrees.clear_geometry();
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
    let captures = captures(app);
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
        if !captures && super::screens::toggle_chord(*key) {
            app.toggle_mode();
            return Ok(Control::Changed);
        }
        if key.kind == KeyEventKind::Release
            || (key.kind != KeyEventKind::Press && key.code == KeyCode::Enter)
        {
            return Ok(Control::Continue);
        }
        if app.is_selector()
            && !captures
            && key.kind == KeyEventKind::Press
            && key.modifiers.is_empty()
            && matches!(key.code, KeyCode::Esc | KeyCode::Char('q'))
        {
            return Ok(Control::Quit);
        }
        if let Some(result) = app.return_stack_key(*key, captures) {
            return Ok(result);
        }
        if !app.is_selector()
            && key.kind == KeyEventKind::Press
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
        if !captures && key.kind == KeyEventKind::Press && key.modifiers == KeyModifiers::ALT {
            let intent = match key.code {
                KeyCode::Char('5') if app.active == Screen::Tree => match &app.tree_origin {
                    Some(super::TreeOrigin::Worktrees { common_dir, path }) => {
                        Some(super::NavIntent::FocusWorktree {
                            common_dir: common_dir.clone(),
                            path: path.clone(),
                        })
                    }
                    _ => None,
                },
                KeyCode::Char('w') => {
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
            if !app.is_selector()
                && key.code == KeyCode::Char('o')
                && key.modifiers == KeyModifiers::CONTROL
                && matches!(
                    app.active,
                    Screen::Tree | Screen::Repos | Screen::Contribute
                )
            {
                app.project_picker = Some(Default::default());
                return Ok(Control::Changed);
            }
            let target =
                super::keyboard_modal::resolve_header_screen(app, *key, hint).or_else(|| {
                    match (key.code, key.modifiers) {
                        (KeyCode::Char(c), KeyModifiers::ALT) => {
                            Screen::from_unshifted_digit(c, app.active)
                        }
                        (KeyCode::F(9), KeyModifiers::NONE)
                            if !app.active.is_slot_screen() && !app.embedded_focused() =>
                        {
                            Some(Screen::Settings)
                        }
                        (KeyCode::F(4), KeyModifiers::NONE)
                            if !app.active.is_slot_screen() && !app.embedded_focused() =>
                        {
                            Some(app.active.next(app.tree.is_some()))
                        }
                        _ => None,
                    }
                });
            if let Some(target) = target {
                app.navigate(target, super::NavIntent::Plain);
                return Ok(Control::Changed);
            }
        }
        if !app.allow_tab_key(*key) {
            return Ok(app.inspection_only());
        }
        if app.active == Screen::Worktrees {
            return Ok(app.worktree_key(*key));
        }
        if app.active == Screen::Branches {
            return Ok(app.branches_key(*key));
        }
        if app.active == Screen::Files {
            return Ok(app.file_input(event));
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
                    app.navigate(Screen::Repos, super::NavIntent::Plain);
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
            if let Some((screen, intent)) = app.repos.local_jump(*key) {
                app.navigate(screen, intent);
                return Ok(Control::Changed);
            }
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

pub(super) fn captures(app: &WorkspaceApp) -> bool {
    match app.active {
        Screen::Projects | Screen::Bookmarks | Screen::Commit | Screen::Log => false,
        Screen::Worktrees => app.embedded_focused() && app.embedded_files.captures(),
        Screen::Branches => app.branches.captures(),
        Screen::Files => app.files.captures(),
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
