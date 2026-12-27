#![deny(unsafe_code)]
use super::*;
impl ViewState {
    pub fn shortcut_ready(&self, lang: UiLang) -> bool {
        !self.input.active && self.find.is_none() && self.interaction.hint(lang).is_empty()
    }
    pub fn start_find(&mut self) {
        self.open = true;
        self.changes = false;
        self.find.get_or_insert_default();
    }
    pub(super) fn find_key(&mut self, k: KeyEvent) {
        let Some(query) = &mut self.find else { return };
        match k.code {
            K::Esc => self.find = None,
            K::Backspace => {
                query.pop();
            }
            K::Char(c) if !k.modifiers.intersects(M::CONTROL | M::ALT) && query.len() < 4096 => {
                query.push(c)
            }
            _ => (),
        }
    }
    pub(super) fn draw_find(&self, p: &mut Paint, footer: Rect) {
        if let Some(q) = &self.find {
            p.clear(footer);
            p.line(
                footer,
                0,
                format!("{}: {q}_ · Esc", p.tr("Find", "Найти")),
                p.style(Role::Iris),
            );
        }
    }
    pub(super) fn match_offset(&self, lines: &[ratatui_core::text::Line<'_>]) -> Option<usize> {
        let q = self.find.as_ref().filter(|q| !q.is_empty())?.to_lowercase();
        lines
            .iter()
            .position(|line| line.to_string().to_lowercase().contains(&q))
    }
}
