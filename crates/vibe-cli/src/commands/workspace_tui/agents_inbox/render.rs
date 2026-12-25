#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A09-inbox-and-search#inbox"
);
use super::*;
use crate::commands::tree::tui::ui::{
    editor_chrome::*,
    system::panel::{ChromePanelSpec, Panel},
};
use ratatui_core::{
    style::Modifier,
    text::{Line, Span},
};
use unicode_width::UnicodeWidthStr;

pub(super) struct View<'a> {
    pub b: &'a mut Buffer,
    pub t: &'a Theme,
    pub l: UiLang,
    pub i: &'a Inbox,
    pub ascii: bool,
}
pub(super) fn line(a: Rect, y: u16) -> Rect {
    Rect::new(a.x, a.y + y, a.width, 1).intersection(a)
}
impl View<'_> {
    pub fn safe(&self, s: &str) -> String {
        super::super::agents_bridge::display_text(s, self.ascii, self.l)
    }
    pub fn put(&mut self, a: Rect, x: u16, y: u16, s: &str, style: Style) {
        if x >= a.width || y >= a.height {
            return;
        }
        let w = usize::from(a.width - x);
        let text = clip_ellipsis(&self.safe(s), w, self.ascii);
        self.b.set_stringn(a.x + x, a.y + y, text, w, style);
    }
    pub fn panel(&mut self, a: Rect, title: Line<'_>, right: &str, role: Role) -> Rect {
        Panel::paint_chrome(
            a,
            ChromePanelSpec {
                left_title: title,
                right_title: (!right.is_empty())
                    .then(|| Line::styled(format!(" {right} "), self.t.dim())),
                bottom_right: None,
                border_style: self.t.role_fg(role),
                bg: self.t.base(),
                rounded: true,
                focused: role == Role::Iris,
                inset_x: 1,
            },
            self.t,
            self.b,
        )
        .inner
    }
    pub fn name(&self, item: &ActivityItem) -> String {
        let key = SetMember::Agent(HostQualifiedId {
            host: item.host_id.clone(),
            id: item.agent_id.0.clone(),
        });
        self.safe(
            self.i
                .titles
                .get(&key)
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .unwrap_or(self.l.tr("Agent", "Агент")),
        )
    }
    pub fn age(&self, time: u64, clock: bool) -> String {
        let s = self.i.now.saturating_sub(time) / 1000;
        if clock || s < 60 {
            format!("{}:{:02}", s / 60, s % 60)
        } else {
            format!("{}{}", s / 60, self.l.tr("m", "м"))
        }
    }
    pub fn icon(&self, item: &ActivityItem) -> (&'static str, Role) {
        let (g, a, c) = match item.attention_state {
            State::Asking
                if matches!(item.ask_kind, Some(AskKind::Permission | AskKind::Question)) =>
            {
                ("◆", "!", Role::Love)
            }
            State::Asking => ("◇", "?", Role::Love),
            State::Failed => ("×", "x", Role::Love),
            State::Working => ("⠹", "~", Role::Foam),
            _ => ("✓", "+", Role::Success),
        };
        (if self.ascii { a } else { g }, c)
    }
    fn card(&mut self, a: Rect, r: &Row, active: bool) {
        let t = self.t;
        let item = &r.item;
        let (glyph, color) = self.icon(item);
        draw_card_frame(a, color, active, t, self.b);
        let age = self.age(item.created_ms, r.asking());
        let x = a.width - 1 - age.width() as u16;
        let mut parts = vec![
            Span::styled(glyph, t.role_fg_bold(color)),
            Span::raw(" "),
            Span::styled(self.name(item), t.role_fg_bold(Role::Text)),
            Span::styled(
                self.safe(&format!(" · {}", label(r, self.l))),
                t.role_fg(Role::Subtext),
            ),
        ];
        if !item.read {
            parts.push(Span::styled(
                if self.ascii { " *" } else { " ●" },
                t.role_fg(Role::Iris),
            ));
        }
        self.b
            .set_line(a.x + 3, a.y, &parts.into(), x.saturating_sub(4));
        self.put(
            a,
            x,
            0,
            &age,
            t.role_fg(if active { Role::Text } else { Role::Subtext }),
        );
        let ink = match item.attention_state {
            State::Asking => Role::Gold,
            State::Failed => Role::Love,
            _ => Role::Subtext,
        };
        self.put(
            Rect {
                width: a.width - 1,
                ..a
            },
            5,
            1,
            &format_agent_detail(detail(r), self.l),
            t.role_fg(ink),
        );
    }
    fn list(&mut self, a: Rect) {
        let i = self.i;
        let l = self.l;
        let t = self.t;
        enum Entry<'a> {
            Heading(&'a Section, usize),
            Card(usize, u16),
            Gap(bool),
        }
        let mut entries = Vec::new();
        let mut selected = 0;
        let mut y = 0;
        let mut n = 0;
        for group in i.rows.chunk_by(|a, b| a.section == b.section) {
            let section = &group[0].section;
            if section != &Section::Flat {
                entries.push((y, Entry::Heading(section, group.len())));
                y += 1;
            }
            for (idx, r) in group.iter().enumerate() {
                let h = if i.filter.compact || detail(r).trim().is_empty() {
                    1
                } else {
                    2
                };
                entries.push((y, Entry::Card(n, h)));
                y += h;
                if n == i.cursor {
                    selected = y;
                }
                if h == 2 {
                    entries.push((y, Entry::Gap(idx + 1 < group.len())));
                    y += 1;
                }
                n += 1;
            }
        }
        let skip = selected.saturating_sub(a.height);
        for (pos, entry) in entries {
            let Some(y) = pos.checked_sub(skip) else {
                continue;
            };
            if y >= a.height {
                break;
            }
            let row = line(a, y);
            match entry {
                Entry::Heading(section, count) => {
                    let (title, color) = match section {
                        Section::Ask => (l.tr("Needs answer", "Нужен ответ"), Role::Love),
                        Section::Failed => (l.tr("Failures", "Сбои"), Role::Love),
                        Section::Review => (l.tr("Done", "Готово"), Role::Success),
                        Section::Read => (l.tr("Read today", "Прочитано сегодня"), Role::Muted),
                        Section::Named(name) => (name.as_str(), Role::Foam),
                        Section::Flat => continue,
                    };
                    draw_section_header(row, &self.safe(title), count, color, true, t, self.b);
                }
                Entry::Card(idx, h) => self.card(
                    Rect {
                        height: h.min(a.height - y),
                        ..row
                    },
                    &i.rows[idx],
                    idx == i.cursor,
                ),
                Entry::Gap(true) => self.rule(row, 3),
                _ => {}
            }
        }
        if !i.filter.expand_read && y - skip < a.height {
            self.history(line(a, y - skip));
        }
    }
    pub fn history(&mut self, a: Rect) {
        draw_section_header(
            a,
            self.l.tr("Read today", "Прочитано сегодня"),
            self.i.collapsed,
            Role::Muted,
            false,
            self.t,
            self.b,
        );
    }
    fn rule(&mut self, a: Rect, pad: u16) {
        self.put(
            a,
            pad,
            0,
            &if self.ascii { "-" } else { "─" }.repeat((a.width - 2 * pad) as usize),
            self.t.border(),
        );
    }
    fn preview(&mut self, a: Rect, r: &Row, preview: Option<(&EventId, &str)>) {
        let l = self.l;
        let t = self.t;
        let i = self.i;
        let item = &r.item;
        let (g, c) = self.icon(item);
        let name = self.name(item);
        let mut meta = String::new();
        if let Some(p) = r.live.as_ref().and_then(|v| v.owner.provider) {
            meta.push_str(&format!(" · {}", p.slug()));
        }
        if let Some(info) = i.info.get(&item.agent_id).filter(|v| !v.branch.is_empty()) {
            meta.push_str(&format!(" · ⎇ {}", info.branch));
        }
        let title = vec![
            Span::styled(format!(" {g} "), t.role_fg(c)),
            Span::styled(name, t.role_fg_bold(Role::Text)),
            Span::styled(self.safe(&format!("{meta} ")), t.dim()),
        ];
        let inner = self.panel(
            a,
            title.into(),
            l.tr("live preview", "живое превью"),
            Role::Iris,
        );
        if inner.is_empty() {
            return;
        }
        let d = r
            .live
            .as_ref()
            .filter(|v| v.attention_state == item.attention_state)
            .map(|v| &v.lead.details);
        let text = item
            .summary
            .as_deref()
            .or_else(|| {
                preview
                    .filter(|(id, _)| *id == &item.event_id && d.is_some())
                    .map(|p| p.1)
            })
            .unwrap_or_else(|| detail(r));
        let summary = format_agent_detail(text, l);
        let suggestion = r.suggestion(l);
        let full = inner.height >= 22;
        let top = if full { 6 } else { 0 };
        if full
            && let Some(message) = d
                .and_then(|v| v.last_assistant_message.as_deref())
                .filter(|s| *s != text)
        {
            for (j, s) in message.lines().take(4).enumerate() {
                self.put(
                    inner,
                    0,
                    j as u16 + 1,
                    &format_agent_detail(s, l),
                    if j == 1 { t.dim() } else { t.text() },
                );
            }
        }
        if r.asking() || suggestion.is_some() {
            let tool = d.and_then(|v| v.tool_name.as_deref()).unwrap_or("");
            let heading = if let Some(card) = &suggestion {
                card.title.to_string()
            } else if item.ask_kind == Some(AskKind::Permission) {
                format!(
                    "{}{}",
                    l.tr("Permission", "Разрешение"),
                    if tool.is_empty() {
                        String::new()
                    } else {
                        format!(" · {tool}")
                    }
                )
            } else {
                l.tr("Question", "Вопрос").into()
            };
            let box_area = Rect::new(
                inner.x,
                inner.y + top,
                inner.width - 1,
                9.min(inner.height - top),
            );
            let card = self.panel(
                box_area,
                Line::styled(self.safe(&format!(" {heading} ")), t.warning()),
                "",
                Role::Gold,
            );
            let command = summary
                .strip_prefix(&format!("{tool}: "))
                .unwrap_or(&summary);
            let desc = suggestion
                .as_ref()
                .map_or_else(|| command.to_owned(), |v| format_agent_detail(v.summary, l));
            let buttons = 4.min(card.height.saturating_sub(1));
            let mut content = wrap_preview(&desc, card.width.into(), buttons.into(), self.ascii);
            if r.asking()
                && let Some(data) = d
            {
                for s in [&data.prompt, &data.tool_input]
                    .into_iter()
                    .flatten()
                    .filter(|s| s.as_str() != text && s.as_str() != command)
                {
                    content.push(format_agent_detail(s, l));
                }
            }
            for (j, s) in content.iter().take(buttons.into()).enumerate() {
                self.put(
                    card,
                    0,
                    j as u16,
                    s,
                    match j {
                        0 => t.role_fg_bold(Role::Text),
                        1 => t.dim(),
                        _ => t.role_fg(Role::Subtext),
                    },
                );
            }
            // A command alone cannot establish what the provider will do on key 2.
            let permission = item.ask_kind == Some(AskKind::Permission)
                && r.live.as_ref().and_then(|v| v.owner.provider)
                    == Some(vibe_agents::Tier1Agent::Claude)
                && tool == "Bash";
            let prefix = command
                .split_whitespace()
                .take(2)
                .collect::<Vec<_>>()
                .join(" ");
            let always = format!(
                "{} {}",
                l.tr("Always for", "Всегда для"),
                clip_ellipsis(&prefix, 10, self.ascii)
            );
            let options = if let Some(v) = &suggestion {
                v.options
            } else if permission {
                [
                    l.tr("Yes", "Да"),
                    always.as_str(),
                    l.tr("No and say…", "Нет и сказать…"),
                ]
            } else {
                [
                    l.tr("Option 1", "Вариант 1"),
                    l.tr("Option 2", "Вариант 2"),
                    l.tr("Option 3", "Вариант 3"),
                ]
            };
            let mut x = 0;
            for (j, opt) in options.iter().enumerate() {
                self.put(
                    card,
                    x,
                    buttons,
                    &format!(" {} ", j + 1),
                    t.section_badge(if j == 0 { Role::Gold } else { Role::Muted }),
                );
                let text = self.safe(&format!(" {opt} "));
                self.put(
                    card,
                    x + 3,
                    buttons,
                    &text,
                    if j == 0 {
                        t.surface_raised().add_modifier(Modifier::BOLD)
                    } else {
                        t.surface_raised()
                    },
                );
                x += text.width() as u16 + 5;
            }
            if permission {
                self.put(
                    card,
                    0,
                    6,
                    l.tr(
                        "“No and say…” opens Message to this agent",
                        "«Нет и сказать…» откроет Сообщение этому агенту",
                    ),
                    t.dim(),
                );
            }
            if let Some(v) = suggestion {
                self.put(card, 0, 6, &format!("Enter {}", v.primary), t.dim());
            }
        } else {
            for (j, s) in wrap_preview(
                &summary,
                inner.width.into(),
                inner.height.min(14).into(),
                self.ascii,
            )
            .iter()
            .enumerate()
            {
                self.put(inner, 0, j as u16, s, t.text());
            }
        }
        let related = i
            .rows
            .iter()
            .map(|v| &v.item)
            .chain(i.day.recent.iter())
            .filter(|v| {
                v.agent_id == item.agent_id
                    && v.host_id == item.host_id
                    && v.event_id != item.event_id
            });
        for (j, v) in related.take(2).enumerate() {
            self.put(
                inner,
                0,
                17,
                l.tr("More from this agent", "Ещё в этом агенте"),
                t.role_fg_bold(Role::Subtext),
            );
            let turn = v.turn_id.as_ref().map_or("-", |id| id.0.as_str());
            let y = 18 + j as u16;
            self.put(
                inner,
                0,
                y,
                &format!("{} {turn}", l.tr("turn", "ход")),
                t.role_fg(Role::Foam),
            );
            self.put(
                inner,
                7,
                y,
                &format_agent_detail(v.summary.as_deref().unwrap_or(""), l),
                t.role_fg(if v.attention_state == State::Failed {
                    Role::Love
                } else {
                    Role::Subtext
                }),
            );
        }
        self.put(
            inner,
            0,
            21,
            l.tr(
                "Enter — open agent · W — quote",
                "Enter — открыть агента · Ц — цитировать",
            ),
            t.dim(),
        );
        self.put(
            inner,
            0,
            22,
            l.tr(
                "Z — snooze 15 min · U — read · E — clear",
                "Я — отложить на 15 мин · Г — прочитано · У — убрать",
            ),
            t.dim(),
        );
        self.put(
            inner,
            0,
            23,
            l.tr(
                "Shift+↓ — next event from this agent",
                "Shift+↓ — следующее событие этого агента",
            ),
            t.dim(),
        );
    }
}

