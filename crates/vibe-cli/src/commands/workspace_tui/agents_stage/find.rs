#![deny(unsafe_code)]
use super::*;
impl Stage {
    pub(super) fn mapped_find_key(&mut self, k: KeyEvent, km: &vibe_actions::Keymap) -> bool {
        use crate::commands::tree::tui::keymap_bridge::event_to_key;
        let open = event_to_key(&Event::Key(k))
            .and_then(|key| km.scoped_stroke(key, "vibe.agents", |name| name == "pane.find"))
            .is_some();
        self.handle_find(k, open)
    }
    // Menu invocation is independent of the current shortcut.
    pub(super) fn find_key(&mut self, k: KeyEvent) -> bool {
        self.handle_find(k, true)
    }
    fn handle_find(&mut self, k: KeyEvent, open: bool) -> bool {
        if self.layout.rail {
            return false;
        }
        let Some(id) = self.layout.current() else {
            return false;
        };
        let Some(session) = self.sessions.get_mut(id) else {
            return false;
        };
        let display = &mut session.display;
        if open {
            display.find.get_or_insert_with(Default::default);
            return true;
        }
        let Some(find) = display.find.as_mut() else {
            return false;
        };
        if k.code == K::Esc {
            display.find = None;
            return true;
        }
        let Some(term) = session.terminal.as_ref() else {
            return true;
        };
        let Ok(t) = term.lock() else { return true };
        let mut query = find.query.clone();
        let step = match (k.code, k.modifiers - M::SHIFT) {
            (K::Enter | K::F(3), M::NONE) | (K::Char('g' | 'G' | 'п' | 'П'), M::CONTROL) => true,
            (K::Backspace, M::NONE) => {
                query.pop();
                false
            }
            (K::Char(c), M::NONE) if query.len() + c.len_utf8() <= 2048 => {
                query.push(c);
                false
            }
            _ => return true,
        };
        let old = find.active;
        let g = t.grid();
        if find.update(g, &query, false, false).is_err() {
            return true;
        }
        if step && !find.matches.is_empty() {
            find.active = old.filter(|i| *i < find.matches.len());
            find.step(k.modifiers.contains(M::SHIFT));
        }
        if let Some((line, _, _)) = find.active.and_then(|i| find.matches.get(i)) {
            display.scroll = g.history.len().saturating_sub(*line);
        }
        true
    }
}

#[test]
fn registered_search_replaces_both_old_pane_keys() {
    use super::super::actions_catalog::{WorkspaceActionBundle, user_keymap::UserKeymapState};
    let dir = tempfile::tempdir().unwrap();
    let row = vibe_settings::schema::register::inventory()
        .find(|r| r.id == "KEY-TERMINAL-SEARCH")
        .unwrap();
    std::fs::write(
        dir.path().join("settings.toml"),
        format!("{}='Ctrl+Alt+F8'", row.key),
    )
    .unwrap();
    let bundle = WorkspaceActionBundle::build();
    let state = UserKeymapState::from_path(dir.path().join("keymap.toml"), &bundle);
    let mut stage = Stage::default();
    let id = Id::Agent(vibe_agents::sets::HostQualifiedId {
        host: "local".into(),
        id: "one".into(),
    });
    stage.sessions.insert(id.clone(), Session::default());
    stage.order.push(id.clone());
    stage.layout.area = Rect::new(0, 0, 120, 32);
    stage.place(id.clone(), 1, false);
    stage.layout.rail = false;
    for (code, mods, open) in [
        (K::F(7), M::NONE, false),
        (K::Char('f'), M::CONTROL, false),
        (K::F(8), M::CONTROL | M::ALT, true),
    ] {
        stage.key(KeyEvent::new(code, mods), state.effective_keymap(), None);
        assert_eq!(stage.sessions[&id].display.find.is_some(), open);
    }
}
