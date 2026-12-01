use super::TgState;
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{theme::Theme, ui::hit_map::HitMap},
};
use ratatui_core::{buffer::Buffer, layout::Rect};

impl TgState {
    pub(crate) fn draw_with_hits(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        lang: UiLang,
        hits: &mut HitMap,
    ) {
        super::render::draw_with_hits(self, area, buf, theme, lang, hits);
        super::routing::draw_inline(self, area, buf, theme, lang);
        if self.captures_keys() {
            hits.block(area);
        }
        self.overlay.draw_with_hits(area, buf, theme, lang, hits);
        self.torrent_modal.draw(area, buf, theme, lang, hits);
        if let Some(share) = &self.share {
            share.draw_with_hits(area, buf, theme, lang, hits);
        }
    }

    pub(crate) fn mouse_select(&mut self, pane: u8, index: usize) -> bool {
        if self.captures_keys() || pane != 0 || index >= self.rows().len() {
            return false;
        }
        self.selected = index;
        true
    }

    pub(crate) fn mouse_focus(&mut self, pane: u8) -> bool {
        if self.captures_keys() {
            return false;
        }
        self.focus = match pane {
            0 => super::NetworkFocus::Tree,
            1 => super::NetworkFocus::Details,
            _ => return false,
        };
        true
    }

    pub(crate) fn mouse_open_key(&self) -> ratatui_crossterm::crossterm::event::KeyCode {
        use ratatui_crossterm::crossterm::event::KeyCode;
        if matches!(self.selected_node(), Some(super::Row::SpotRepo(..))) {
            KeyCode::Enter
        } else {
            KeyCode::Char(' ')
        }
    }
}
