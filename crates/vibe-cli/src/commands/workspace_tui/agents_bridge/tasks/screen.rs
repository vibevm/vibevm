#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::{theme::Role, ui::editor_chrome::*};
use render::{Paint, row};
pub(in super::super) fn draw(a: Rect, b: &mut Buffer, v: &ViewState, t: &Theme, l: UiLang) {
    let a = a.intersection(b.area);
    if a.width < 24 || a.height < 12 {
        return;
    }
    b.set_style(a, t.base());
    let rh = agents_ribbon_height(a.width, a.height, v.expanded);
    if rh > 0 {
        draw_agents_ribbon(
            Rect { height: rh, ..a },
            &AgentsRibbonSpec {
                tabs: vec![
                    AgentsRibbonTab {
                        key: '3',
                        label: l.tr("Tasks", "Задачи").into(),
                    },
                    AgentsRibbonTab {
                        key: if l == UiLang::Ru { 'В' } else { 'V' },
                        label: l.tr("View", "Вид").into(),
                    },
                ],
                active_tab: 0,
                expanded: v.expanded,
                right_context: l.tr("F9 — expand ribbon", "F9 — развернуть ленту").into(),
                groups: vec![AgentsRibbonGroup {
                    label: l.tr("View", "Вид").into(),
                    row1: vec![
                        l.tr(
                            "m view · Tab graph · Left/Right filter",
                            "ь вид · Tab граф · ←→ фильтр",
                        )
                        .into(),
                    ],
                    row2: vec![
                        l.tr(
                            "1 List · 2 Projects · 3 Runs · 4 Graph",
                            "1 Список · 2 Проекты · 3 Прогоны · 4 Граф",
                        )
                        .into(),
                    ],
                    width: 50,
                }],
                all_commands_label: l.tr("All commands", "Все команды").into(),
            },
            t,
            b,
        );
    }
    let body = Rect::new(a.x, a.y + rh, a.width, a.height - rh - 3);
    let rows = v.visible();
    let mut p = Paint { b, t, l };
    let wide = a.width >= 100;
    let mut center = body;
    if wide {
        p.rail(Rect { width: 22, ..body }, v);
        center.x += 23;
        center.width -= 23;
    }
    if v.detail
        && let Some(r) = rows.get(v.cursor)
    {
        p.detail(center, r, v.program)
    } else if v.mode == 3 {
        p.graph(center, v, &rows)
    } else if matches!(v.mode, 1 | 2) {
        p.grouped(center, v, &rows)
    } else {
        if wide && let Some(r) = rows.get(v.cursor) {
            let w = a.width * 50 / 120;
            p.detail(
                Rect::new(a.right() - w, body.y, w, body.height),
                r,
                v.program,
            );
            center.width -= w + 1;
        }
        p.list(center, v, &rows)
    }
    if rows.is_empty() {
        p.put(center, 1, 4, l.tr("No tasks", "Нет задач"), t.dim())
    }
    let controls = l.tr("Tasks: ↑↓ — task · Enter — launch agent · / — filter · Tab — graph · O — open · Q — quote", "Задачи: ↑↓ — задача · Enter — запустить агента · / — фильтр · Tab — граф · O — открыть · Ц — цитировать");
    let hint = if v.notice.is_empty() {
        controls
    } else {
        &v.notice
    };
    p.put(a, 0, a.height - 3, hint, t.key_desc());
    let mut segments = [
        (l.tr("open", "открытых"), Role::Text),
        (l.tr("unassigned", "без исполнителя"), Role::Gold),
        (l.tr("with agents", "у агентов"), Role::Foam),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (label, role))| StatusSegmentStyled {
        text: format!(
            "{} {label}",
            rows.iter()
                .filter(|r| r.group() != 3 && (i == 0 || r.group() + 1 == i))
                .count()
        ),
        role: Some(role),
        bold: false,
    })
    .collect::<Vec<_>>();
    if !v.active_source().is_empty() || !matches!(v.preset.as_str(), "" | "all") {
        segments.push(StatusSegmentStyled {
            text: format!(
                "{}: {} · {}",
                l.tr("Source", "Источник"),
                if v.active_source().is_empty() {
                    l.tr("All", "Все")
                } else {
                    v.active_source()
                },
                v.preset_label(l)
            ),
            role: Some(Role::Iris),
            bold: false,
        });
    }
    draw_agents_status(
        row(a, a.height - 2),
        &segments,
        Some(&ModeToggle {
            left: l.tr("Desk", "Пульт").into(),
            right: l.tr("Agent", "Агент").into(),
            right_active: false,
        }),
        t,
        p.b,
    );
    draw_agents_fkeys(
        row(a, a.height - 1),
        &[
            ("F1", l.tr("Search", "Поиск")),
            ("F2", l.tr("New", "Новый")),
            ("F3", l.tr("Changes", "Изменения")),
            ("F4", l.tr("Edit", "Изменить")),
            ("F5", l.tr("Send", "Отправить")),
            ("F6", l.tr("Pocket", "Карман")),
            ("F7", l.tr("Find", "Найти")),
            ("F8", l.tr("Interrupt", "Прервать")),
            ("F9", l.tr("Ribbon", "Лента")),
            ("F10", l.tr("Exit", "Выход")),
        ],
        t,
        p.b,
    );
}
