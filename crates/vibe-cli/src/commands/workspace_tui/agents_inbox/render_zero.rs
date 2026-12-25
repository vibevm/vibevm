#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A09-inbox-and-search#inbox"
);
use super::{
    render::{View, line},
    *,
};

use crate::commands::tree::tui::ui::editor_chrome::{draw_card_frame, draw_section_header};
use ratatui_core::text::Line;
use unicode_width::UnicodeWidthStr;

#[derive(Default)]
pub(super) struct Day {
    pub recent: Vec<ActivityItem>,
    pub runners: Vec<AgentStatusRecord>,
    pub bars: [usize; 14],
    pub wait: u64,
    pub prs: usize,
    pub fixed: usize,
    pub tasks: Option<usize>,
}
impl Day {
    pub fn collect(
        snapshot: &StatusSnapshot,
        items: &[&ActivityItem],
        scope: Option<&SetScope>,
        now: u64,
    ) -> Self {
        let mut day = Self::default();
        day.runners = snapshot
            .rows
            .iter()
            .filter(|r| {
                !r.ended
                    && r.attention_state == State::Working
                    && scope.is_none_or(|s| s.contains(&r.owner.id))
            })
            .cloned()
            .collect();
        let mut count = 0;
        for &item in items {
            let at = item.read_at_ms.unwrap_or(item.created_ms);
            if at / 86400000 != now / 86400000 {
                continue;
            }
            if let Some(b) = day
                .bars
                .get_mut((((item.created_ms / 3600000) % 24) as usize).wrapping_sub(9))
            {
                *b += 1;
            }
            if !item.read {
                continue;
            }
            day.recent.push(item.clone());
            let text = item.summary.as_deref().unwrap_or("");
            day.prs += usize::from(text.contains("PR #"));
            day.fixed += usize::from(
                item.attention_state == State::Failed
                    && (text.contains("fixed") || text.contains("починен")),
            );
            if item.read_at_ms.is_some() {
                count += 1;
                day.wait += at.saturating_sub(item.created_ms) / 1000;
            }
        }
        day.wait /= count.max(1);
        day.recent
            .sort_by_key(|r| Reverse(r.read_at_ms.unwrap_or(r.created_ms)));
        day
    }
}
impl View<'_> {
    pub fn zero(&mut self, a: Rect, right: Rect) {
        let l = self.l;
        let t = self.t;
        let tall = a.height >= 22 && a.width >= 36;
        if tall {
            let x = (a.width - 36) / 2;
            let art = if self.ascii {
                [
                    "            *          .",
                    "      .        +-------+       *",
                    "               |   v   |",
                    "               +---+---+",
                    "       +-----------+-----------+",
                    "       |\\                     /|",
                    "       | \\___________________/ |",
                    "       |                       |",
                    "       +-----------------------+",
                ]
            } else {
                [
                    "            ✦          ·",
                    "      ·        ╭───────╮       ✦",
                    "               │   ✓   │",
                    "               ╰───┬───╯",
                    "       ╭───────────┴───────────╮",
                    "       │╲                     ╱│",
                    "       │ ╲___________________╱ │",
                    "       │                       │",
                    "       ╰───────────────────────╯",
                ]
            };
            for (j, s) in art.iter().enumerate() {
                self.put(
                    a,
                    x,
                    j as u16 + 1,
                    s,
                    t.role_fg(match j {
                        0 => Role::Muted,
                        1..=3 => Role::Success,
                        _ => Role::Iris,
                    }),
                );
            }
            for (dx, y) in [(12, 1), (31, 2), (6, 2)] {
                self.put(
                    a,
                    x + dx,
                    y,
                    if self.ascii {
                        "*"
                    } else if dx == 6 {
                        "·"
                    } else {
                        "✦"
                    },
                    t.role_fg(Role::Gold),
                );
            }
        }
        let y = if tall { 11 } else { 0 };
        for (j, (s, style)) in [
            (
                l.tr("All caught up", "Всё разобрано"),
                t.role_fg_bold(Role::Text),
            ),
            (
                l.tr(
                    "No agents are waiting for your answer.",
                    "Никто из агентов не ждёт вашего ответа.",
                ),
                t.role_fg(Role::Subtext),
            ),
            (
                l.tr(
                    "New events will appear here and ring the bell.",
                    "Новое событие появится здесь и позовёт колоколом.",
                ),
                t.dim(),
            ),
        ]
        .iter()
        .enumerate()
        {
            self.put(
                a,
                a.width.saturating_sub(s.width() as u16) / 2,
                y + j as u16,
                s,
                *style,
            );
        }
        let day = &self.i.day;
        if !day.runners.is_empty() && a.height > 4 {
            let header = if tall { y + 4 } else { 3 };
            let height = if a.height >= header + 6 { 2 } else { 1 };
            draw_section_header(
                line(a, header),
                l.tr("Working now", "Сейчас работают"),
                day.runners.len(),
                Role::Foam,
                true,
                t,
                self.b,
            );
            for (j, r) in day.runners.iter().take(2).enumerate() {
                let y = header + 1 + j as u16 * height;
                if y + height >= a.height {
                    break;
                }
                let card = Rect::new(a.x, a.y + y, a.width, height);
                draw_card_frame(card, Role::Foam, false, t, self.b);
                let key = SetMember::agent(r);
                let title = self
                    .i
                    .titles
                    .get(&key)
                    .map_or(l.tr("Agent", "Агент"), String::as_str);
                let age = self.age(r.state_started_ms, true);
                let provider = r.owner.provider.map_or("", |p| p.slug());
                let end = a.width.saturating_sub(age.len() as u16 + 1);
                let start = end.saturating_sub(provider.len() as u16 + 1);
                self.put(
                    card,
                    3,
                    0,
                    if self.ascii {
                        "*"
                    } else if j == 0 {
                        "⠹"
                    } else {
                        "⠼"
                    },
                    t.role_fg_bold(Role::Foam),
                );
                self.put(
                    Rect {
                        width: start,
                        ..card
                    },
                    5,
                    0,
                    title,
                    t.role_fg_bold(Role::Text),
                );
                self.put(card, start, 0, provider, t.dim());
                self.put(card, end, 0, &age, t.role_fg(Role::Subtext));
                let d = &r.lead.details;
                let what = d
                    .last_assistant_message
                    .as_ref()
                    .or(d.prompt.as_ref())
                    .map_or("", String::as_str);
                self.put(
                    card,
                    5,
                    1,
                    if self.ascii {
                        "..-==-."
                    } else if j == 0 {
                        "▁▂▃▅▆▅▃"
                    } else {
                        "▁▁▂▃▂▁▁"
                    },
                    t.role_fg(Role::Foam),
                );
                self.put(
                    card,
                    13,
                    1,
                    &format_agent_detail(what, l),
                    t.role_fg(Role::Subtext),
                );
            }
        }
        if !self.i.filter.expand_read {
            self.history(line(a, if tall { 21 } else { a.height - 1 }));
        }
        self.summary(right);
    }
    fn summary(&mut self, right: Rect) {
        let t = self.t;
        let l = self.l;
        let day = &self.i.day;
        let date = chrono::DateTime::from_timestamp_millis(self.i.now as i64)
            .map(|d| {
                if l == UiLang::En {
                    d.format("today, %d %b").to_string()
                } else {
                    let months = [
                        "янв", "фев", "мар", "апр", "май", "июн", "июл", "авг", "сен", "окт",
                        "ноя", "дек",
                    ];
                    use chrono::Datelike;
                    format!("сегодня, {} {}", d.day(), months[d.month0() as usize])
                }
            })
            .unwrap_or_default();
        let mut a = self.panel(
            right,
            Line::styled(
                l.tr(" Day summary ", " Итог дня "),
                t.role_fg_bold(Role::Text),
            ),
            &date,
            Role::Muted,
        );
        a.x += 1;
        a.width = a.width.saturating_sub(2);
        let w = (a.width + 1) / 4;
        for (j, (value, label, role)) in [
            (
                day.recent.len().to_string(),
                l.tr("resolved", "разобрано"),
                Role::Text,
            ),
            (
                format!("{}:{:02}", day.wait / 60, day.wait % 60),
                l.tr("avg. wait", "ожидание ср."),
                Role::Success,
            ),
            (
                day.prs.to_string(),
                l.tr("PRs ready", "PR готовы"),
                Role::Iris,
            ),
            (
                day.fixed.to_string(),
                l.tr("fixed", "сбой починен"),
                Role::Gold,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let box_ =
                Rect::new(a.x + w * j as u16, a.y + 1, w.saturating_sub(1), 3).intersection(a);
            self.b.set_style(box_, t.surface_raised());
            self.put(box_, 1, 0, &value, t.role_fg_bold(role));
            self.put(box_, 1, 1, label, t.role_fg(Role::Subtext));
        }
        if a.height >= 19 {
            self.put(
                a,
                0,
                5,
                l.tr("Events by hour", "События по часам"),
                t.role_fg_bold(Role::Subtext),
            );
            self.put(
                a,
                a.width - 11,
                5,
                if self.ascii { "#" } else { "█" },
                t.role_fg(Role::Iris),
            );
            self.put(
                a,
                a.width - 9,
                5,
                l.tr("event", "событие"),
                t.role_fg(Role::Subtext),
            );
            let peak = day.bars.iter().max().copied().unwrap_or(0).max(5);
            for (j, &b) in day.bars.iter().enumerate() {
                let x = j as u16 * (a.width / 14);
                if b == 0 {
                    self.put(a, x, 12, if self.ascii { "__" } else { "▁▁" }, t.border());
                }
                for k in 0..(b * 5).div_ceil(peak) {
                    self.put(
                        a,
                        x,
                        12 - k as u16,
                        if self.ascii { "##" } else { "██" },
                        t.role_fg(Role::Iris),
                    );
                }
                if j % 2 == 0 {
                    self.put(a, x, 13, &format!("{:02}", j + 9), t.dim());
                }
            }
        }
        let y = if a.height >= 19 { 15 } else { 4 };
        self.put(
            a,
            0,
            y,
            l.tr("Recently resolved", "Последнее, что вы разобрали"),
            t.role_fg_bold(Role::Subtext),
        );
        for (j, item) in day.recent.iter().take(3).enumerate() {
            let y = y + 1 + j as u16;
            let (g, c) = self.icon(item);
            self.put(a, 0, y, g, t.role_fg_bold(c));
            self.put(
                Rect { width: 14, ..a },
                2,
                y,
                &self.name(item),
                t.role_fg_bold(Role::Text),
            );
            let age = self.age(item.read_at_ms.unwrap_or(item.created_ms), false);
            let end = a.width.saturating_sub(age.len() as u16 + 1);
            self.put(
                Rect {
                    width: end.saturating_sub(1),
                    ..a
                },
                15,
                y,
                &format_agent_detail(item.summary.as_deref().unwrap_or(""), l),
                t.role_fg(Role::Subtext),
            );
            self.put(a, end, y, &age, t.dim());
        }
        self.put(
            a,
            0,
            21,
            l.tr(
                "Enter — open row · U — mark unread",
                "Enter — открыть строку · Г — вернуть в непрочитанные",
            ),
            t.dim(),
        );
        let mut hint = l
            .tr(
                "F2 — new agent · ⇧3 — unassigned tasks",
                "F2 — новый агент · ⇧3 — задачи без исполнителя",
            )
            .to_owned();
        if let Some(n) = day.tasks {
            hint.push_str(&format!(": {n}"));
        }
        self.put(a, 0, 22, &hint, t.dim());
    }
}
