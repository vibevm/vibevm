#![deny(unsafe_code)]
use super::super::{NavIntent, keyboard_modal::KeyboardModal, shell};
use super::*;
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
    if !a.evaluate(&WorkspaceActionCtx::live(app)).enabled {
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
