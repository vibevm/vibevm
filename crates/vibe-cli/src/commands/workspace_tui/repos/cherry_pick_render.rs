//! Pure rendering of transfer snapshots and the pinned copy review.
use super::{
    cherry_pick::{CherryPick, Diff, coordinate, diff},
    safe_text,
};
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{theme::Theme, ui::Window},
};
use ratatui_core::{
    buffer::Buffer,
    layout::{Constraint, Layout, Rect},
    text::Line,
    widgets::Widget,
};
use ratatui_widgets::{block::Block, paragraph::Paragraph};

pub(super) fn draw(mode: &CherryPick, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
    let [body, footer] = Layout::vertical([Constraint::Min(0), Constraint::Length(3)]).areas(area);
    let panes =
        Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)]).split(body);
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
        let mut lines = vec![Line::styled(
            format!(
                "{} {} /{}",
                if pane.missing {
                    "[n] missing/newer"
                } else {
                    "[n] all"
                },
                if side == mode.active { "●" } else { " " },
                safe_text(&pane.filter)
            ),
            theme.dim(),
        )];
        let height = usize::from(inner.height.saturating_sub(1));
        let start = pane.cursor.saturating_sub(height.saturating_sub(1));
        for (i, row) in rows.iter().enumerate().skip(start).take(height) {
            let status = diff(row, other);
            let badge = match status {
                Diff::New => "★ new",
                Diff::Update => "↑ upd",
                Diff::Same => "✓ same",
                Diff::Older => "↓ older",
            };
            let style = if side == mode.active && i == pane.cursor {
                theme.row_selection()
            } else {
                match status {
                    Diff::New => theme.accent(),
                    Diff::Update => theme.warning(),
                    _ => theme.dim(),
                }
            };
            let mark = if pane.marked.contains(&coordinate(row)) {
                "✓"
            } else {
                " "
            };
            lines.push(Line::styled(
                format!("[{mark}] {badge} {}", safe_text(&coordinate(row))),
                style,
            ));
        }
        if rows.is_empty() {
            lines.push(Line::styled(
                lang.tr("No matching packages", "Нет подходящих пакетов"),
                theme.dim(),
            ));
        }
        Paragraph::new(lines).render(inner, buf);
    }
    let direction = if mode.active == 0 { "→" } else { "←" };
    Paragraph::new(vec![
        Line::styled(format!("Tab panes · [/] / Ctrl+←/→ / s repo · Space mark · a all · u clear · n missing · / search · F5 Copy {direction}"), theme.dim()),
        Line::styled(lang.tr("Enter: review copy · Esc / Ctrl+W: close", "Enter: проверить копирование · Esc / Ctrl+W: закрыть"), theme.dim()),
        Line::styled(safe_text(&mode.notice), theme.warning()),
    ]).render(footer, buf);
    if let Some(review) = &mode.review {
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
    }
}
