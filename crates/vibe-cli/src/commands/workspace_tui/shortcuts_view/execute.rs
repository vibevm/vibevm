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
            let _ = app.navigation_event(&Event::Key(KeyEvent::new(K::F(1), M::NONE)), false)?;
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
            let a = app.actions.registry.get(&entry.addr).unwrap();
            if entry.disabled {
                return changed;
            }
            if entry.group == 2
                && let Some(target) = screen_for_scope(a.scope().id)
            {
                app.help.open = false;
                app.navigate(target, NavIntent::Plain);
                return changed;
            }
            if !a.evaluate(&WorkspaceActionCtx::live(app)).enabled {
                return changed;
            }
            let addr = entry.addr.clone();
            app.help.open = false;
            match (addr.group(), addr.name()) {
                ("vibe.prefs", "keyboard.probe") => {
                    app.keyboard_modal = Some(KeyboardModal::key_probe())
                }
                ("vibe.prefs", "keyboard.assistant") if !app.is_selector() => {
                    app.keyboard_modal = Some(KeyboardModal::assistant())
                }
                ("core", "zen") => app.toggle_mode(),
                ("core", "cache") => app.open_cache(),
                ("core", "search") => return apply(app, Effect::Search, true),
                ("core", id) if id.starts_with("screen.") => {
                    if let Some(target) = screen_for_scope(&id[7..]) {
                        app.navigate(target, NavIntent::Plain);
                    }
                }
                _ => {
                    let bindings = app.actions.keymap.bindings_for(&addr);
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
        }
    }
    changed
}
fn event(key: vibe_actions::Key) -> Option<Event> {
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
