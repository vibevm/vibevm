#![deny(unsafe_code)]
//! Active screen rendering, event dispatch, and input capture.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::{AppEvent, Screen, WorkspaceApp};
use crate::commands::tree::tui;
use anyhow::Result;
use rat_salsa::Control;
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::Event;

pub(super) fn draw_active_screen(
    area: Rect,
    content: Rect,
    buf: &mut Buffer,
    app: &mut WorkspaceApp,
) {
    let theme = app.tree.as_ref().map_or(&app.theme, |tree| &tree.theme);
    let label = |group: &str, name: &str, k: &str| {
        super::actions_catalog::sync::live_label(
            &app.user_keymap,
            &app.actions.keymap,
            group,
            name,
            k,
        )
    };
    match app.active {
        Screen::Commit => {
            app.commit.set_ctrl_shift_k(app.ctrl_shift_k_confirmed);
            app.commit
                .draw(content, buf, theme, app.lang, app.commit_submit_key_label())
        }
        Screen::Log => {
            app.log.set_ctrl_shift_k(app.ctrl_shift_k_confirmed);
            app.log.draw(content, buf, theme, app.lang);
            app.log.comparison.draw(content, buf, theme, app.lang);
        }
        Screen::Agents => app.roster.draw(content, buf, theme, app.lang),
        Screen::Projects => {
            app.projects
                .draw(content, buf, theme, app.lang, &app.roster.snapshot.rows)
        }
        Screen::Bookmarks => {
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
            app.branches.comparison.draw(content, buf, theme, app.lang);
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
                tree.lang = app.lang;
                tui::render::draw_live(content, buf, tree, &mut app.mouse.hits, &|n, k| {
                    label("vibe.tree", n, k)
                })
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
                super::super::prefs::tui::render::draw_live(
                    content,
                    buf,
                    settings,
                    &mut app.mouse.hits,
                    &|n, k| label("vibe.prefs", n, k),
                );
                super::settings_screen::draw_shortcuts(content, buf, app);
            }
        }
    }
}

