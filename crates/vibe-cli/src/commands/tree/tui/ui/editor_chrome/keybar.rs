#![deny(unsafe_code)]
use super::{super::system::hint_bar::McKeyBar, contribution::EditorShellContribution};
use crate::commands::{tg_i18n::UiLang, tree::tui::theme::Theme};
use ratatui_core::{buffer::Buffer, layout::Rect};

pub(super) fn draw_slots(
    area: Rect,
    slots: &[(String, &str, &str)],
    theme: &Theme,
    buf: &mut Buffer,
) {
    McKeyBar::paint(area, slots, theme, buf);
}

/// Dispatch a click as the corresponding function key, just like keyboard input.
pub(crate) fn draw_keybar(
    area: Rect,
    lang: UiLang,
    contribution: &dyn EditorShellContribution,
    theme: &Theme,
    buf: &mut Buffer,
) -> Vec<(Rect, u8)> {
    draw_live(area, lang, contribution, theme, buf, &|_, n| {
        format!("F{n}")
    })
}
pub(super) fn draw_live(
    area: Rect,
    lang: UiLang,
    contribution: &dyn EditorShellContribution,
    theme: &Theme,
    buf: &mut Buffer,
    label: &dyn Fn(&str, u8) -> String,
) -> Vec<(Rect, u8)> {
    let extra = contribution.keybar_slots();
    let mut keys = vec![
        (1, lang.tr("Search", "Поиск")),
        (2, lang.tr("Save", "Сохранить")),
        (5, lang.tr("Go to", "Перейти")),
        (7, lang.tr("Find", "Найти")),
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
    keys.sort_unstable_by_key(|&(number, _)| number);
    let slots: Vec<_> = keys
        .iter()
        .map(|(n, text)| {
            let id = match n {
                1 => "search",
                2 => "save",
                5 => "goto.open",
                7 => "find",
                10 => "close",
                9 => "ribbon",
                _ => extra.iter().find(|s| s.number == *n).unwrap().action,
            };
            (label(id, *n), *text, *text)
        })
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
