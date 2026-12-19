#![deny(unsafe_code)]
//! Search Everywhere: keep the query and category visible while the result list scrolls.

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-settings/PROP-041#settings-search");

use super::super::render::hint;
use super::SearchState;
use crate::commands::tree::tui::{
    theme::Theme,
    ui::system::{
        modal::{ListRow, Modal, ModalBlock, ModalKind, ModalSpec},
        wrap::truncate_head,
    },
};
use ratatui_core::{buffer::Buffer, layout::Rect};
use vibe_actions::search::SearchRow;

pub(crate) fn draw(
    area: Rect,
    buf: &mut Buffer,
    state: &SearchState,
    theme: &Theme,
    lang: crate::commands::tg_i18n::UiLang,
) {
    let query = format!(
        "> {}_",
        truncate_head(
            &state.query,
            usize::from(area.width.saturating_sub(12)),
            theme.tier()
        )
    );
    let tabs = state
        .tabs
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let title = chrome_title(&t.title, lang);
            if i == state.tab_idx {
                format!("[{title}]")
            } else {
                title.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("  ");
    let labels: Vec<_> = state
        .rows
        .iter()
        .map(|row| match row {
            SearchRow::Header { title, count, .. } => {
                format!("{}  {count}", chrome_title(title, lang).to_uppercase())
            }
            SearchRow::Hit(h) => format!(
                "  {}  {}",
                h.primary,
                h.secondary.as_deref().unwrap_or_default()
            ),
        })
        .collect();
    let mut blocks = vec![ModalBlock::Heading(&query), ModalBlock::Note(&tabs)];
    let room = area.height.saturating_sub(12).max(1) as usize;
    let start = (state.selected_row + 1).saturating_sub(room);
    blocks.push(ModalBlock::ListRows(
        labels
            .iter()
            .enumerate()
            .skip(start)
            .take(room)
            .map(|(i, label)| ListRow {
                label,
                active: i == state.selected_row,
            })
            .collect(),
    ));
    let spec = ModalSpec {
        kind: ModalKind::List,
        title: lang.tr("Search settings", "Поиск настроек"),
        blocks,
        buttons: vec![],
        focused_button: 0,
        max_width: 100,
        max_height: area.height,
        hint_entries: vec![
            hint("Enter", lang.tr("Open", "Открыть"), 0),
            hint("Tab", lang.tr("Category", "Категория"), 2),
            hint("↑/↓", lang.tr("Select", "Выбор"), 3),
            hint("Esc", lang.tr("Close", "Закрыть"), 1),
        ],
    };
    let layout = Modal::paint(area, &spec, theme, buf);
    // Match ranges are byte offsets. Style only the visible cells, retaining
    // the modal cursor and the system truncation marker on narrow screens.
    use crate::commands::tree::tui::ui::system::{style::SystemStyle, wrap::display};
    use ratatui_core::{
        style::{Modifier, Style},
        text::Line,
    };
    for (index, rect) in layout.items {
        let row = start + index;
        let SearchRow::Hit(hit) = &state.rows[row] else {
            continue;
        };
        let selected = row == state.selected_row;
        if !selected && !hit.enabled {
            buf.set_style(rect, SystemStyle(theme).muted());
        }
        let x = rect.x + u16::from(selected && SystemStyle(theme).mono());
        for &(from, to) in &hit.match_ranges {
            let (Some(prefix), Some(matched)) =
                (hit.primary.get(..from), hit.primary.get(from..to))
            else {
                continue;
            };
            let offset = Line::raw(display(prefix, theme.tier())).width() + 2;
            let width = Line::raw(display(matched, theme.tier())).width();
            let left = x.saturating_add(u16::try_from(offset).unwrap_or(u16::MAX));
            let len = usize::from(rect.right().saturating_sub(left)).min(width);
            if len > 0 {
                buf.set_style(
                    Rect::new(left, rect.y, len as u16, 1),
                    Style::default().add_modifier(Modifier::BOLD),
                );
            }
        }
    }
}

fn chrome_title(title: &str, lang: crate::commands::tg_i18n::UiLang) -> &str {
    match title {
        "All" => lang.tr("All", "Все"),
        "Settings" => lang.tr("Settings", "Настройки"),
        "Actions" => lang.tr("Actions", "Действия"),
        _ => title,
    }
}
