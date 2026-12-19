#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-037#f1-search");
use super::super::{
    render::{dialog, hint, localized},
    theme::Theme,
    ui::system::{
        modal::{MenuItem, Modal, ModalBlock, ModalKind},
        wrap,
    },
};
use super::SearchState;
use crate::commands::tg_i18n::UiLang;
use ratatui_core::{buffer::Buffer, layout::Rect};
use vibe_actions::search::SearchRow;
fn category(l: UiLang, name: &str) -> &str {
    l.tr(
        name,
        match name {
            "All" => "Все",
            "Packages" => "Пакеты",
            "Cards" => "Карточки",
            "Actions" => "Действия",
            _ => name,
        },
    )
}
pub fn draw(area: Rect, buf: &mut Buffer, state: &SearchState, theme: &Theme, l: UiLang) {
    let tabs = state
        .tabs
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let name = category(l, &t.title);
            if state.tab_idx == i {
                format!("[{name}]")
            } else {
                name.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    let query = format!(
        "> {}_",
        wrap::truncate_head(
            &state.query,
            area.width.min(80).saturating_sub(12) as usize,
            theme.tier()
        )
    );
    // Keep the query and tabs pinned even as the result cursor moves.
    let capacity = usize::from(area.height.saturating_sub(10).max(1));
    let start = (state.selected_row + 1).saturating_sub(capacity);
    let mut items = Vec::new();
    let mut group = None;
    let mut headings = Vec::new();
    for row in state.rows.iter().skip(start).take(capacity) {
        if let SearchRow::Header { title, count, .. } = row {
            headings.push(format!("{} ({count})", category(l, title)));
        }
    }
    let mut headings = headings.iter();
    for (i, row) in state.rows.iter().enumerate().skip(start).take(capacity) {
        match row {
            SearchRow::Header { .. } => group = headings.next().map(String::as_str),
            SearchRow::Hit(h) => {
                items.push(MenuItem {
                    group: group.take(),
                    label: &h.primary,
                    key: localized(l, h.secondary.as_deref().unwrap_or_default()),
                    danger: false,
                    active: i == state.selected_row,
                });
            }
        }
    }
    let results = if items.is_empty() {
        ModalBlock::Note(l.tr("No results", "Ничего не найдено"))
    } else {
        ModalBlock::MenuItems(items)
    };
    let spec = dialog(
        ModalKind::List,
        l.tr("Search Everywhere", "Поиск везде"),
        vec![
            ModalBlock::Heading(&query),
            ModalBlock::Note(&tabs),
            results,
        ],
        vec![
            hint("Enter", l.tr("Run", "Выполнить"), 0),
            hint("Esc", l.tr("Close", "Закрыть"), 1),
            hint("Shift+Left/Right", l.tr("Category", "Раздел"), 2),
            hint("Up/Down", l.tr("Select", "Выбор"), 3),
        ],
    );
    Modal::paint(area, &spec, theme, buf);
}
