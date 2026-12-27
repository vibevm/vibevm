#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::{
    theme::{Role, Tier},
    ui::system::panel::{ChromePanelSpec, Panel},
};
use chrono::Datelike;
use ratatui_core::{
    style::{Modifier, Style},
    text::Line,
};
use unicode_width::UnicodeWidthStr;
pub(super) fn row(a: Rect, y: u16) -> Rect {
    Rect::new(a.x, a.y + y, a.width, 1).intersection(a)
}
pub(super) struct Paint<'a> {
    pub b: &'a mut Buffer,
    pub t: &'a Theme,
    pub l: UiLang,
}
fn date(ms: i64) -> DateTime<Utc> {
    DateTime::from_timestamp_millis(ms).unwrap_or_default()
}
fn day(ms: i64, now: i64, l: UiLang) -> String {
    let dt = date(ms);
    match (date(now).date_naive() - dt.date_naive()).num_days() {
        0 => l.tr("today", "сегодня").into(),
        1 => l.tr("yesterday", "вчера").into(),
        _ if l == UiLang::Ru => format!(
            "{} {}",
            dt.day(),
            [
                "января",
                "февраля",
                "марта",
                "апреля",
                "мая",
                "июня",
                "июля",
                "августа",
                "сентября",
                "октября",
                "ноября",
                "декабря"
            ][dt.month0() as usize]
        ),
        _ => dt.format("%e %B").to_string(),
    }
}
pub(super) fn money(c: i64) -> String {
    format!("${}.{:02}", c / 100, c % 100)
}
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut out = vec![];
    for line in text.lines() {
        let mut part = String::new();
        for word in line.split_whitespace() {
            if !part.is_empty() && part.width() + word.width() + 1 > width {
                out.push(std::mem::take(&mut part))
            }
            if !part.is_empty() {
                part.push(' ')
            }
            for c in word.chars() {
                if part.width() >= width {
                    out.push(std::mem::take(&mut part))
                }
                part.push(c)
            }
        }
        out.push(part)
    }
    out
}
impl Paint<'_> {
    pub(super) fn put(&mut self, a: Rect, x: u16, y: u16, s: impl AsRef<str>, ink: Style) {
        if x < a.width && y < a.height {
            self.b.set_stringn(
                a.x + x,
                a.y + y,
                display_text(s.as_ref(), self.t.tier() == Tier::T0, self.l),
                usize::from(a.width - x),
                ink,
            );
        }
    }
    pub(super) fn list(&mut self, a: Rect, v: &ViewState, hits: &[&Entry]) {
        let (t, l) = (self.t, self.l);
        self.b.set_style(row(a, 1), t.surface_band());
        self.put(
            a,
            1,
            1,
            if t.tier() == Tier::T0 { "/" } else { "⌕" },
            t.role_fg(Role::Iris),
        );
        self.put(
            a,
            3,
            1,
            format!("{}{}", v.query, if v.editing { "_" } else { "" }),
            t.role_fg_bold(Role::Text),
        );
        let scope = if v.enabled {
            l.tr("text, prompts and summaries", "в тексте, промптах и итогах")
        } else {
            l.tr("titles and metadata", "названия и метаданные")
        };
        self.put(
            a,
            1,
            2,
            format!("{} {} · {scope}", hits.len(), l.tr("sessions", "сессий")),
            t.dim(),
        );
        let mut y = 4;
        let mut prev = String::new();
        let max = usize::from(a.height.saturating_sub(4) / 4).clamp(1, 6);
        for (i, e) in hits
            .iter()
            .enumerate()
            .skip(v.cursor.saturating_sub(max - 1))
            .take(max)
        {
            let label = day(e.started_ms, v.now, l);
            if label != prev {
                if !prev.is_empty() {
                    y += 1
                }
                self.put(a, 1, y, label.to_uppercase(), t.role_fg_bold(Role::Muted));
                prev = label;
                y += 1
            }
            let (sign, role) = match e.status.as_str() {
                "success" => ("✓", Role::Success),
                "interrupted" => ("×", Role::Love),
                "limit" => ("⊘", Role::Gold),
                _ => ("·", Role::Muted),
            };
            for j in [y, y + 1] {
                self.b.set_style(
                    row(a, j),
                    if i == v.cursor {
                        t.surface_raised()
                    } else {
                        t.surface_band()
                    },
                );
                if i == v.cursor {
                    self.put(a, 0, j, "▌", t.role_fg(role))
                }
            }
            self.put(a, 2, y, sign, t.role_fg_bold(role));
            self.put(
                a,
                4,
                y,
                e.title.chars().take(15).collect::<String>(),
                t.role_fg_bold(Role::Text),
            );
            if a.width >= 43 {
                self.put(a, 20, y, &e.provider, t.dim());
                let m = e.duration_minutes;
                let duration = if m >= 60 {
                    format!(
                        "{}{} {:02}{}",
                        m / 60,
                        l.tr("h", "ч"),
                        m % 60,
                        l.tr("m", "м")
                    )
                } else {
                    format!("{m}{}", l.tr("m", "м"))
                };
                self.put(
                    a,
                    a.width - 15,
                    y,
                    format!("{duration:>6}   {:>5}", money(e.cents)),
                    t.key_desc(),
                );
            }
            self.put(
                a,
                4,
                y + 1,
                &e.subtitle,
                if matches!(role, Role::Love | Role::Gold) {
                    t.role_fg(role)
                } else {
                    t.key_desc()
                },
            );
            y += 2;
        }
    }
    fn heading(&mut self, a: Rect, y: u16, s: &str) {
        self.put(a, 0, y, s, self.t.role_fg_bold(Role::Iris));
        self.put(
            a,
            s.width() as u16 + 1,
            y,
            "─".repeat(usize::from(a.width.saturating_sub(s.width() as u16 + 3))),
            self.t.dim(),
        );
    }
    pub(super) fn detail(&mut self, a: Rect, v: &ViewState, e: &Entry) {
        let (t, l) = (self.t, self.l);
        let title = format!(
            " {} · {} · {} {}–{} ",
            e.title,
            e.provider,
            day(e.started_ms, v.now, l),
            date(e.started_ms).format("%H:%M"),
            date(
                e.started_ms
                    .saturating_add(e.duration_minutes.saturating_mul(60000))
            )
            .format("%H:%M")
        );
        let a = Panel::paint_chrome(
            a,
            ChromePanelSpec {
                left_title: Line::styled(
                    display_text(&title, t.tier() == Tier::T0, l),
                    t.role_fg_bold(Role::Text),
                ),
                right_title: None,
                bottom_right: None,
                border_style: t.role_fg(Role::Iris),
                bg: t.base(),
                rounded: true,
                focused: true,
                inset_x: 1,
            },
            t,
            self.b,
        )
        .inner;
        let width = v.chat.columns(a.width.into());
        let diff = v.chat.diff(&e.diff);
        if let Some(top) = v.journal {
            let mut lines = wrap(&v.chat.filter(&v.transcript), width);
            lines.extend(wrap(diff, width));
            for (y, line) in lines
                .iter()
                .skip(top.min(lines.len().saturating_sub(a.height.into())))
                .take(a.height.into())
                .enumerate()
            {
                self.put(a, 0, y as u16, line, t.text())
            }
            return;
        }
        self.put(
            a,
            0,
            1,
            format!(
                "⎇ {} · {} · {} {}",
                e.path,
                diff,
                e.turns,
                l.tr("turns", "ход")
            ),
            t.key_desc(),
        );
        self.heading(a, 3, l.tr("SUMMARY", "ИТОГ"));
        for (i, line) in wrap(&v.chat.filter(&e.summary), width)
            .iter()
            .take(3)
            .enumerate()
        {
            self.put(a, 0, 4 + i as u16, line, t.text())
        }
        self.heading(a, 8, l.tr("LAST TURN", "ПОСЛЕДНИЙ ХОД"));
        self.put(a, 0, 9, ">", t.dim());
        self.put(a, 2, 9, &e.prompt, t.key_desc());
        let text = v.chat.filter(&e.text);
        for (i, line) in wrap(&text, width.saturating_sub(2).max(2))
            .iter()
            .take(if v.query.is_empty() { 5 } else { 2 })
            .enumerate()
        {
            self.put(a, 0, 10 + i as u16, "●", t.role_fg(Role::Success));
            self.put(a, 2, 10 + i as u16, line, t.key_desc())
        }
        if let Some(term) = v.query.split_whitespace().next() {
            let stem = term.trim_end_matches('и').to_lowercase();
            if !stem.is_empty()
                && let Some(line) = text
                    .lines()
                    .chain([e.prompt.as_str()])
                    .chain(v.chat.filter(&e.summary).lines())
                    .find(|s| s.to_lowercase().contains(&stem))
            {
                let label = l.tr("Match: ", "Совпадение: ");
                self.put(a, 0, 13, label, t.dim());
                let mut x = label.width() as u16;
                for word in line.split_whitespace() {
                    let style = if word.to_lowercase().contains(&stem) {
                        t.role_fg_bold(Role::Gold).add_modifier(Modifier::REVERSED)
                    } else {
                        t.key_desc()
                    };
                    self.put(a, x, 13, word, style);
                    x = x.saturating_add((word.width() + 1).min(65535) as u16);
                    if x >= a.width {
                        break;
                    }
                }
            }
        }
        self.heading(a, 15, l.tr("CONTINUE", "ПРОДОЛЖИТЬ"));
        self.b.set_style(row(a, 16), t.surface_raised());
        self.put(a, 0, 16, "▌", t.role_fg(Role::Iris));
        for (i, (key, label, note)) in [
            (
                "Enter",
                l.tr("Resume session", "Возобновить сессию"),
                l.tr("same agent", "тот же агент").into(),
            ),
            (
                l.tr("R", "О"),
                l.tr("Reply", "Ответить"),
                format!("{} {}", l.tr("from turn", "от хода"), e.turns),
            ),
            (
                l.tr("P", "П"),
                l.tr("Continue in another agent…", "Продолжить в другом агенте…"),
                l.tr("summary + diff", "итог и дифф").into(),
            ),
            (
                l.tr("J", "Ж"),
                l.tr("Open full journal", "Открыть журнал целиком"),
                String::new(),
            ),
        ]
        .iter()
        .enumerate()
        {
            let y = 16 + i as u16;
            self.put(a, 2, y, key, t.role_fg_bold(Role::Iris));
            self.put(
                a,
                9,
                y,
                label,
                if i == 0 {
                    t.role_fg_bold(Role::Text)
                } else {
                    t.key_desc()
                },
            );
            self.put(a, 39, y, note, t.dim())
        }
    }
}
