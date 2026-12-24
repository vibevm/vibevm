#![deny(unsafe_code)]
use super::*;
impl Stage {
    pub(super) fn find_key(&mut self, k: KeyEvent) -> bool {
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
        if matches!(
            (k.code, k.modifiers),
            (K::F(7), M::NONE) | (K::Char('f' | 'F' | 'а' | 'А'), M::CONTROL)
        ) {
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
