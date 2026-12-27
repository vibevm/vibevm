#![deny(unsafe_code)]
use super::super::{NavIntent, keyboard_modal::KeyboardModal, shell};
use super::*;
mod stage;
type Result = anyhow::Result<Control<AppEvent>>;
pub(super) fn apply(app: &mut WorkspaceApp, effect: Effect, modal: bool) -> Result {
    let changed = Ok(Control::Changed);
    match effect {
        Effect::Stay => {}
        Effect::Close if modal => app.help.open = false,
        Effect::Close => {
            if let Some(s) = &mut app.settings {
                s.form_focused = false;
            }
        }
        Effect::Probe => {
            app.help.open = false;
            app.keyboard_modal = Some(KeyboardModal::key_probe());
        }
        Effect::Search => {
            app.help.open = false;
            let _ = app.open_search_action(false)?;
            if app.omni.search.is_open() {
                app.omni.search.query.clone_from(&app.help.modal.query);
                app.refresh_search_items();
            } else {
                app.help.open = true;
            }
        }
        Effect::Run => {
            let Some(entry) = app.help.modal.selected() else {
                return changed;
            };
            if entry.disabled {
                return changed;
            }
            return run_action(app, &entry.addr.clone(), entry.group == 2);
        }
    }
    changed
}
pub(super) fn run(app: &mut WorkspaceApp, addr: &ActionAddr, other_screen: bool) -> Result {
    let changed = Ok(Control::Changed);
    let Some(a) = app.actions.registry.get(addr) else {
        return changed;
    };
    if other_screen && let Some(target) = screen_for_scope(a.scope().id) {
        app.help.open = false;
        app.navigate(target, NavIntent::Plain);
        return changed;
    }
    let mut context = WorkspaceActionCtx::live(app);
    // The local owner can handle its own shortcuts while unrelated actions stay blocked.
    if addr.group() == "vibe.agents"
        && !app.help.open
        && app.active == Screen::Agents
        && super::super::shell_dispatch::owns_capture(app, addr.name())
    {
        let mut local = WorkspaceActionCtx::capture(app);
        local.captures_keys = false;
        context.insert(local);
    }
    if !a.evaluate(&context).enabled {
        return changed;
    }
    app.help.open = false;
    match (addr.group(), addr.name()) {
        ("vibe.prefs", "keyboard.probe") => app.keyboard_modal = Some(KeyboardModal::key_probe()),
        ("vibe.prefs", "keyboard.assistant") if !app.is_selector() => {
            app.keyboard_modal = Some(KeyboardModal::assistant())
        }
        ("vibe.editor" | "vibe.markdown.editor", "toggle.zen") => {
            app.toggle_editor_zen(std::time::Instant::now())
        }
        ("vibe.worktrees", "sidebar.right") => {
            let mut prefs = app.worktree_prefs;
            prefs.right_pane_visible = !prefs.right_pane_visible;
            app.apply_worktree_prefs(prefs);
        }
        ("vibe.worktrees", "checks") => {
            let mut prefs = app.worktree_prefs;
            prefs.right_pane_visible = true;
            app.apply_worktree_prefs(prefs);
            let p = &app.roster.pult;
            let selected = app.worktrees.selected_worktree_path();
            let checks = p
                .conversations
                .iter()
                .filter_map(|(id, v)| {
                    let session = p.stage.sessions.get(id)?;
                    (Some(&session.root) == selected.as_ref()).then_some(v)
                })
                .filter(|v| !v.tests.is_empty())
                .map(|v| v.tests.as_str())
                .collect::<Vec<_>>()
                .join(" · ");
            app.worktree_notice(if checks.is_empty() {
                app.lang.tr("No checks reported", "Нет данных о проверках")
            } else {
                &checks
            });
        }
        ("vibe.editor.shell", "symbol.workspace") => {
            let _ = app.open_search_action(false)?;
        }
        ("vibe.editor.shell", "review.note") => {
            use super::super::agents_pult::conversation::Action;
            let p = &mut app.roster.pult;
            if let Some(editor) = &app.file_edit
                && let Some(id) = p.stage.layout.current()
                && let Some(session) = p.stage.sessions.get(id).filter(|s| s.local)
                && let Ok(path) = editor.path.strip_prefix(&session.root)
                && let Some(view) = p.conversations.get_mut(id)
                && view.request.is_none()
            {
                view.request = Some(Action::Note(path.to_string_lossy().into_owned(), 0));
                view.open = true;
            } else {
                app.invoke_editor_command(
                    ActionAddr::new("vibe.editor.shell", "review.popup").unwrap(),
                );
            }
        }
        ("vibe.files", "markdown.new" | "markdown.open") => {
            if app.files.captures() {
                return changed;
            }
            let new = addr.name() == "markdown.new";
            let key = if new {
                KeyEvent::new(K::F(4), M::SHIFT)
            } else {
                KeyEvent::new(K::Char('?'), M::ALT)
            };
            app.files.handle(&Event::Key(key), &mut app.dir_cache);
            if app.files.captures() {
                for c in (if new { "untitled.md" } else { ".md" }).chars() {
                    app.files.handle(
                        &Event::Key(KeyEvent::new(K::Char(c), M::NONE)),
                        &mut app.dir_cache,
                    );
                }
            }
        }
        ("vibe.agents", "workspace.toggle.board") => {
            use crate::commands::tree::tui::settings::ui_prefs::WorktreeViewMode;
            let mut prefs = app.worktree_prefs;
            prefs.default_view = if prefs.default_view == WorktreeViewMode::Bricks {
                WorktreeViewMode::List
            } else {
                WorktreeViewMode::Bricks
            };
            if app.active == Screen::Worktrees || app.navigate(Screen::Worktrees, NavIntent::Plain)
            {
                app.apply_worktree_prefs(prefs);
            }
        }
        ("vibe.agents", "browser.address") => {
            let p = &mut app.roster.pult;
            if p.browser_active() {
                p.browser_event(&Event::Key(KeyEvent::new(K::Char('l'), M::CONTROL)));
            } else {
                p.stage.status = app
                    .lang
                    .tr(
                        "Open a browser tab first",
                        "Сначала откройте вкладку браузера",
                    )
                    .into();
            }
        }
        (
            "vibe.agents",
            "tabs.new.browser"
            | "browser.find"
            | "browser.back"
            | "browser.forward"
            | "browser.reload"
            | "browser.hard.reload"
            | "browser.show.history",
        ) => app.roster.pult.browser_command(addr.name()),
        (
            "vibe.agents",
            "chat.find"
            | "chat.terminal"
            | "stage.split.down"
            | "stage.split.right"
            | "stage.pane.title.set"
            | "stage.pane.title.clear"
            | "pane.paste"
            | "pane.select.all"
            | "pane.copy.session.id",
        ) => stage::run(app, addr.name()),
        ("vibe.worktrees", "sleeping") => {
            app.sidebar_key(K::Char('b'));
        }
        ("core", "zen") => app.toggle_mode(),
        ("core", "cache") => app.open_cache(),
        ("core", "palette") => {
            return Ok(app.open_search_action(true)?.unwrap_or(Control::Changed));
        }
        ("core", "search") => return apply(app, Effect::Search, true),
        ("core", id) if id.starts_with("screen.") => {
            if let Some(target) = screen_for_scope(&id[7..]) {
                app.navigate(target, NavIntent::Plain);
            }
        }
        _ => {
            let bindings = app.user_keymap.effective_keymap().bindings_for(addr);
            let Some(binding) = bindings.first() else {
                app.help.open = true;
                return changed;
            };
            let keys = binding.chord.clone();
            let mut result = Control::Changed;
            for key in keys {
                if let Some(event) = event(key) {
                    result = shell::handle(&event, app)?;
                }
            }
            return Ok(result);
        }
    }
    changed
}
pub(in crate::commands::workspace_tui) fn event(key: vibe_actions::Key) -> Option<Event> {
    use vibe_actions::{KeyCode as Code, KeyModifiers as Mods};
    let mut mods = M::NONE;
    for (flag, m) in [
        (Mods::CTRL, M::CONTROL),
        (Mods::ALT, M::ALT),
        (Mods::SHIFT, M::SHIFT),
    ] {
        if key.mods.contains(flag) {
            mods |= m;
        }
    }
    let code = match key.code {
        Code::Char(c) => K::Char(c),
        Code::Space => K::Char(' '),
        Code::F(n) => K::F(n),
        Code::DoubleShift => return None,
        Code::Enter => K::Enter,
        Code::Tab => K::Tab,
        Code::BackTab => K::BackTab,
        Code::Esc => K::Esc,
        Code::Backspace => K::Backspace,
        Code::Delete => K::Delete,
        Code::Insert => K::Insert,
        Code::Home => K::Home,
        Code::End => K::End,
        Code::PageUp => K::PageUp,
        Code::PageDown => K::PageDown,
        Code::Up => K::Up,
        Code::Down => K::Down,
        Code::Left => K::Left,
        Code::Right => K::Right,
    };
    Some(Event::Key(KeyEvent::new(code, mods)))
}

#[test]
fn unbound_commands_invoke_without_replaying_keys() {
    for name in ["markdown.new", "markdown.open"] {
        let (_tmp, mut app) = super::tests::fixture(Screen::Files);
        let addr = ActionAddr::new("vibe.files", name).unwrap();
        let _ = run(&mut app, &addr, false).unwrap();
        assert!(app.files.captures(), "{name}");
    }
    let (_tmp, mut app) = super::tests::fixture(Screen::Worktrees);
    let before = app.worktree_prefs.right_pane_visible;
    let _ = run(
        &mut app,
        &ActionAddr::new("vibe.worktrees", "sidebar.right").unwrap(),
        false,
    )
    .unwrap();
    assert_ne!(before, app.worktree_prefs.right_pane_visible);
    let _ = run(
        &mut app,
        &ActionAddr::new("vibe.worktrees", "checks").unwrap(),
        false,
    )
    .unwrap();
    assert!(app.worktree_prefs.right_pane_visible && app.flash.is_some());
}
