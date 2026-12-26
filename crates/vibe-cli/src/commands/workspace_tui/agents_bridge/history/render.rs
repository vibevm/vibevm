#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::{theme::Role, ui::editor_chrome::*};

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
        (retention_label(v.retention_days, l), Role::Muted),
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

fn retention_label(days: Option<i64>, lang: UiLang) -> String {
    let Some(n) = days else {
        return lang
            .tr(
                "stored on host without expiry",
                "хранится на хосте бессрочно",
            )
            .into();
    };
    if lang == UiLang::Ru {
        let unit = match (n % 100, n % 10) {
            (11..=14, _) => "дней",
            (_, 1) => "день",
            (_, 2..=4) => "дня",
            _ => "дней",
        };
        format!("хранится на хосте {n} {unit}")
    } else {
        format!(
            "stored on host for {n} {}",
            if n == 1 { "day" } else { "days" }
        )
    }
}
#[test]
fn retention_copy_matches_window() {
    assert_eq!(
        retention_label(Some(7), UiLang::En),
        "stored on host for 7 days"
    );
    assert!(retention_label(Some(22), UiLang::Ru).ends_with("22 дня"));
    assert!(retention_label(None, UiLang::En).ends_with("without expiry"));
}

#[test]
fn saved_retention_in_history_footer() {
    use crate::commands::{
        tree::tui::theme::{PaletteName, Tier},
        workspace_tui::prefs_effects_tests::World,
    };
    World::run(|w| {
        let theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
        let mut view = ViewState::default();
        for days in [14, 90] {
            w.set("session_history.retention_days", days);
            view.refresh(&StatusSnapshot::default(), &w.0);
            for lang in [UiLang::En, UiLang::Ru] {
                let mut b = Buffer::empty(Rect::new(0, 0, 160, 36));
                draw(b.area, &mut b, &view, &theme, lang);
                let footer: String = (0..160).map(|x| b[(x, 34)].symbol()).collect();
                let expected = lang.tr("stored on host for", "хранится на хосте");
                let unit = lang.tr("days", "дней");
                assert!(
                    footer.contains(&format!("{expected} {days} {unit}")),
                    "{footer}"
                );
            }
        }
    });
}
