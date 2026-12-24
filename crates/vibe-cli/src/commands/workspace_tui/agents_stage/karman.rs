#![deny(unsafe_code)]
use super::*;
use vibe_agents::transfer::{Fragment, Provenance};
impl Stage {
    pub(super) fn remember(&mut self, text: String, quote: bool) {
        let Some(id) = self.layout.current() else {
            return;
        };
        let provenance = Provenance {
            agent_id: Some(id.key().id.clone()),
            terminal_title: Some(self.title(id).to_owned()),
            captured_at_ms: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64,
            ..Default::default()
        };
        if quote
            || self
                .pocket
                .capture(Fragment::output(&text, None, provenance))
                .unwrap_or(false)
        {
            self.captured = Some((text, quote));
        }
    }
    pub(super) fn selection_key(&mut self, k: KeyEvent) -> bool {
        if !(k.modifiers - M::SHIFT).is_empty() {
            return false;
        }
        let K::Char(c) = k.code else { return false };
        let screen = k.modifiers.contains(M::SHIFT) || c.is_uppercase();
        let quote = matches!(c, 'w' | 'ц');
        if matches!(c, 'c' | 'C' | 'с' | 'С') {
            self.action(
                if screen {
                    "pane.copy.screen"
                } else {
                    "pane.copy.clean"
                },
                None,
            );
            return true;
        }
        if screen || !quote && !matches!(c, 'd' | 'в') {
            return false;
        }
        let Some(session) = self.layout.current().and_then(|id| self.sessions.get(id)) else {
            return false;
        };
        let Some(term) = session.terminal.clone() else {
            return false;
        };
        let Ok(t) = term.lock() else { return true };
        let display = &session.display;
        let grid = t
            .grid()
            .viewport(display.scroll.min(t.grid().history.len()));
        if let Some(text) = display
            .selection
            .and_then(|sel| sel.text(&grid, false, false))
        {
            drop(t);
            self.remember(text, quote);
            self.status = match (self.ru, quote) {
                (true, true) => "Цитата для сообщения",
                (true, false) => "В Кармане",
                (false, true) => "Message quote",
                (false, false) => "In Pocket",
            }
            .into();
        }
        true
    }
}
