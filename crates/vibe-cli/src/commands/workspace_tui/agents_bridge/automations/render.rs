#![deny(unsafe_code)]
use super::*;
fn put(
    b: &mut Buffer,
    a: Rect,
    x: u16,
    y: u16,
    text: impl AsRef<str>,
    style: Style,
    t: &Theme,
    l: UiLang,
) {
    if x < a.width && y < a.height {
        b.set_stringn(
            a.x + x,
            a.y + y,
            display_text(text.as_ref(), t.tier() == Tier::T0, l),
            (a.width - x) as usize,
            style,
        );
    }
}
fn activate(b: &mut Buffer, a: Rect, t: &Theme, l: UiLang) {
    if a.y < b.area.y + 3 {
        return;
    }
    let shift = if t.tier() == Tier::T0 {
        "Shift+"
    } else {
        "⇧"
    };
    let name = l.tr("Automations", "Автоматизации");
    for (y, needle, replace, style) in [
        (
            a.y - 3,
            l.tr("Desk", "Пульт").to_owned(),
            name.to_owned(),
            t.key_desc(),
        ),
        (
            a.y - 1,
            format!("{shift}1"),
            format!("{shift}1 {}", l.tr("Desk", "Пульт")),
            t.base().patch(t.agents_tab(false)),
        ),
        (
            a.y - 1,
            format!("{shift}6"),
            format!("{shift}6 {name}"),
            t.base().patch(t.agents_tab(true)),
        ),
    ] {
        let line = (a.x..a.right())
            .map(|x| b[(x, y)].symbol())
            .collect::<String>();
        if let Some(i) = line.find(&needle) {
            let x = a.x + line[..i].chars().count() as u16;
            b.set_stringn(x, y, replace, a.right().saturating_sub(x) as usize, style);
        }
    }
}
pub(in super::super) fn draw(
    a: Rect,
    b: &mut Buffer,
    v: &StateView,
    t: &Theme,
    l: UiLang,
    paused: Option<(&str, Option<&str>, usize)>,
) {
    let mut a = a.intersection(b.area);
    activate(b, a, t, l);
    if let Some((reason, since, skipped)) = paused
        && !a.is_empty()
    {
        let details = format!(
            "{} · {reason} · {}: {skipped}",
            since.unwrap_or("—"),
            l.tr("skipped", "пропущено")
        );
        draw_pause_banner(a, &details, l.tr("R", "К"), l, t, b);
        a.y += 1;
        a.height -= 1;
    }
    if a.width < 24 || a.height < 12 {
        return;
    }
    b.set_style(a, t.base());
    let rh = agents_ribbon_height(a.width, a.height, v.expanded);
    let title = l.tr("Automations", "Автоматизации");
    draw_agents_ribbon(
        Rect { height: rh, ..a },
        &AgentsRibbonSpec {
            tabs: vec![
                AgentsRibbonTab {
                    key: if l == UiLang::Ru { 'А' } else { 'A' },
                    label: title.into(),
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
                label: title.into(),
                row1: vec![l.tr("Enter Run", "Enter Запустить").into()],
                row2: vec![l.tr("Space Toggle", "Пробел Вкл/выкл").into()],
                width: 40,
            }],
            all_commands_label: l.tr("All commands", "Все команды").into(),
        },
        t,
        b,
    );
    let w = if a.width >= 98 {
        a.width * 65 / 120
    } else {
        a.width
    };
    let left = Rect::new(a.x, a.y + rh, w, a.height - rh - 3);
    let band = |y| Rect::new(left.x, left.y + y, w, 1).intersection(left);
    let n = v.rows.len();
    let status = l.tr("Automations", "Автоматизации");
    let counts = if l == UiLang::Ru {
        format!(
            "{n} правил · сегодня {} запусков, {} сбой",
            v.total, v.failures
        )
    } else {
        format!("{n} rules · {} runs today, {} failed", v.total, v.failures)
    };
    macro_rules! line {
        ($x:expr,$y:expr,$s:expr,$style:expr) => {
            put(b, left, $x, $y, $s, $style, t, l)
        };
    }
    b.set_style(band(1), t.surface_band());
    line!(0, 1, status, t.role_fg_bold(Role::Foam));
    line!(
        status.chars().count() as u16,
        1,
        format!(" · {counts}"),
        t.key_desc()
    );
    b.set_style(band(3), t.surface_band());
    for (x, label) in [
        (2, l.tr("Rule", "Правило")),
        (22, l.tr("When", "Когда")),
        (42, l.tr("Next", "Следующий")),
        (56, l.tr("Last", "Последний")),
    ] {
        line!(x, 3, label, t.dim());
    }
    let start = v.cursor.saturating_sub(4);
    for (i, row) in v.rows.iter().enumerate().skip(start).take(5) {
        let y = 4 + (i - start) as u16 * 2;
        for j in y..=y + 1 {
            b.set_style(
                band(j),
                if i == v.cursor {
                    t.surface_raised()
                } else {
                    t.surface_band()
                },
            );
            if i == v.cursor {
                line!(0, j, "▌", t.role_fg(Role::Iris));
            }
        }
        line!(
            2,
            y,
            if row.disabled { "Ⅱ" } else { &row.mark },
            t.role_fg(if row.last.starts_with('×') {
                Role::Love
            } else {
                Role::Gold
            })
        );
        line!(4, y, &row.name, t.role_fg_bold(Role::Text));
        line!(22, y, &row.when, t.key_desc());
        line!(42, y, &row.next, t.key_desc());
        line!(
            56,
            y,
            &row.last,
            t.role_fg(if row.last.starts_with('×') {
                Role::Love
            } else {
                Role::Success
            })
        );
        line!(4, y + 1, format!("{} · {}", row.agent, row.prompt), t.dim());
    }
    line!(
        1,
        15,
        l.tr("WAITS", "РАЗОВЫЕ ОЖИДАНИЯ"),
        t.role_fg_bold(Role::Muted)
    );
    if let Some((event, age, route)) = v.waits.first() {
        for i in [16, 17] {
            b.set_style(band(i), t.surface_band())
        }
        line!(2, 16, "⧗", t.role_fg(Role::Gold));
        line!(4, 16, event, t.role_fg_bold(Role::Text));
        line!(54, 16, age, t.key_desc());
        line!(4, 17, route, t.dim());
    }
    line!(
        1,
        19,
        l.tr("TRIGGER LOG", "ЖУРНАЛ СРАБАТЫВАНИЙ"),
        t.role_fg_bold(Role::Muted)
    );
    for (i, (time, name, msg)) in v.log.iter().take(6).enumerate() {
        let y = 20 + i as u16;
        line!(1, y, time, t.dim());
        line!(
            8,
            y,
            name,
            t.role_fg(if name.starts_with('×') {
                Role::Love
            } else {
                Role::Success
            })
        );
        line!(26, y, msg, t.key_desc());
    }
    if w < a.width
        && let Some(r) = v.rows.get(v.cursor)
    {
        detail(
            Rect::new(a.x + w + 1, left.y, a.width - w - 1, left.height),
            b,
            r,
            t,
            l,
        )
    }
    if v.review
        && let Some(row) = v.rows.get(v.cursor)
    {
        let review = Rect::new(a.x, left.y, a.width, left.height);
        use unicode_width::UnicodeWidthStr;
        v.reviewed.set(
            row.source.lines().count() <= review.height as usize
                && row.source.lines().all(|line| {
                    line.width() <= review.width as usize
                        && display_text(line, t.tier() == Tier::T0, l) == line
                }),
        );
        for y in 0..review.height {
            put(
                b,
                review,
                0,
                y,
                " ".repeat(review.width.into()),
                t.base(),
                t,
                l,
            );
            if let Some(line) = row.source.lines().nth(y as usize) {
                put(b, review, 0, y, line, t.text(), t, l);
            }
        }
    }
    let prompt;
    let hint = if let Some(name) = &v.creating {
        prompt = format!(
            "{}: {name}_ · Enter · Esc  {}",
            l.tr("New rule", "Новое правило"),
            v.notice
        );
        &prompt
    } else if v.review && !v.reviewed.get() {
        l.tr(
            "Cannot display exact text · Run blocked · Esc",
            "Текст не виден целиком · Запуск запрещён · Esc",
        )
    } else if !v.notice.is_empty() {
        &v.notice
    } else {
        l.tr("Automations: ↑↓ rule · Enter run now · N new · Space toggle · K pause · R resume","Автоматизации: ↑↓ — правило · Enter — запустить сейчас · Т — новое · Пробел — вкл/выкл · Л — пауза · К — возобновить")
    };
    footer(
        a,
        b,
        t,
        l,
        false,
        hint,
        vec![
            (format!("{n} {}", l.tr("rules", "правил")), Role::Text),
            (
                format!("{} {}", v.failures, l.tr("failed today", "сбой сегодня")),
                Role::Love,
            ),
            (
                l.tr("concurrency limit 2", "предел одновременных запусков 2")
                    .into(),
                Role::Subtext,
            ),
            (v.upcoming.clone(), Role::Muted),
        ],
    );
}
fn detail(a: Rect, b: &mut Buffer, r: &Row, t: &Theme, l: UiLang) {
    let a = Panel::paint_chrome(
        a,
        ChromePanelSpec {
            left_title: Line::styled(r.name.clone(), t.role_fg_bold(Role::Text)),
            right_title: None,
            bottom_right: None,
            border_style: t.role_fg(Role::Iris),
            bg: t.base(),
            rounded: true,
            focused: true,
            inset_x: 1,
        },
        t,
        b,
    )
    .inner;
    macro_rules! line {
        ($x:expr,$y:expr,$s:expr,$style:expr) => {
            put(b, a, $x, $y, $s, $style, t, l)
        };
    }
    for (i, (label, value)) in [
        l.tr("When", "Когда"),
        l.tr("What", "Что"),
        l.tr("Where", "Где"),
        l.tr("Result", "Итог"),
        l.tr("Limits", "Пределы"),
    ]
    .iter()
    .zip(&r.details)
    .enumerate()
    {
        line!(0, i as u16 + 1, label, t.dim());
        line!(9, i as u16 + 1, value, t.key_desc());
    }
    for (y, title) in [
        (7, l.tr("RUNS", "ЗАПУСКИ")),
        (15, l.tr("ACTIONS", "ДЕЙСТВИЯ")),
    ] {
        line!(0, y, title, t.role_fg_bold(Role::Iris));
        line!(
            title.chars().count() as u16 + 1,
            y,
            "─".repeat(a.width.saturating_sub(11) as usize),
            t.dim()
        );
    }
    for (i, (date, stats)) in r.runs.iter().take(4).enumerate() {
        line!(0, 8 + i as u16, date, t.key_desc());
        line!(18, 8 + i as u16, stats, t.dim());
    }
    if !r.minutes.is_empty() {
        line!(
            0,
            13,
            l.tr("duration over 14 days", "длительность за 14 дней"),
            t.dim()
        );
        let max = r.minutes.iter().max().copied().unwrap_or(1).max(1);
        let spark: String = r
            .minutes
            .iter()
            .take(14)
            .map(|v| {
                ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'][usize::from(*v) * 7 / usize::from(max)]
            })
            .collect();
        line!(24, 13, spark, t.role_fg(Role::Foam));
    }
    for (i, (key, label)) in [
        ("Enter", l.tr("Run now", "Запустить сейчас")),
        ("F4", l.tr("Edit rule", "Изменить правило")),
        (
            l.tr("Space", "Пробел"),
            if r.disabled {
                l.tr("Enable rule", "Включить правило")
            } else {
                l.tr("Disable rule", "Выключить правило")
            },
        ),
        ("Del", l.tr("Delete rule…", "Удалить правило…")),
    ]
    .into_iter()
    .enumerate()
    {
        let y = 16 + i as u16;
        if i == 0 && a.height > y {
            b.set_style(Rect::new(a.x, a.y + y, a.width, 1), t.surface_raised());
            line!(0, y, "▌", t.role_fg(Role::Iris));
        }
        line!(
            2,
            y,
            key,
            t.role_fg_bold(if i == 3 { Role::Love } else { Role::Iris })
        );
        line!(
            10,
            y,
            label,
            if i == 0 {
                t.role_fg_bold(Role::Text)
            } else {
                t.key_desc()
            }
        );
    }
}