pub(super) fn handle_active_screen_event(
    event: &Event,
    app: &mut WorkspaceApp,
) -> Result<Control<AppEvent>> {
    use ratatui_crossterm::crossterm::event::MouseEventKind;
    if matches!(app.active, Screen::Log | Screen::Commit)
        && (matches!(event, Event::FocusGained | Event::FocusLost)
            || matches!(event, Event::Mouse(m) if m.kind == MouseEventKind::Moved))
    {
        return Ok(Control::Continue);
    }
    if app.active == Screen::Projects && app.projects.handle(event, app.lang) {
        return Ok(Control::Changed);
    }
    if app.active == Screen::Log {
        let selector = app.is_selector();
        match app.log.handle(event, selector, app.lang) {
            super::log::LogAction::Handled => {}
            super::log::LogAction::Edit(p, n) => {
                let result = app.open_editor(super::files_bridge::Origin::Files, p, n);
                if app.file_edit_open() {
                    app.push_return_frame(app.capture_current_return_frame(
                        super::return_stack::NavReturnReason::OpenInFiles,
                    ));
                }
                return Ok(result);
            }
            super::log::LogAction::OpenInFiles(path) => {
                let left = path.parent().unwrap_or(&path).to_owned();
                app.navigate(
                    Screen::Files,
                    super::NavIntent::OpenFiles { left, right: None },
                );
            }
            super::log::LogAction::OpenCommit => {
                let target = app.root.clone();
                app.navigate(Screen::Commit, super::NavIntent::OpenCommit(target));
            }
        }
        return Ok(Control::Changed);
    }
    if app.active == Screen::Commit {
        let selector = app.is_selector();
        match app.commit.handle(event, selector, app.lang) {
            super::commit::CommitAction::Handled => {}
            super::commit::CommitAction::Edit(path, line) => {
                app.install_editor(
                    super::files_bridge::Origin::Files,
                    path.clone(),
                    line.map(|n| super::EditorPosition {
                        line: n.saturating_sub(1),
                        scroll_top: n.saturating_sub(1),
                        ..Default::default()
                    }),
                    super::markdown(&path),
                    true,
                );
            }
            super::commit::CommitAction::OpenInFiles(path) => {
                let left = path.parent().unwrap_or(&path).to_owned();
                app.navigate(
                    Screen::Files,
                    super::NavIntent::OpenFiles { left, right: None },
                );
            }
        }
        return Ok(Control::Changed);
    }
    if let Event::Key(key) = event {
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
    let translated;
    let event = if app.active == Screen::Tree && !captures(app) {
        let Some(mapped) = app.local_event(event, "tree") else {
            return Ok(Control::Continue);
        };
        translated = mapped;
        &translated
    } else {
        event
    };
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
        Screen::Commit => app.commit.captures(),
        Screen::Log => app.log.captures(),
        Screen::Agents => app.roster.pult.captures(),
        Screen::Projects | Screen::Bookmarks => false,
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

pub(super) fn owns_capture(app: &WorkspaceApp, name: &str) -> bool {
    let p = &app.roster.pult;
    let s = &p.stage;
    if s.agent {
        return !s.pass_all
            && matches!(
                name,
                "workspace.toggle.board"
                    | "chat.terminal"
                    | "pane.paste"
                    | "pane.select.all"
                    | "pane.copy.session.id"
            );
    }
    matches!(name, "chat.find" | "chat.terminal")
        && s.layout
            .current()
            .and_then(|id| p.conversations.get(id))
            .is_some_and(|v| v.open && v.shortcut_ready(app.lang))
}

// Only intercept commands with a direct executor. Legacy commands already use
// the effective keymap in their screen; replaying their own key would recurse.
pub(super) fn personal(event: &Event, app: &mut WorkspaceApp) -> Option<Result<Control<AppEvent>>> {
    use super::actions_catalog::{SCOPE_EDITOR_SHELL, SCOPE_SETTINGS_KEYBOARD, scope_for_screen};
    use ratatui_crossterm::crossterm::event::{KeyCode, KeyEventKind, KeyModifiers};
    let Event::Key(k) = event else { return None };
    if k.kind != KeyEventKind::Press
        || app.navigation_open()
        || app.omni.search.is_open()
        || app.help.open
        || app.is_selector()
        || app.jobs_open()
        || app.cache_open()
        || app.composer_open()
        || app.project_picker.is_some()
        || app.keyboard_modal.is_some()
        || (app.active != Screen::Agents && captures(app))
        || app.embedded_focused()
        || (app.active == Screen::Worktrees && app.worktrees.has_blocking_overlay())
        || super::compare_ui::current(app).is_some_and(|c| c.listing())
    {
        return None;
    }
    let scope = if app.file_edit_open() && app.active != Screen::Settings {
        if matches!(k.code, KeyCode::Char(_))
            && !k
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        {
            return None;
        }
        SCOPE_EDITOR_SHELL.id
    } else {
        scope_for_screen(app.active, None)
    };
    let addr = app
        .local_action(event, scope)
        .or_else(|| {
            (app.active == Screen::Settings)
                .then(|| app.local_action(event, SCOPE_SETTINGS_KEYBOARD.id))
                .flatten()
        })
        .or_else(|| {
            app.local_action(event, super::actions_catalog::SCOPE_EVERYWHERE.id)
                .filter(|a| a.group() == "vibe.agents" && a.name() == "workspace.toggle.board")
        })?;
    if !app.user_keymap.is_modified(&addr, &app.actions.keymap) {
        return None;
    }
    match (addr.group(), addr.name()) {
        ("vibe.agents", "workspace.toggle.board") if app.active != Screen::Agents => {}
        (
            "vibe.agents",
            "browser.address"
            | "browser.find"
            | "browser.back"
            | "browser.forward"
            | "browser.reload"
            | "browser.hard.reload"
            | "browser.show.history"
            | "tabs.new.browser"
            | "chat.find"
            | "chat.terminal"
            | "workspace.toggle.board"
            | "stage.split.down"
            | "stage.split.right"
            | "stage.pane.title.set"
            | "stage.pane.title.clear"
            | "pane.paste"
            | "pane.select.all"
            | "pane.copy.session.id",
        ) => {
            let p = &app.roster.pult;
            let s = &p.stage;
            let id = s.layout.current();
            let chat = matches!(addr.name(), "chat.find" | "chat.terminal");
            let plain = matches!(k.code, KeyCode::Char(_))
                && !k
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
            if app.roster.active_tab() != 0
                || p.overlay_open()
                || s.hints.is_some()
                || s.link_popup
                || s.pass_all
                || s.prefix
                || s.consent_choice.is_some()
                || id
                    .and_then(|id| s.sessions.get(id))
                    .is_some_and(|v| v.display.find.is_some() || v.consent.is_some())
                || id
                    .and_then(|id| p.conversations.get(id))
                    .is_some_and(|v| v.open && (!chat || !v.shortcut_ready(app.lang)))
                || s.message.is_some()
                || s.pause_details
                || s.confirm_resume
                || s.unc
                || s.dialog.is_some()
                || s.page.is_some()
                || s.recovery.is_some()
                || (s.agent && (plain || id.is_none() || !owns_capture(app, addr.name())))
                || (p.browser_active()
                    && (plain
                        || !(addr.name().starts_with("browser.")
                            || addr.name() == "tabs.new.browser")
                        || p.browser.shortcut_captured()))
                || (s.link.is_some() && !p.browser_active())
            {
                return None;
            }
        }
        ("vibe.editor.shell", "symbol.workspace" | "review.note")
        | ("vibe.files", "markdown.new" | "markdown.open")
        | ("vibe.worktrees", "sidebar.right" | "checks" | "sleeping")
        | ("vibe.prefs", "keyboard.probe" | "keyboard.assistant") => {}
        _ => return None,
    }
    Some(super::shortcuts_view::run_action(app, &addr, false))
}
