#![deny(unsafe_code)]
//! Pure rendering of transfer snapshots and the pinned copy review.
use super::surface::*;
use super::{
    cherry_pick::{CherryPick, Diff, coordinate, diff},
    safe_text,
};
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        theme::Theme,
        ui::{
            hit_map::{HitMap, HitTarget},
            system::wrap,
        },
    },
};
use ratatui_core::{
    buffer::Buffer,
    layout::{Constraint, Layout, Rect},
    text::Line,
    widgets::Widget,
};
use ratatui_widgets::paragraph::Paragraph;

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
            scope(entry.repo.kind.badge(), lang),
            scope(&entry.repo.source_scope, lang)
        );
        let inner = Panel::paint(*area, &title, side == mode.active, theme, buf);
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
        let cells = rows.iter().map(|row| {
            let status = diff(row, other);
            let (badge, style) = match status {
                Diff::New => (lang.tr("★ new", "★ новый"), theme.status_ok()),
                Diff::Update => (lang.tr("↑ upd", "↑ новее"), theme.warning()),
                Diff::Same => (lang.tr("✓ same", "✓ тот же"), theme.dim()),
                Diff::Older => (lang.tr("↓ older", "↓ старее"), theme.dim()),
            };
            vec![
                (
                    if pane.marked.contains(&coordinate(row)) {
                        "[✓]"
                    } else {
                        "[ ]"
                    }
                    .into(),
                    theme.ref_badge(),
                ),
                (
                    format!("{}/{}", safe_text(&row.group), safe_text(&row.name)),
                    theme.text(),
                ),
                (safe_text(&row.version), theme.ref_badge()),
                (badge.into(), style),
            ]
        });
        let columns = [
            col("mark", "", 3, 0, Some(2)),
            col("name", lang.tr("Package", "Пакет"), 9, 1, None),
            col("version", lang.tr("Version", "Версия"), 10, 0, Some(1)),
            col("diff", lang.tr("Diff", "Разница"), 8, 0, Some(0)),
        ];
        let list = Grid {
            pane: 12 + side as u8,
            focused: side == mode.active,
            selected: pane.cursor,
            columns: &columns,
        }
        .paint(table, cells, theme, buf, hits);
        if rows.is_empty() {
            EmptyState::paint(
                list,
                lang.tr("No packages", "Нет пакетов"),
                None,
                theme,
                buf,
            );
        }
    }
    clear(footer, buf, theme.panel());
    let direction = if mode.active == 0 { "→" } else { "←" };
    let copy = format!("{} {direction}", lang.tr("Copy", "Копировать"));
    let lines = [
        vec![
            hint("Tab", lang.tr("Panes", "Панели")),
            hint("s", lang.tr("Repository", "Репозиторий")),
            hint("Space", lang.tr("Mark", "Отметить")),
            hint("a", lang.tr("All", "Все")),
            hint("u", lang.tr("Clear", "Снять")),
            hint("n", lang.tr("Missing", "Новые")),
            hint("/", lang.tr("Search", "Поиск")),
        ],
        vec![
            hint("Enter", lang.tr("Review", "Проверить")),
            hint("Esc", lang.tr("Close", "Закрыть")),
            hint("F5", &copy),
        ],
    ];
    for (y, hints) in (footer.y..footer.bottom()).zip(lines) {
        HintBar::paint(
            Rect {
                y,
                height: 1,
                ..footer
            },
            &hints,
            false,
            theme,
            buf,
        );
    }
    if footer.height == 3 {
        buf.set_string(
            footer.x,
            footer.y + 2,
            wrap::truncate_tail(&safe_text(&mode.notice), footer.width.into(), theme.tier()),
            theme.status_warn(),
        );
    }
    if let Some(review) = &mode.review {
        hits.block(area);
        let plan = &review.plan;
        let enabled = !plan.conflicts() || plan.replace;
        let mut modal = spec(
            if plan.replace {
                ModalKind::Danger
            } else {
                ModalKind::Confirm
            },
            lang.tr("Confirm Cherry-Pick Copy", "Подтвердить копирование"),
            92,
        );
        let target = format!(
            "{} [{}] → {} [{}] · {}",
            safe_text(&plan.source.alias),
            scope(&plan.source.scope, lang),
            safe_text(&plan.target.alias),
            scope(&plan.target.scope, lang),
            packages(plan.packages.len(), lang)
        );
        modal.blocks.push(ModalBlock::Heading(&target));
        let conflict = format!(
            "[r] {}: {}  [d] {}: {}",
            lang.tr("Replace", "Заменить"),
            plan.replace,
            lang.tr("Delete old", "Удалить старые"),
            plan.delete_old
        );
        if plan.conflicts() {
            modal.blocks.push(ModalBlock::Warning(&conflict));
            if !enabled {
                modal.blocks.push(ModalBlock::Note(lang.tr(
                    "Enable Replace to resolve conflicts",
                    "Включите замену для разрешения конфликтов",
                )));
            }
        }
        modal.blocks.push(ModalBlock::Note(lang.tr(
            "Anti-spam: 1.5–3.5s · 1 consolidated META update",
            "Пауза: 1.5–3.5с · 1 общее обновление META",
        )));
        let labels: Vec<_> = plan
            .packages
            .iter()
            .map(|p| {
                format!(
                    "{}{}",
                    safe_text(&p.coordinate),
                    if p.target_exists {
                        lang.tr(" [conflict]", " [конфликт]")
                    } else {
                        ""
                    }
                )
            })
            .collect();
        modal.blocks.push(ModalBlock::ListRows(
            labels
                .iter()
                .map(|label| ListRow {
                    label,
                    active: false,
                })
                .collect(),
        ));
        modal.buttons = vec![
            button(lang.tr("Cancel", "Отмена")),
            ModalButton {
                label: if plan.replace {
                    lang.tr("Replace packages", "Заменить пакеты")
                } else {
                    lang.tr("Copy Now", "Копировать пакеты")
                },
                enabled,
                destructive: plan.replace,
            },
        ];
        modal.focused_button = usize::from(review.copy_focused && enabled);
        modal.hint_entries = vec![
            hint("Tab", lang.tr("Select", "Выбрать")),
            hint("Enter", lang.tr("Activate", "Нажать")),
            hint("Esc", lang.tr("Cancel", "Отмена")),
            hint("PgUp/PgDn", lang.tr("Scroll", "Прокрутка")),
        ];
        HintBar::gate_submit(&mut modal.hint_entries, "Enter", enabled);
        let layout = Modal::paint_scrolled(area, &modal, review.scroll.into(), theme, buf);
        hits.push(layout.outer, HitTarget::Pane(15));
        for (index, rect) in layout.buttons.into_iter().enumerate() {
            if usize::from(rect.width) >= Line::raw(modal.buttons[index].label).width() + 4 {
                hits.push(rect, HitTarget::Row { pane: 15, index });
            }
        }
    }
    plain(area, buf, theme);
}