pub(crate) fn draw(
    area: Rect,
    buf: &mut Buffer,
    inbox: &Inbox,
    theme: &Theme,
    lang: UiLang,
    preview: Option<(&EventId, &str)>,
) {
    let a = area.intersection(buf.area);
    if a.width < 24 || a.height < 12 {
        return;
    }
    let mut v = View {
        b: buf,
        t: theme,
        l: lang,
        i: inbox,
        ascii: theme.tier() == Tier::T0,
    };
    let ribbon = agents_ribbon_height(a.width, a.height, false);
    if ribbon > 0 {
        v.ribbon(line(a, 0));
    }
    let h = a.height - ribbon - 3;
    let stacked = a.width < 90;
    let w = if stacked {
        a.width
    } else {
        (u32::from(a.width) * 45 / 100) as u16
    };
    let left = Rect::new(a.x, a.y + ribbon, w, if stacked { h / 2 } else { h });
    let right = if stacked {
        Rect::new(a.x, left.bottom(), w, h - left.height)
    } else {
        Rect::new(left.right() + 1, left.y, a.width - w - 1, h)
    };
    v.b.set_style(left, theme.panel());
    v.put(
        left,
        1,
        0,
        lang.tr("Inbox", "Входящие"),
        theme.role_fg_bold(Role::Text),
    );
    let rules = lang.tr("quiet hours off · 2 rules", "тихие часы выкл · 2 правила");
    if w > 40 {
        v.put(left, w - 1 - rules.width() as u16, 0, rules, theme.dim());
    }
    v.rule(line(left, 1), 0);
    let footer = if left.height >= 25 { 4 } else { 0 };
    let list = Rect::new(left.x, left.y + 2, w, left.height - 2 - footer);
    if footer > 0 {
        v.rule(line(left, left.height - 4), 0);
        v.put(
            left,
            1,
            left.height - 3,
            lang.tr(
                "Bell: waiting > 2 min · phone: after MVP",
                "Колокол: ждёт > 2 мин · телефон: после MVP",
            ),
            theme.dim(),
        );
        v.put(
            left,
            1,
            left.height - 2,
            lang.tr(
                "Attention rules — 0 Settings ▸ Agents",
                "Правила внимания — 0 Настройки ▸ Агенты",
            ),
            theme.dim(),
        );
    }
    if let Some(r) = inbox.rows.get(inbox.cursor) {
        v.list(list);
        v.preview(right, r, preview);
    } else {
        v.zero(list, right);
    }
    v.footer(Rect::new(a.x, a.bottom() - 3, a.width, 3));
}
