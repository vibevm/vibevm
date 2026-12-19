#![deny(unsafe_code)]
use super::{super::system::hint_bar::McKeyBar, contribution::EditorShellContribution};
use crate::commands::{tg_i18n::UiLang, tree::tui::theme::Theme};
use ratatui_core::{buffer::Buffer, layout::Rect};

/// Dispatch a click as the corresponding function key, just like keyboard input.
pub(crate) fn draw_keybar(
    area: Rect,
    lang: UiLang,
    contribution: &dyn EditorShellContribution,
    theme: &Theme,
    buf: &mut Buffer,
) -> Vec<(Rect, u8)> {
    let extra = contribution.keybar_slots();
    let mut keys = vec![
        (2, lang.tr("Save", "Сохранить")),
        (7, lang.tr("Find", "Поиск")),
        (9, lang.tr("Ribbon", "Лента")),
        (10, lang.tr("Close", "Закрыть")),
    ];
    for number in [3, 4] {
        if let Some(slot) = extra
            .iter()
            .find(|s| s.number == number && !s.label.is_empty())
        {
            keys.push((number, &slot.label));
        }
    }
    let slots: Vec<_> = keys
        .iter()
        .map(|(n, label)| (format!("F{n}"), *label, *label))
        .collect();
    let area = area.intersection(buf.area);
    McKeyBar::paint(area, &slots, theme, buf)
        .into_iter()
        .map(|span| {
            (
                Rect::new(span.x, area.y, span.width, 1),
                keys[span.original_index].0,
            )
        })
        .collect()
}
