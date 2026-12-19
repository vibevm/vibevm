#![deny(unsafe_code)]
use super::ReposState;
use crate::commands::{tg_i18n::UiLang, tree::tui::theme::Theme};
use ratatui_core::{buffer::Buffer, layout::Rect};
pub(super) fn draw(
    state: &mut ReposState,
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
    hits: &mut crate::commands::tree::tui::ui::hit_map::HitMap,
) {
    if let Some(share) = &mut state.profile.share {
        share.draw_with_hits(area, buf, theme, lang, hits);
        return;
    }
    if state.preview.full {
        use super::surface::*;
        let mut modal = spec(
            ModalKind::Message,
            lang.tr("Full preview", "Полное превью"),
            area.width,
        );
        let width = " ".repeat(area.width.into());
        modal
            .blocks
            .push(canvas(&width, area.height.saturating_sub(4).into()));
        modal
            .hint_entries
            .push(hint("Esc", lang.tr("Close", "Закрыть")));
        let inner = Modal::paint(area, &modal, theme, buf).body;
        super::preview::panel(inner, &state.preview.view, true, false, buf, theme, lang);
        return;
    }
    if let Some(card) = &mut state.profile.card {
        card.draw_with_hits(area, buf, theme, lang, &state.preview.view, hits);
        return;
    }
    if let Some(card) = &state.profile.repo_card {
        super::repo_card_render::draw(card, area, buf, theme, lang);
        super::repo_card_render::confirmation(card, area, buf, theme, lang, hits);
    }
}
