use super::ReposState;
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{theme::Theme, ui::Window},
};
use ratatui_core::{buffer::Buffer, layout::Rect, text::Line};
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
        let inner = Window::centered(
            area,
            buf,
            Line::styled(
                lang.tr(" Full preview · Esc ", " Полное превью · Esc "),
                theme.title(),
            ),
            area.width.saturating_sub(2),
            area.height.saturating_sub(2),
            theme,
        );
        super::preview::panel(inner, &state.preview.view, true, false, buf, theme, lang);
        return;
    }
    if let Some(card) = &mut state.profile.card {
        card.draw_with_hits(area, buf, theme, lang, &state.preview.view, hits);
        return;
    }
    if let Some(card) = &state.profile.repo_card {
        super::repo_card_render::draw(card, area, buf, theme, lang);
    }
}
