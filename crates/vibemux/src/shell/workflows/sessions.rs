//! Client-owned session snapshots. Only running sessions are selectable.
use crate::{input::KeyCode, services::sessions::WelcomeBack};
use ratatui_core::{buffer::Buffer, layout::Rect, text::Line, widgets::Widget};
use vibe_mux::protocol::{SessionId, Size};
use vibe_tui_kit::{
    UiLang, UiTier, UiTokens,
    widgets::{ModalFrame, Scrim},
};

pub struct Desktop<'a> {
    pub name: &'a str,
    pub size: Size,
    pub windows: &'a [Rect],
}

pub struct Running<'a> {
    pub id: SessionId,
    pub name: &'a str,
    pub desktops: &'a [Desktop<'a>],
    pub clients: &'a [&'a str],
    pub activity: &'a str,
}

#[derive(Debug, PartialEq, Eq)]
pub enum SessionIntent {
    New,
    Attach { id: SessionId, view_only: bool },
}

#[derive(Default)]
pub struct SessionPicker {
    selected: usize,
}

impl SessionPicker {
    pub fn key(&mut self, key: KeyCode, rows: &[Running<'_>]) -> Option<SessionIntent> {
        use KeyCode::*;
        self.selected = self.selected.min(rows.len());
        match key {
            Down => self.selected = (self.selected + 1).min(rows.len()),
            Up => self.selected = self.selected.saturating_sub(1),
            Char('n' | 'N') => return Some(SessionIntent::New),
            Enter if self.selected == rows.len() => return Some(SessionIntent::New),
            Enter | Char('v' | 'V') => {
                return Some(SessionIntent::Attach {
                    id: rows.get(self.selected)?.id,
                    view_only: key != Enter,
                });
            }
            _ => (),
        }
        None
    }

    pub fn render(
        &self,
        rows: &[Running<'_>],
        l: UiLang,
        tier: UiTier,
        area: Rect,
        b: &mut Buffer,
    ) {
        let t = UiTokens::for_tier(tier);
        let inner = ModalFrame {
            tier,
            title: l.tr(" Sessions ", " Сессии "),
        }
        .render_inner(area, b);
        if inner.height < 3 {
            return;
        }
        let selected = self.selected.min(rows.len());
        let capacity = usize::from((inner.height - 3) / 7);
        let first = selected
            .min(rows.len().saturating_sub(1))
            .saturating_add(1)
            .saturating_sub(capacity);
        Line::from(l.tr(" Running", " Запущены"))
            .style(t.key_tip)
            .render(inner.rows().next().unwrap(), b);
        let mut y = inner.y + 1;
        for (i, session) in rows.iter().enumerate().skip(first).take(capacity) {
            let row = Rect::new(inner.x, y, inner.width, 7);
            let style = if i == selected {
                t.selection
            } else {
                t.overlay
            };
            let marker = if i == selected { ">" } else { " " };
            let clients = if session.clients.is_empty() {
                l.tr("none", "нет").into()
            } else {
                session.clients.join(", ")
            };
            let text = [
                format!("{marker} {}  {}", session.name, session.id),
                format!("  {}: {clients}", l.tr("Attached", "Подключены")),
                format!(
                    "  {}: {}",
                    l.tr("Since detach", "После отключения"),
                    session.activity
                ),
            ];
            let width = if row.width >= 70 {
                row.width / 2
            } else {
                row.width
            };
            for (s, r) in text.into_iter().zip(row.rows().skip(1)) {
                Line::from(s).style(style).render(Rect { width, ..r }, b);
            }
            for (d, x) in session
                .desktops
                .iter()
                .zip((inner.x + width..inner.right()).step_by(19))
            {
                let a = Rect::new(x, y, 18.min(inner.right() - x), 7);
                d.miniature(tier, a, b);
            }
            y += 7;
        }
        let marker = if selected == rows.len() { ">" } else { " " };
        Line::from(format!(
            "{marker} N  {}",
            l.tr("New session", "Новая сессия")
        ))
        .style(if selected == rows.len() {
            t.selection
        } else {
            t.overlay
        })
        .render(Rect::new(inner.x, y, inner.width, 1), b);
        Line::from(l.tr(
            " Enter  Attach     V  View only",
            " Enter  Подключиться     V  Только просмотр",
        ))
        .style(t.slim_bar)
        .render(Rect::new(inner.x, inner.bottom() - 1, inner.width, 1), b);
    }
}

impl Desktop<'_> {
    fn miniature(&self, tier: UiTier, area: Rect, b: &mut Buffer) {
        let a = ModalFrame {
            tier,
            title: self.name,
        }
        .render_inner(area, b);
        let scale = |n: u16, from: u16, to: u16| {
            (u32::from(n.min(from)) * u32::from(to) / u32::from(from.max(1))) as u16
        };
        let x = |n| a.x + scale(n, self.size.cols, a.width);
        let y = |n| a.y + scale(n, self.size.rows, a.height);
        for w in self.windows {
            let r = Rect::new(
                x(w.x),
                y(w.y),
                x(w.right()) - x(w.x),
                y(w.bottom()) - y(w.y),
            );
            ModalFrame { tier, title: "" }.render(r, b);
        }
    }
}

pub struct ReturnCard<'a> {
    pub history: &'a WelcomeBack,
    pub size: Size,
    pub activity: &'a str,
    pub lang: UiLang,
    pub tier: UiTier,
}
impl Widget for ReturnCard<'_> {
    fn render(self, area: Rect, b: &mut Buffer) {
        let Self {
            history,
            size,
            activity,
            lang: l,
            tier,
        } = self;
        let mut lines = vec![
            activity.to_owned(),
            format!(
                "{}: {}",
                l.tr(
                    "Pane exits while away",
                    "Пока вас не было, завершено процессов"
                ),
                history.total_exits
            ),
        ];
        for exit in history.recent_exits.iter().rev().take(3) {
            let code = exit
                .code
                .map_or_else(|| l.tr("signal", "сигнал").into(), |c| c.to_string());
            lines.push(format!(
                "  {}   {}: {code}",
                exit.pane,
                l.tr("exit", "код выхода")
            ));
        }
        if history.resize_adapted {
            let dim = format!("{}×{}", size.cols, size.rows);
            lines.push(match l {
                UiLang::Ru => {
                    format!("раскладка подстроена под {dim}, на большом экране вернётся как была")
                }
                UiLang::En => {
                    format!("Layout adapted to {dim}; the original returns on a larger screen")
                }
            });
        }
        let a = area.intersection(b.area);
        Scrim { tier }.render(a, b);
        let w = a.width.min(80);
        let h = a.height.min(lines.len() as u16 + 4);
        let card = Rect::new(a.x + (a.width - w) / 2, a.y + (a.height - h) / 2, w, h);
        let inner = ModalFrame {
            tier,
            title: l.tr(" Welcome back ", " С возвращением "),
        }
        .render_inner(card, b);
        for (s, r) in lines.into_iter().zip(inner.rows().skip(1)) {
            Line::from(s)
                .centered()
                .style(UiTokens::for_tier(tier).overlay)
                .render(r, b);
        }
    }
}

/// The launcher supplies its trusted invocation. Never interpolate a display name as shell syntax.
pub fn detached(lang: UiLang, name: &str, return_command: &str) -> String {
    let clean = |s: &str| s.replace(char::is_control, " ");
    format!(
        "{}: {}. {}: {}",
        lang.tr("Detached", "Отключено"),
        clean(name),
        lang.tr("Return", "Вернуться"),
        clean(return_command)
    )
}
