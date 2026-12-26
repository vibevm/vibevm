#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::{
    theme::{Role, Tier},
    ui::editor_chrome::*,
};

// The workspace owns the header. Patch only the active breadcrumb and tab inks.
fn activate(b: &mut Buffer, a: Rect, t: &Theme, l: UiLang) {
    if a.y < b.area.y + 3 {
        return;
    }
    let ascii = t.tier() == Tier::T0;
    let shift = if ascii { "Shift+" } else { "⇧" };
    let desk = l.tr("Desk", "Пульт");
    let history = l.tr("History", "История");
    for (y, text, active) in [
        (a.y - 1, format!("{shift}1 {desk}"), false),
        (a.y - 1, format!("{shift}5 {history}"), true),
        (a.y - 3, desk.into(), false),
    ] {
        let line = (a.x..a.right())
            .map(|x| b[(x, y)].symbol())
            .collect::<String>();
        if let Some(i) = line.find(&text) {
            let x = a.x + line[..i].chars().count() as u16;
            if y == a.y - 1 {
                b.set_style(
                    Rect::new(x, y, text.chars().count() as u16, 1),
                    t.base().patch(t.agents_tab(active)),
                );
            } else {
                b.set_stringn(x, y, history, (a.right() - x) as usize, t.key_desc());
            }
        }
    }
}
pub(in super::super) fn draw(a: Rect, b: &mut Buffer, v: &ViewState, t: &Theme, l: UiLang) {
    let a = a.intersection(b.area);
    if a.width < 24 || a.height < 12 {
        return;
    }
    activate(b, a, t, l);
    b.set_style(a, t.base());
    let rh = agents_ribbon_height(a.width, a.height, v.expanded);
    if rh > 0 {
        draw_agents_ribbon(
            Rect { height: rh, ..a },
            &AgentsRibbonSpec {
                tabs: vec![
                    AgentsRibbonTab {
                        key: if l == UiLang::Ru { 'И' } else { 'H' },
                        label: l.tr("History", "История").into(),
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
                        l.tr("Enter resume · / search", "Enter возобновить · / поиск")
                            .into(),
                    ],
                    row2: vec![l.tr("J journal", "Ж журнал").into()],
                    width: 50,
                }],
                all_commands_label: l.tr("All commands", "Все команды").into(),
            },
            t,
            b,
        );
    }
    let body = Rect::new(a.x, a.y + rh, a.width, a.height - rh - 3);

    use body::{Paint, money, row};
    let mut p = Paint { b, t, l };
    let hits = v.hits();
    let split = a.width >= 92;
    let w = if split { a.width * 63 / 120 } else { a.width };
    if v.journal.is_none() {
        p.list(Rect { width: w, ..body }, v, &hits)
    }
    if let Some(e) = hits.get(v.cursor)
        && (split || v.journal.is_some())
    {
        let detail = if v.journal.is_some() {
            body
        } else {
            Rect::new(body.x + w + 1, body.y, body.width - w - 1, body.height)
        };
        p.detail(detail, v, e)
    }
    let hint = if v.ask {
        l.tr("Search past session text? vibevm will build a local index (≈ 240 MB) · Enter Enable · Esc Not now","Искать по тексту прошлых сессий? vibevm построит локальный индекс (≈ 240 МБ) · Enter Включить · Esc Не сейчас")
    } else if !v.notice.is_empty() {
        &v.notice
    } else if v.journal.is_some() {
        l.tr(
            "Journal: ↑↓ scroll · Esc back",
            "Журнал: ↑↓ прокрутка · Esc назад",
        )
    } else {
        l.tr("History: ↑↓ session · Enter resume · R reply · P another agent · / search text","История: ↑↓ — сессия · Enter — возобновить · О — ответить · П — в другом агенте · / — искать по тексту")
    };
    p.put(a, 0, a.height - 3, hint, t.key_desc());
    let segments = [
        (
            format!(
                "{} {}",
                hits.len(),
                l.tr("sessions found", "сессий найдено")
            ),
            Role::Text,
        ),
        (
            format!("{} {}", l.tr("this week", "за неделю"), money(v.weekly)),
            Role::Text,
        ),
        (
            l.tr("stored on host for 30 days", "хранится на хосте 30 дней")
                .into(),
            Role::Muted,
        ),
    ]
    .map(|(text, role)| StatusSegmentStyled {
        text,
        role: Some(role),
        bold: false,
    });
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
