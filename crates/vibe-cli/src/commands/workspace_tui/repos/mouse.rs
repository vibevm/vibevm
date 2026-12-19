#![deny(unsafe_code)]
use super::{Pane, ReposState};
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{theme::Theme, ui::hit_map::HitMap},
};
use ratatui_core::{buffer::Buffer, layout::Rect};

impl ReposState {
    pub(crate) fn draw_with_hits(
        &mut self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        lang: UiLang,
        hits: &mut HitMap,
    ) {
        if let Some(mode) = &self.cherry_pick {
            super::cherry_pick_render::draw_with_hits(mode, area, buf, theme, lang, hits);
            return;
        }
        super::render::draw_with_hits(self, area, buf, theme, lang, hits);
        super::preparation::draw(self, area, buf, theme, lang);
        super::surface::plain(area, buf, theme);
        if self.preparation.is_some() {
            hits.block(area);
        }
    }

    pub(crate) fn mouse_focus(&mut self, pane: u8) -> bool {
        if let Some(mode) = &mut self.cherry_pick {
            return mode.mouse_focus(pane);
        }
        if self.captures_keys() {
            return false;
        }
        self.pane = match pane {
            0 => Pane::Repos,
            1 => Pane::Packages,
            _ => return false,
        };
        true
    }

    pub(crate) fn mouse_select(&mut self, pane: u8, index: usize) -> bool {
        if let Some(mode) = &mut self.cherry_pick {
            return mode.mouse_select(pane, index);
        }
        if self.captures_keys() {
            return false;
        }
        let len = match pane {
            0 => self.visible_repos().len(),
            1 => self.visible_packages().len(),
            _ => return false,
        };
        if index >= len || !self.mouse_focus(pane) {
            return false;
        }
        if pane == 0 {
            if self.repo_selection != index {
                self.package_selection = 0;
            }
            self.repo_selection = index;
            self.load_selected(false);
        } else {
            self.package_selection = index;
        }
        true
    }
}
