#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::{
    theme::{Role, Theme, Tier},
    ui::{
        editor_chrome::*,
        system::panel::{ChromePanelSpec, Panel},
        system::wrap::truncate_tail,
    },
};
use ratatui_core::{buffer::Buffer, layout::Rect, style::Style, text::Line};
use unicode_width::UnicodeWidthStr;
struct Paint<'a> {
    b: &'a mut Buffer,
    t: &'a Theme,
    l: UiLang,
}
impl Paint<'_> {
    fn put(&mut self, a: Rect, x: u16, y: u16, s: &str, style: Style) {
        if x >= a.width || y >= a.height {
            return;
        }
        let safe = super::super::agents_bridge::display_text(s, self.t.tier() == Tier::T0, self.l);
        let text = truncate_tail(&safe, (a.width - x) as usize, self.t.tier());
        self.b
            .set_stringn(a.x + x, a.y + y, text, (a.width - x) as usize, style);
    }
    fn band(&mut self, a: Rect, selected: bool) {
        self.b.set_style(
            a,
            if selected {
                self.t.surface_raised()
            } else {
                self.t.surface_band()
            },
        );
        if selected {
            for y in 0..a.height {
                self.put(a, 0, y, "▌", self.t.role_fg(Role::Iris));
            }
        }
    }
    fn section(&mut self, a: Rect, y: u16, label: &str) {
        self.put(a, 0, y, &"─".repeat(a.width as usize), self.t.border());
        self.put(
            a,
            0,
            y,
            &format!("{label} "),
            self.t.role_fg_bold(Role::Iris),
        );
    }
    fn source(&self, e: &Entry, st: &Stage) -> String {
        let p = &e.fragment.provenance;
        p.agent_id
            .as_deref()
            .map(|id| {
                st.sessions
                    .iter()
                    .find(|(k, _)| k.key().id == id)
                    .map_or(id, |(_, s)| s.title.as_str())
            })
            .or(p.terminal_title.as_deref())
            .unwrap_or(self.l.tr("you", "вы"))
            .into()
    }
    fn list(&mut self, a: Rect, view: &PocketView, st: &Stage, entries: &[Entry]) {
        let t = self.t;
        let l = self.l;
        let search = row(a, 1);
        self.b.set_style(search, t.surface_band());
        self.put(
            search,
            1,
            0,
            if view.searching { ">" } else { "⌕" },
            t.role_fg(Role::Iris),
        );
        self.put(
            search,
            3,
            0,
            if let Some(agent) = &view.agent {
                agent
            } else if view.query.is_empty() {
                l.tr("Search fragments", "Найти во фрагментах")
            } else {
                &view.query
            },
            if view.searching { t.text() } else { t.dim() },
        );
        let mut x = 1;
        for (i, label) in [
            l.tr("all", "всё"),
            l.tr("code", "код"),
            l.tr("output", "вывод"),
            l.tr("reply", "ответ"),
            l.tr("path", "путь"),
            l.tr("link", "ссылка"),
            l.tr("commit", "коммит"),
            "@",
        ]
        .iter()
        .enumerate()
        {
            let s = format!(" {label} ");
            self.put(
                a,
                x,
                2,
                &s,
                if view.chip == i {
                    t.section_badge(Role::Iris)
                } else {
                    t.surface_band().patch(t.role_fg(Role::Subtext))
                },
            );
            x += s.width() as u16 + 1;
        }
        self.put(
            a,
            1,
            4,
            l.tr("PINNED", "ЗАКРЕПЛЁННЫЕ"),
            t.role_fg_bold(Role::Muted),
        );
        self.put(
            a,
            14,
            4,
            l.tr(
                "a–z · \" + letter inserts immediately",
                "а–я · \" + буква вставляет сразу",
            ),
            t.dim(),
        );
        let pinned = entries.iter().take_while(|e| e.slot.is_some()).count();
        let page = if view.cursor < pinned {
            view.cursor / 6 * 6
        } else {
            0
        };
        let cw = a.width.saturating_sub(1) / 3;
        for (i, e) in entries.iter().enumerate().take(pinned).skip(page).take(6) {
            let n = (i - page) as u16;
            let card = Rect::new(
                a.x + 1 + n % 3 * cw,
                a.y + 5 + n / 3 * 3,
                cw.saturating_sub(1),
                2,
            )
            .intersection(a);
            self.band(card, i == view.cursor);
            self.put(
                card,
                1,
                0,
                &format!(" {} ", slot_label(e.slot.unwrap(), l)),
                t.section_badge(Role::Iris),
            );
            self.put(
                card,
                5,
                0,
                icon(e, t.tier() == Tier::T0).0,
                t.role_fg(Role::Gold),
            );
            self.put(card, 8, 0, &e.title, t.role_fg_bold(Role::Text));
            self.put(card, 5, 1, &self.source(e, st), t.dim());
        }
        self.put(
            a,
            1,
            11,
            &format!(
                "{} {} · {}",
                l.tr("RECENT · ring", "НЕДАВНИЕ · кольцо"),
                st.settings.ring,
                l.tr("newest first", "новые сверху")
            ),
            t.role_fg_bold(Role::Muted),
        );
        let visible = a.height.saturating_sub(12) as usize / 2;
        let start = view
            .cursor
            .saturating_sub(pinned)
            .saturating_add(1)
            .saturating_sub(visible);
        for (n, (i, e)) in entries
            .iter()
            .enumerate()
            .skip(pinned + start)
            .take(visible)
            .enumerate()
        {
            let card = Rect::new(a.x, a.y + 12 + n as u16 * 2, a.width, 2).intersection(a);
            self.band(card, i == view.cursor);
            let (glyph, role) = icon(e, t.tier() == Tier::T0);
            self.put(card, 1, 0, glyph, t.role_fg_bold(role));
            self.put(
                Rect {
                    width: card.width.saturating_sub(7),
                    ..card
                },
                4,
                0,
                &e.title,
                t.text(),
            );
            self.put(
                card,
                card.width.saturating_sub(6),
                0,
                &clock(e.fragment.provenance.captured_at_ms),
                t.dim(),
            );
            let p = &e.fragment.provenance;
            let detail = p.turn_id.as_ref().map_or_else(
                || {
                    if e.shell {
                        l.tr("command", "команда")
                    } else {
                        kind(p.source_kind, l)
                    }
                    .into()
                },
                |turn| format!("{} {turn}", l.tr("turn", "ход")),
            );
            self.put(
                card,
                4,
                1,
                &format!("{} · {detail}", self.source(e, st)),
                t.dim(),
            );
        }
        if entries.is_empty() {
            self.put(
                a,
                2,
                13,
                l.tr("No fragments match", "Фрагменты не найдены"),
                t.dim(),
            );
        }
    }
    fn preview(&mut self, a: Rect, e: Option<&Entry>, st: &Stage) {
        let t = self.t;
        let l = self.l;
        let title = e
            .map(|e| {
                e.slot.map_or_else(
                    || e.title.clone(),
                    |k| {
                        format!(
                            "{} · {}",
                            slot_label(k, l),
                            if e.fragment.provenance.path.is_some() {
                                title(&e.fragment)
                            } else {
                                e.title.clone()
                            }
                        )
                    },
                )
            })
            .unwrap_or_else(|| l.tr("Pocket", "Карман").into());
        let title = super::super::agents_bridge::display_text(&title, t.tier() == Tier::T0, l);
        let a = Panel::paint_chrome(
            a,
            ChromePanelSpec {
                left_title: Line::styled(format!(" {title} "), t.role_fg_bold(Role::Text)),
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
        let Some(e) = e else {
            self.put(
                a,
                0,
                1,
                l.tr("Select a fragment", "Выберите фрагмент"),
                t.dim(),
            );
            return;
        };
        let p = &e.fragment.provenance;
        let rust = p.source_kind == SourceKind::Code
            && p.path.as_deref().is_some_and(|p| p.ends_with(".rs"));
        let n = e.fragment.text.lines().count();
        let sub = format!(
            "{}{} · {n} {}",
            kind(p.source_kind, l),
            if rust { " · Rust" } else { "" },
            l.tr("lines", "строки")
        );
        self.put(a, 0, 1, &sub, t.dim());
        for (i, s) in e.fragment.text.lines().take(3).enumerate() {
            let r = row(a, 3 + i as u16);
            self.b.set_style(r, t.surface_band());
            if let Some((line, _)) = p.line_range {
                self.put(r, 1, 0, &line.saturating_add(i as u32).to_string(), t.dim());
            }
            self.put(r, 5, 0, s, t.text());
            if rust && t.tier() != Tier::T0 {
                let name = s
                    .split_once("fn ")
                    .map(|(_, rest)| {
                        rest.split(|c: char| !c.is_alphanumeric() && c != '_')
                            .next()
                            .unwrap_or("")
                    })
                    .unwrap_or("");
                for (token, role) in [
                    ("pub", Role::VibeOrange),
                    ("fn", Role::Iris),
                    (name, Role::Foam),
                    ("Duration", Role::Foam),
                    ("u32", Role::Gold),
                ] {
                    if !token.is_empty()
                        && let Some(at) = s.find(token)
                    {
                        self.put(r, 5 + s[..at].width() as u16, 0, token, t.role_fg(role));
                    }
                }
            }
        }
        let compact = a.height < 25;
        self.section(a, 7, l.tr("SOURCE", "ИСТОЧНИК"));
        let session = st.sessions.iter().find(|(id, _)| {
            p.agent_id.as_deref() == Some(id.key().id.as_str())
                && p.host.as_deref().is_none_or(|h| h == id.key().host.0)
        });
        let mut fields = Vec::new();
        if p.agent_id.is_some() || p.terminal_title.is_some() {
            let provider = session
                .and_then(|(_, s)| s.provider)
                .map(|p| format!(" · {}", p.slug()))
                .unwrap_or_default();
            fields.push((
                l.tr("Agent", "Агент"),
                format!("◆ {}{provider}", self.source(e, st)),
            ));
        }
        if let Some(turn) = &p.turn_id {
            fields.push((
                l.tr("Turn", "Ход"),
                p.terminal_title
                    .as_ref()
                    .map_or_else(|| turn.clone(), |title| format!("{turn} · «{title}»")),
            ));
        }
        if let Some(path) = &p.path {
            fields.push((
                l.tr("File", "Файл"),
                format!(
                    "{path}{}",
                    p.line_range
                        .map(|(a, b)| format!(", {} {a}–{b}", l.tr("lines", "строки")))
                        .unwrap_or_default()
                ),
            ));
        }
        if let Some((_, s)) = session
            && !s.branch.is_empty()
        {
            fields.push((
                l.tr("Branch", "Ветка"),
                format!(
                    "⎇ {} · {}",
                    s.branch,
                    s.root.file_name().unwrap_or_default().to_string_lossy()
                ),
            ));
        }
        if p.captured_at_ms > 0 {
            fields.push((
                l.tr("Taken", "Взято"),
                format!(
                    "{} · {}",
                    if std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .is_ok_and(|d| d.as_secs() / 86400 == p.captured_at_ms / 86400000)
                    {
                        format!("{} {}", l.tr("today", "сегодня"), clock(p.captured_at_ms))
                    } else {
                        clock(p.captured_at_ms)
                    },
                    l.tr("with D", "клавишей В")
                ),
            ));
        }
        for (i, (key, val)) in fields.iter().take(if compact { 1 } else { 5 }).enumerate() {
            self.put(a, 0, 8 + i as u16, key, t.dim());
            self.put(a, 8, 8 + i as u16, val, t.role_fg(Role::Subtext));
        }
        let y = if compact { 9 } else { 14 };
        self.section(a, y, l.tr("ACTIONS", "ДЕЙСТВИЯ"));
        let alt = e
            .slot
            .map(|k| format!("\" + {}", slot_label(k, l)))
            .unwrap_or_else(|| l.tr("P", "П").into());
        for (i, (key, text)) in [
            (
                l.tr("Q", "Ц"),
                l.tr("Quote into message", "Цитировать в сообщение"),
            ),
            ("Ctrl+Enter", l.tr("Send to agent…", "Отправить агенту…")),
            (l.tr("C", "С"), clipboard_label(l)),
            (
                l.tr("O", "О"),
                l.tr("Open source in editor", "Открыть источник в редакторе"),
            ),
            (
                alt.as_str(),
                if e.slot.is_some() {
                    l.tr(
                        "Insert into selected agent input",
                        "Вставить в ввод выбранного агента",
                    )
                } else {
                    l.tr("Pin to letter slot", "Закрепить в ячейке")
                },
            ),
            ("Del", l.tr("Remove from Pocket", "Убрать из Кармана")),
        ]
        .iter()
        .enumerate()
        {
            let r = row(a, y + 1 + i as u16);
            if i == 0 {
                self.band(r, true);
            }
            self.put(r, 2, 0, key, t.role_fg_bold(Role::Iris));
            self.put(
                r,
                14,
                0,
                text,
                if i == 0 {
                    t.role_fg_bold(Role::Text)
                } else {
                    t.role_fg(Role::Subtext)
                },
            );
        }
        let target = st.layout.current().and_then(|id| st.sessions.get(id));
        let (recipient, role) = if let Some(s) = target {
            use vibe_agents::AttentionState as A;
            let (state, role) = match s.attention {
                Some(A::Asking) => (
                    l.tr(
                        "waiting for you — insert after reply",
                        "ждёт вас — вставлю после ответа",
                    ),
                    Role::Love,
                ),
                Some(A::Working) => (
                    l.tr("working — will queue", "работает — в очередь"),
                    Role::Foam,
                ),
                Some(A::Idle) => (l.tr("ready", "готов"), Role::Success),
                _ => (l.tr("unknown", "неизвестно"), Role::Muted),
            };
            (format!("◆ {} · {state}", s.title), role)
        } else {
            (
                l.tr("Select an agent on Desk", "Выберите агента на Пульте")
                    .into(),
                Role::Muted,
            )
        };
        let recipient_y = y + if compact { 7 } else { 8 };
        self.put(a, 0, recipient_y, l.tr("To:", "Кому:"), t.dim());
        self.put(a, 6, recipient_y, &recipient, t.role_fg(role));
        self.put(
            a,
            0,
            y + 10,
            l.tr(
                "Pocket is shared across all agents and stored on the host.",
                "Карман общий для всех агентов и хранится на хосте.",
            ),
            t.dim(),
        );
    }
}
mod screen;
pub(in super::super) use screen::draw;
use screen::row;
