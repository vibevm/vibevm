#![deny(unsafe_code)]
use super::widgets::*;
use super::{ContribState, Pane, helpers::safe, modals};
use crate::commands::tree::tui::ui::hit_map::{HitMap, HitTarget};
use crate::commands::tree::tui::ui::system::{
    empty::EmptyState, panel::Panel, table::*, wrap::display,
};
use crate::commands::workspace_tui::tui_store::contrib::EVERYTHING_AREA_ID;
use crate::commands::{tg_i18n::UiLang, tree::tui::theme::Theme};
use ratatui_core::{
    buffer::Buffer,
    layout::{Constraint, Layout, Rect},
    text::Line,
    widgets::Widget,
};
use ratatui_widgets::paragraph::Paragraph;

#[cfg(test)]
pub(super) fn draw(
    state: &mut ContribState,
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
) {
    draw_with_hits(state, area, buf, theme, lang, &mut HitMap::default());
}

pub(super) fn draw_with_hits(
    state: &mut ContribState,
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
    hits: &mut HitMap,
) {
    let [body, footer] = Layout::vertical([Constraint::Min(0), Constraint::Length(3)]).areas(area);
    let [left, right] = if body.width < 76 {
        Layout::vertical([Constraint::Percentage(40), Constraint::Percentage(60)]).areas(body)
    } else {
        Layout::horizontal([Constraint::Percentage(36), Constraint::Percentage(64)]).areas(body)
    };
    hits.push(left, HitTarget::Pane(0));
    hits.push(right, HitTarget::Pane(1));
    let mut row_targets = Vec::new();
    let mono = theme.tier().uses_ascii_frames();
    let star = if mono { "*" } else { "★" };
    let inner = Panel::paint(
        left,
        lang.tr("Areas", "Области"),
        state.pane == Pane::Areas,
        theme,
        buf,
    );
    let mut rows = Vec::new();
    let mut selected_row = 0;
    for index in state.visible_areas() {
        let a = &state.store.areas[index];
        let selected = index == state.area_selection;
        if selected {
            selected_row = rows.len();
        }
        let open = !state.folded.contains(&a.id) || !state.filter.is_empty();
        let staged = a
            .package_ids
            .iter()
            .filter(|id| state.store.is_staged_in(&a.id, id))
            .count();
        let target = state
            .store
            .area_publish_defaults
            .iter()
            .find(|d| d.area_id == a.id)
            .map(|d| d.settings.target_alias.as_str())
            .unwrap_or("");
        row_targets.push((HitTarget::Row { pane: 0, index }, None));
        rows.push(Line::styled(
            format!(
                "{} {} {}  {}/{}  {}",
                if open { "▾" } else { "▸" },
                if state.store.default_area_id == a.id {
                    star
                } else {
                    " "
                },
                if a.id == EVERYTHING_AREA_ID {
                    lang.tr("Everything", "Всё").into()
                } else {
                    safe(&a.name)
                },
                staged,
                a.package_ids.len(),
                safe(target)
            ),
            if selected && state.pane == Pane::Areas {
                theme.row_selection()
            } else {
                theme
                    .text()
                    .add_modifier(ratatui_core::style::Modifier::BOLD)
            },
        ));
        if open {
            for id in &a.package_ids {
                if !state.filter.is_empty() && !state.matches(&a.name) && !state.package_matches(id)
                {
                    continue;
                }
                let name = state.coordinate(id).unwrap_or(id);
                let package_index = a
                    .package_ids
                    .iter()
                    .filter(|candidate| {
                        state.filter.is_empty()
                            || state.matches(&a.name)
                            || state.package_matches(candidate)
                    })
                    .position(|candidate| candidate == id)
                    .unwrap_or(0);
                row_targets.push((
                    HitTarget::ContribNested {
                        area: index,
                        index: package_index,
                        toggle: false,
                    },
                    Some(HitTarget::ContribNested {
                        area: index,
                        index: package_index,
                        toggle: true,
                    }),
                ));
                rows.push(Line::styled(
                    format!(
                        "   [{}] {}",
                        if state.store.is_staged_in(&a.id, id) {
                            "✓"
                        } else {
                            " "
                        },
                        safe(name)
                    ),
                    theme.dim(),
                ));
            }
        }
    }
    let h = usize::from(inner.height);
    let start = selected_row.saturating_sub(h.saturating_sub(1));
    for (offset, (target, checkbox)) in row_targets.into_iter().skip(start).take(h).enumerate() {
        let rect = Rect::new(inner.x, inner.y + offset as u16, inner.width, 1);
        let row = table_row(
            rect,
            selected_row == start + offset,
            state.pane == Pane::Areas,
            theme,
            buf,
        );
        let value = rows[start + offset].to_string();
        buf.set_stringn(
            row.x,
            row.y,
            display(&value, theme.tier()),
            row.width as usize,
            if selected_row == start + offset {
                Default::default()
            } else {
                rows[start + offset].style
            },
        );
        hits.push(rect, target);
        if let Some(checkbox) = checkbox {
            hits.push(
                Rect::new(
                    row.x.saturating_add(3),
                    inner.y + offset as u16,
                    row.width.saturating_sub(3).min(3),
                    1,
                ),
                checkbox,
            );
        }
        if let HitTarget::Row { pane, index } = target {
            hits.push(
                Rect {
                    width: row.width.min(1),
                    ..row
                },
                HitTarget::ToggleRow { pane, index },
            );
        }
    }
    let total = rows.len();
    if total == 0 {
        EmptyState::paint(
            inner,
            lang.tr("No matching areas", "Нет подходящих областей"),
            None,
            theme,
            buf,
        );
    }
    scrollbar(inner, total, start, buf, theme);
    let inner = Panel::paint(
        right,
        lang.tr("Deploy Workbench", "Публикация"),
        state.pane == Pane::Packages,
        theme,
        buf,
    );
    let mut lines = Vec::new();
    let area_id = state.selected_area_id();
    let all = state
        .store
        .areas
        .get(state.area_selection)
        .map(|a| a.package_ids.len())
        .unwrap_or(0);
    let staged = state
        .store
        .areas
        .get(state.area_selection)
        .map(|a| {
            a.package_ids
                .iter()
                .filter(|id| state.store.is_staged_in(area_id, id))
                .count()
        })
        .unwrap_or(0);
    let name = state
        .store
        .areas
        .get(state.area_selection)
        .map(|a| {
            if a.id == EVERYTHING_AREA_ID {
                lang.tr("Everything", "Всё").to_owned()
            } else {
                safe(&a.name)
            }
        })
        .unwrap_or_default();
    lines.push(Line::styled(
        format!(
            "{} {}  {} {}/{}",
            name,
            if state.store.default_area_id == area_id {
                star
            } else {
                ""
            },
            lang.tr("Staged:", "Выбрано:"),
            staged,
            all
        ),
        theme
            .text()
            .add_modifier(ratatui_core::style::Modifier::BOLD),
    ));
    lines.push(Line::styled(
        format!(
            "[{}] {} ({staged})",
            state.shortcut("deploy", "P"),
            lang.tr("Deploy Staged", "Опубликовать выбранные")
        ),
        theme.status_info(),
    ));
    let deploy_width = lines[1].width().min(inner.width as usize) as u16;
    Paragraph::new(lines).render(inner, buf);
    let cols = [
        column("check", "", 3, None),
        column("name", lang.tr("Package", "Пакет"), 10, None),
        column("version", lang.tr("Version", "Версия"), 8, Some(1)),
        column("target", lang.tr("Target", "Цель"), 9, Some(0)),
        column("status", lang.tr("Status", "Статус"), 9, Some(2)),
    ];
    let geom = TableGeometry::plan(inner.width.saturating_sub(u16::from(mono)), &cols);
    if inner.height >= 3 {
        let header = table_row(
            Rect {
                y: inner.y + 2,
                height: 1,
                ..inner
            },
            false,
            false,
            theme,
            buf,
        );
        paint_table_header(header, &geom, &cols, theme, buf);
    }
    if inner.height > 1
        && let Some(key) = state.keys.primary(
            super::bindings::GROUP,
            "deploy",
            ratatui_crossterm::crossterm::event::KeyEvent::from(
                ratatui_crossterm::crossterm::event::KeyCode::Char('P'),
            ),
        )
    {
        hits.push(
            Rect::new(inner.x, inner.y + 1, deploy_width, 1),
            HitTarget::Key(key.code, key.modifiers),
        );
    }
    let ids = state.visible_packages();
    let h = usize::from(inner.height.saturating_sub(3));
    let start = state.package_selection.saturating_sub(h.saturating_sub(1));
    for (pos, id) in ids.iter().enumerate().skip(start).take(h) {
        let y = inner
            .y
            .saturating_add(3)
            .saturating_add((pos - start) as u16);
        let row = table_row(
            Rect::new(inner.x, y, inner.width, 1),
            pos == state.package_selection,
            state.pane == Pane::Packages,
            theme,
            buf,
        );
        if y < inner.bottom() {
            hits.push(
                Rect::new(inner.x, y, inner.width, 1),
                HitTarget::Row {
                    pane: 1,
                    index: pos,
                },
            );
            hits.push(
                Rect {
                    width: row.width.min(3),
                    ..row
                },
                HitTarget::ToggleRow {
                    pane: 1,
                    index: pos,
                },
            );
        }
        let info = state.metadata.get(id);
        let title = info.map(|i| i.coordinate.as_str()).unwrap_or(id);
        let version = info.map(|i| i.version.as_str()).unwrap_or("—");
        let target = state
            .store
            .package_publish_defaults
            .iter()
            .find(|d| d.package_id == *id)
            .map(|d| d.settings.target_alias.as_str())
            .filter(|s| !s.is_empty())
            .or_else(|| {
                state
                    .store
                    .area_publish_defaults
                    .iter()
                    .find(|d| d.area_id == area_id)
                    .map(|d| d.settings.target_alias.as_str())
            })
            .unwrap_or("—");
        let marker = info
            .and_then(|i| state.checkouts.marker(&i.path, theme))
            .map(|s| s.content.into_owned())
            .unwrap_or_default();
        let label = format!("{marker}{}", safe(title));
        paint_table_row(
            row,
            &geom,
            &cols,
            &[
                if state.store.is_staged_in(area_id, id) {
                    "[✓]"
                } else {
                    "[ ]"
                },
                &label,
                &safe(version),
                &safe(target),
                if info.is_some() {
                    lang.tr("Ready", "Готов")
                } else {
                    lang.tr("Missing / invalid", "Нет / неверный")
                },
            ],
            theme,
            buf,
        );
    }
    if ids.is_empty() {
        EmptyState::paint(
            Rect {
                y: inner.y.saturating_add(3),
                height: inner.height.saturating_sub(3),
                ..inner
            },
            lang.tr("No packages", "Нет пакетов"),
            Some(lang.tr("+: Add package", "+: Добавить пакет")),
            theme,
            buf,
        );
    }
    scrollbar(
        Rect::new(
            inner.x,
            inner.y.saturating_add(3),
            inner.width,
            inner.height.saturating_sub(3),
        ),
        ids.len(),
        start,
        buf,
        theme,
    );
    let status = if state.searching || !state.filter.is_empty() {
        format!(
            "{} {}{}  {}",
            state.shortcut("filter", "/"),
            safe(&state.filter),
            if state.searching { "|" } else { "" },
            safe(&state.status)
        )
    } else {
        safe(&state.status)
    };
    if !footer.is_empty() {
        buf.set_stringn(
            footer.x,
            footer.y,
            display(&status, theme.tier()),
            footer.width as usize,
            theme.context_muted(),
        );
    }
    super::mouse::footer_hits(state, footer, buf, theme, lang, hits);
    if let Some(modal) = &state.modal {
        hits.block(area);
        modals::draw_with_hits(modal, state, area, buf, theme, lang, hits);
    }
}
fn scrollbar(area: Rect, total: usize, start: usize, buf: &mut Buffer, theme: &Theme) {
    if area.width == 0 || area.height == 0 || total <= usize::from(area.height) {
        return;
    }
    let x = area.x + area.width - 1;
    let h = usize::from(area.height);
    let thumb = (h * h / total).max(1);
    let top = start.min(total - h) * (h - thumb) / (total - h);
    for y in 0..h {
        buf.set_stringn(
            x,
            area.y + y as u16,
            if (top..top + thumb).contains(&y) {
                if theme.tier().uses_ascii_frames() {
                    "#"
                } else {
                    "┃"
                }
            } else {
                if theme.tier().uses_ascii_frames() {
                    "|"
                } else {
                    "│"
                }
            },
            1,
            theme.dim(),
        );
    }
}
