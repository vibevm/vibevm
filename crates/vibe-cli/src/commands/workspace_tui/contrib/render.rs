use super::{ContribState, Pane, helpers::safe, modals};
use crate::commands::tree::tui::ui::hit_map::{HitMap, HitTarget};
use crate::commands::workspace_tui::tui_store::contrib::EVERYTHING_AREA_ID;
use crate::commands::{tg_i18n::UiLang, tree::tui::theme::Theme};
use ratatui_core::{
    buffer::Buffer,
    layout::{Constraint, Layout, Rect},
    text::{Line, Span},
    widgets::Widget,
};
use ratatui_widgets::{block::Block, paragraph::Paragraph};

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
    let left_block = Block::bordered()
        .style(theme.panel())
        .title(lang.tr(" Areas ", " Области "))
        .border_style(if state.pane == Pane::Areas {
            theme.accent()
        } else {
            theme.border()
        });
    let inner = left_block.inner(left);
    left_block.render(left, buf);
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
                    "★"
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
                theme.title()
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
        hits.push(
            Rect::new(inner.x, inner.y + offset as u16, inner.width, 1),
            target,
        );
        if let Some(checkbox) = checkbox {
            hits.push(
                Rect::new(
                    inner.x.saturating_add(3),
                    inner.y + offset as u16,
                    inner.width.saturating_sub(3).min(3),
                    1,
                ),
                checkbox,
            );
        }
        if let HitTarget::Row { pane, index } = target {
            hits.push(
                Rect::new(inner.x, inner.y + offset as u16, inner.width.min(1), 1),
                HitTarget::ToggleRow { pane, index },
            );
        }
    }
    let total = rows.len();
    Paragraph::new(rows.into_iter().skip(start).take(h).collect::<Vec<_>>()).render(inner, buf);
    scrollbar(inner, total, start, buf, theme);

    let block = Block::bordered()
        .style(theme.panel())
        .title(lang.tr(" Deploy Workbench ", " Публикация "))
        .border_style(if state.pane == Pane::Packages {
            theme.accent()
        } else {
            theme.border()
        });
    let inner = block.inner(right);
    block.render(right, buf);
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
                "★"
            } else {
                ""
            },
            lang.tr("Staged:", "Выбрано:"),
            staged,
            all
        ),
        theme.title(),
    ));
    lines.push(Line::styled(
        format!(
            "[P] {} ({staged})",
            lang.tr("Deploy Staged", "Опубликовать выбранные")
        ),
        theme.accent(),
    ));
    lines.push(Line::styled(
        lang.tr(
            "     Package                  Version    Target    Status",
            "     Пакет                    Версия     Цель      Статус",
        ),
        theme.header(),
    ));
    if inner.height > 1 {
        hits.push(
            Rect::new(inner.x, inner.y + 1, inner.width, 1),
            HitTarget::Key(
                ratatui_crossterm::crossterm::event::KeyCode::Char('P'),
                ratatui_crossterm::crossterm::event::KeyModifiers::NONE,
            ),
        );
    }
    let ids = state.visible_packages();
    let h = usize::from(inner.height.saturating_sub(4));
    let start = state.package_selection.saturating_sub(h.saturating_sub(1));
    for (pos, id) in ids.iter().enumerate().skip(start).take(h) {
        let y = inner
            .y
            .saturating_add(3)
            .saturating_add((pos - start) as u16);
        if y < inner.bottom() {
            hits.push(
                Rect::new(inner.x, y, inner.width, 1),
                HitTarget::Row {
                    pane: 1,
                    index: pos,
                },
            );
            hits.push(
                Rect::new(inner.x, y, inner.width.min(3), 1),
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
        let mut line = Line::styled(
            format!(
                "[{}] {:26} {:10} {:10} {}",
                if state.store.is_staged_in(area_id, id) {
                    "✓"
                } else {
                    " "
                },
                safe(title),
                safe(version),
                safe(target),
                if info.is_some() {
                    lang.tr("Ready", "Готов")
                } else {
                    lang.tr("Missing / invalid", "Нет / неверный")
                }
            ),
            if pos == state.package_selection && state.pane == Pane::Packages {
                theme.row_selection()
            } else {
                theme.text()
            },
        );
        if let Some(span) = info.and_then(|i| state.checkouts.marker(&i.path, theme)) {
            // Preserve the first three cells: the mouse toggle hit is pinned to [x].
            let body = line.spans[0].content.to_string();
            if let Some((check, rest)) = body.split_once("] ") {
                line.spans = vec![
                    Span::raw(format!("{check}] ")),
                    span,
                    Span::raw(rest.to_owned()),
                ];
            }
        }
        lines.push(line);
    }
    if ids.is_empty() {
        lines.push(Line::styled(
            lang.tr(
                "No packages. Press + to add a local package.",
                "Нет пакетов. Нажмите + для добавления.",
            ),
            theme.dim(),
        ));
    }
    Paragraph::new(lines).render(inner, buf);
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
    Paragraph::new(vec![Line::styled(format!("{} {}{}  {}", state.shortcut("filter","/"),safe(&state.filter), if state.searching { "▏" } else { "" }, safe(&state.status)), theme.dim()), Line::styled(state.legend(lang.tr("Tab panes · Space stage/fold · a/u all · P deploy · e settings · t tree · f files · w worktree", "Tab панели · Space выбор/свернуть · a/u все · P публикация · e настройки · t дерево · f файлы · w рабочее дерево")), theme.dim()), Line::styled(state.legend(lang.tr("+ add · n area · r rename · x area delete · X remove package · m members · d default · z accordion", "+ добавить · n область · r имя · x удалить область · X убрать пакет · m состав · d по умолчанию · z аккордеон")), theme.dim())]).render(footer, buf);
    super::mouse::footer_hits(state, footer, buf, lang, hits);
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
                "┃"
            } else {
                "│"
            },
            1,
            theme.dim(),
        );
    }
}
