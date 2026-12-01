//! Pure rendering of transfer snapshots and the pinned copy review.
use super::{
    cherry_pick::{CherryPick, Diff, coordinate, diff},
    safe_text,
};
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        theme::Theme,
        ui::{
            Column, DataTable, Width, Window,
            hit_map::{HitMap, HitTarget},
        },
    },
};
use ratatui_core::{
    buffer::Buffer,
    layout::{Constraint, Layout, Rect},
    text::Line,
    widgets::Widget,
};
use ratatui_widgets::{block::Block, borders::BorderType, paragraph::Paragraph};

#[cfg(test)]
pub(super) fn draw(mode: &CherryPick, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
    draw_with_hits(mode, area, buf, theme, lang, &mut HitMap::default());
}

pub(super) fn draw_with_hits(
    mode: &CherryPick,
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
    hits: &mut HitMap,
) {
    hits.block(area);
    let [body, footer] = Layout::vertical([Constraint::Min(0), Constraint::Length(3)]).areas(area);
    let panes = if body.width >= 80 {
        Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)]).split(body)
    } else {
        Layout::vertical([Constraint::Percentage(50), Constraint::Percentage(50)]).split(body)
    };
    for (side, area) in panes.iter().enumerate() {
        let pane = &mode.panes[side];
        let Some(entry) = mode.entries.get(pane.repo) else {
            Paragraph::new(lang.tr("No repository snapshot", "Нет снимка репозитория"))
                .render(*area, buf);
            continue;
        };
        let title = format!(
            " ◀ {} ({}) [{}] ▶ ",
            safe_text(&entry.repo.name),
            entry.repo.kind.badge(),
            safe_text(&entry.repo.source_scope)
        );
        let block = Block::bordered()
            .border_type(BorderType::Rounded)
            .style(theme.panel())
            .title(title)
            .border_style(if side == mode.active {
                theme.accent()
            } else {
                theme.border()
            });
        let inner = block.inner(*area);
        block.render(*area, buf);
        let rows = mode.visible(side);
        let other = mode
            .entries
            .get(mode.panes[1 - side].repo)
            .map(|e| e.rows.as_slice())
            .unwrap_or_default();
        hits.push(*area, HitTarget::Pane(12 + side as u8));
        let [filter, table] =
            Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(inner);
        Paragraph::new(Line::styled(
            format!(
                "[n] {} /{}",
                if pane.missing {
                    lang.tr("missing/newer", "новые/новее")
                } else {
                    lang.tr("all", "все")
                },
                safe_text(&pane.filter)
            ),
            theme.dim(),
        ))
        .render(filter, buf);
        let cells = rows
            .iter()
            .map(|row| {
                let status = diff(row, other);
                let (badge, style) = match status {
                    Diff::New => (lang.tr("★ new", "★ новый"), theme.accent()),
                    Diff::Update => (lang.tr("↑ upd", "↑ новее"), theme.warning()),
                    Diff::Same => (lang.tr("✓ same", "✓ тот же"), theme.dim()),
                    Diff::Older => (lang.tr("↓ older", "↓ старее"), theme.dim()),
                };
                vec![
                    Line::styled(
                        if pane.marked.contains(&coordinate(row)) {
                            "[✓]"
                        } else {
                            "[ ]"
                        },
                        theme.accent(),
                    ),
                    Line::styled(
                        format!("{}/{}", safe_text(&row.group), safe_text(&row.name)),
                        theme.title(),
                    ),
                    Line::styled(safe_text(&row.version), theme.success()),
                    Line::styled(badge, style),
                ]
            })
            .collect();
        let columns = vec![
            Column::new("", Width::Fixed(3)),
            Column::new(lang.tr("Package", "Пакет"), Width::Fill(1)),
            Column::new(lang.tr("Version", "Версия"), Width::Fixed(10)).right(),
            Column::new(lang.tr("Diff", "Разница"), Width::Fixed(8)).visible_at(36),
        ];
        let geometry = DataTable::new(columns, cells)
            .selected(pane.cursor)
            .render(table, buf, theme);
        for (rect, index) in geometry.rows {
            hits.push(
                rect,
                HitTarget::Row {
                    pane: 12 + side as u8,
                    index,
                },
            );
        }
    }
    let direction = if mode.active == 0 { "→" } else { "←" };
    Paragraph::new(vec![
        Line::styled(format!("Tab panes · [/] / Ctrl+←/→ / s repo · Space mark · a all · u clear · n missing · / search · F5 Copy {direction}"), theme.dim()),
        Line::styled(lang.tr("Enter: review copy · Esc / Ctrl+W: close", "Enter: проверить копирование · Esc / Ctrl+W: закрыть"), theme.dim()),
        Line::styled(safe_text(&mode.notice), theme.warning()),
    ]).render(footer, buf);
    if let Some(review) = &mode.review {
        hits.block(area);
        let inner = Window::centered(
            area,
            buf,
            Line::styled(
                lang.tr(" Confirm Cherry-Pick Copy ", " Подтвердить копирование "),
                theme.title(),
            ),
            area.width.min(92),
            area.height.min(24),
            theme,
        );
        let plan = &review.plan;
        let mut lines = vec![
            Line::styled(
                format!(
                    "{} [{}] → {} [{}]",
                    safe_text(&plan.source.alias),
                    safe_text(&plan.source.scope),
                    safe_text(&plan.target.alias),
                    safe_text(&plan.target.scope)
                ),
                theme.title(),
            ),
            Line::styled(
                format!(
                    "{} {}",
                    plan.packages.len(),
                    lang.tr("exact packages", "точных пакетов")
                ),
                theme.text(),
            ),
        ];
        // Keep the entire selection inspectable using review paging, never truncate silently.
        let available = usize::from(inner.height.saturating_sub(7));
        for package in plan
            .packages
            .iter()
            .skip(usize::from(review.scroll))
            .take(available)
        {
            lines.push(Line::styled(
                format!(
                    "{}{}",
                    safe_text(&package.coordinate),
                    if package.target_exists {
                        " [conflict]"
                    } else {
                        ""
                    }
                ),
                theme.text(),
            ));
        }
        if plan.conflicts() {
            lines.push(Line::styled(
                format!(
                    "[r] replace: {}  [d] delete old: {}",
                    plan.replace, plan.delete_old
                ),
                theme.warning(),
            ));
        }
        lines.push(Line::styled(
            lang.tr(
                "Anti-spam: 1.5–3.5s · 1 consolidated META update",
                "Пауза: 1.5–3.5с · 1 общее обновление META",
            ),
            theme.dim(),
        ));
        let button_row = lines.len();
        let copy_label = if review.copy_focused {
            "[ Copy Now ]"
        } else {
            "Copy Now"
        };
        let cancel_label = if review.copy_focused {
            "Cancel"
        } else {
            "[ Cancel ]"
        };
        lines.push(Line::styled(
            if review.copy_focused {
                "[ Copy Now ]   Cancel"
            } else {
                "Copy Now   [ Cancel ]"
            },
            theme.accent(),
        ));
        lines.push(Line::styled(
            lang.tr(
                "Tab/←/→: select button · Enter: activate · Esc: cancel",
                "Tab/←/→: выбрать кнопку · Enter: нажать · Esc: отмена",
            ),
            theme.dim(),
        ));
        Paragraph::new(lines).render(inner, buf);
        hits.push(inner, HitTarget::Pane(15));
        if button_row < usize::from(inner.height) {
            let y = inner.y + button_row as u16;
            let copy_width = Line::raw(copy_label).width() as u16;
            let cancel_width = Line::raw(cancel_label).width() as u16;
            if copy_width <= inner.width {
                hits.push(
                    Rect::new(inner.x, y, copy_width, 1),
                    HitTarget::Row { pane: 15, index: 1 },
                );
            }
            let cancel_x = inner.x.saturating_add(copy_width).saturating_add(3);
            if cancel_x.saturating_add(cancel_width) <= inner.right() {
                hits.push(
                    Rect::new(cancel_x, y, cancel_width, 1),
                    HitTarget::Row { pane: 15, index: 0 },
                );
            }
        }
    }
}
