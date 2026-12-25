#![deny(unsafe_code)]
use super::*;
use vibe_agents::transfer::{Fragment, Provenance};
impl Stage {
    pub(super) fn remember(&mut self, text: String, quote: bool) {
        let Some(id) = self.layout.current() else {
            return;
        };
        let provenance = Provenance {
            agent_id: Some(id.key().id.clone()),
            terminal_title: Some(self.title(id).to_owned()),
            captured_at_ms: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64,
            ..Default::default()
        };
        if quote
            || self
                .pocket
                .capture(Fragment::output(&text, None, provenance))
                .unwrap_or(false)
        {
            self.captured = Some((text, quote));
        }
    }
    pub(super) fn selection_key(&mut self, k: KeyEvent) -> bool {
        if !(k.modifiers - M::SHIFT).is_empty() {
            return false;
        }
        let K::Char(c) = k.code else { return false };
        let screen = k.modifiers.contains(M::SHIFT) || c.is_uppercase();
        let quote = matches!(c, 'w' | 'ц');
        if matches!(c, 'c' | 'C' | 'с' | 'С') {
            self.action(
                if screen {
                    "pane.copy.screen"
                } else {
                    "pane.copy.clean"
                },
                None,
            );
            return true;
        }
        if screen || !quote && !matches!(c, 'd' | 'в') {
            return false;
        }
        let Some(session) = self.layout.current().and_then(|id| self.sessions.get(id)) else {
            return false;
        };
        let Some(term) = session.terminal.clone() else {
            return false;
        };
        let Ok(t) = term.lock() else { return true };
        let display = &session.display;
        let grid = t
            .grid()
            .viewport(display.scroll.min(t.grid().history.len()));
        if let Some(text) = display
            .selection
            .and_then(|sel| sel.text(&grid, false, false))
        {
            drop(t);
            self.remember(text, quote);
            self.status = match (self.ru, quote) {
                (true, true) => "Цитата для сообщения",
                (true, false) => "В Кармане",
                (false, true) => "Message quote",
                (false, false) => "In Pocket",
            }
            .into();
        }
        true
    }
}

use crate::commands::tree::tui::{
    theme::{Role, Theme, Tier},
    ui::{Window, system::wrap::truncate_tail},
};
use ratatui_core::{buffer::Buffer, style::Style, text::Line};
impl Stage {
    pub fn draw_message_overlay(&self, b: &mut Buffer, area: Rect, t: &Theme) {
        let Some(m) = &self.message else { return };
        let area = area.intersection(b.area);
        if area.width < 12 || area.height < 6 {
            return;
        }
        let tr = |en: &'static str, ru: &'static str| if self.ru { ru } else { en };
        let ascii = t.tier() == Tier::T0;
        let drawer = if area.width >= 100 { 36 } else { 0 };
        let space = Rect {
            width: area.width - drawer,
            ..area
        };
        let popup = Window::popup_rect(space, 78, 27);
        let title = format!(
            "{} - F2 / Ctrl+Enter {}",
            tr("Message", "Сообщение"),
            m.action(self.ru)
        );
        let r = Window::paint_popup(
            area,
            b,
            Line::styled(title, t.role_fg_bold(Role::Text)),
            popup,
            t.role_fg(Role::Iris),
            t,
            true,
        );
        let rows = self.message_rows_for(m, ascii);
        let Some(how) = rows
            .iter()
            .rposition(|r| r.starts_with(tr("How: (", "Как: (")))
        else {
            return;
        };
        let width = (r.width - 2) as usize;
        let mut line = |i: usize, text: &str, ink: Style| {
            if i >= r.height as usize {
                return;
            }
            let y = r.y + i as u16;
            let label = truncate_tail(text, width, t.tier());
            b.set_string(r.x, y, " ".repeat(r.width.into()), ink);
            b.set_string(r.x + 1, y, label, ink);
        };
        let secondary = t.role_fg(Role::Subtext);
        let strong = t.role_fg_bold(Role::Text);
        let iris = t.role_fg(Role::Iris);
        let mut footer = rows[how..].to_vec();
        if !ascii {
            footer[0] = footer[0].replace("(*)", "●").replace("( )", "○");
        }
        if unicode_width::UnicodeWidthStr::width(footer[0].as_str()) > width {
            footer[0] = format!(
                "{} (*) {}   Tab {}",
                tr("How:", "Как:"),
                m.action(self.ru),
                tr("mode", "режим")
            );
        }
        if width < 72
            && let Some(keys) = footer
                .iter_mut()
                .find(|row| row.starts_with("F2 / Ctrl+Enter"))
        {
            *keys = tr(
                "F5 recipient · F6 Pocket · Tab mode · Esc close",
                "F5 адресат · F6 Карман · Tab режим · Esc закрыть",
            )
            .into();
        }
        let start = (r.height as usize).saturating_sub(footer.len() + 1).max(2);
        line(0, &rows[0], strong);
        for (i, row) in rows[1..how].iter().enumerate().take(start - 2) {
            if let Some(text) = row.strip_prefix("> ") {
                let head = m.quote.as_ref().is_some_and(|(source, _)| source == text);
                let mark = match (ascii, head) {
                    (true, _) => ">",
                    (false, true) => "┃ ❝",
                    _ => "┃",
                };
                let mut label = format!("{mark} {text}");
                if head && let Some((_, body)) = &m.quote {
                    label.push_str(&format!(
                        " · {}: {}",
                        tr("lines", "строк"),
                        body.lines().count()
                    ));
                }
                line(
                    i + 1,
                    &label,
                    t.surface_raised().patch(if head {
                        t.role_fg_bold(Role::Iris)
                    } else {
                        secondary
                    }),
                );
            } else {
                line(i + 1, row, t.role_fg(Role::Text));
            }
        }
        line(
            start - 1,
            &(if ascii { "-" } else { "─" }).repeat(width),
            t.role_fg(Role::Muted),
        );
        for (i, row) in footer.iter().enumerate() {
            let ink = if i == 0 {
                strong
            } else if row.starts_with("F2") {
                iris
            } else if row.starts_with('>') || row.contains("F2 ") {
                t.role_fg(Role::Gold)
            } else {
                secondary
            };
            line(start + i, row, ink);
        }
        if drawer > 0 {
            let d = Rect::new(space.right(), area.y, drawer, area.height);
            self.draw_pocket(b, d, t, m.recipient.as_ref());
        }
    }
    fn draw_pocket(&self, b: &mut Buffer, r: Rect, t: &Theme, target: Option<&Target>) {
        let tr = |en: &'static str, ru: &'static str| if self.ru { ru } else { en };
        let width = usize::from(r.width - 4);
        let mut row = |i: u16, text: &str, ink: Style| {
            let y = r.y + i;
            b.set_string(
                r.x,
                y,
                " ".repeat(r.width.into()),
                Style::reset().patch(t.surface_band()).patch(ink),
            );
            b.set_string(r.x + 2, y, truncate_tail(text, width, t.tier()), ink);
        };
        let muted = t.role_fg(Role::Subtext);
        for i in 0..r.height {
            row(i, "", muted);
        }
        row(0, tr("Pocket", "Карман"), t.role_fg_bold(Role::Text));
        row(2, tr("Recent", "Недавние"), muted);
        for (i, f) in self
            .pocket
            .search(None, None, "")
            .take(usize::from(r.height.saturating_sub(5) / 3))
            .enumerate()
        {
            let y = 3 + i as u16 * 3;
            let p = &f.provenance;
            let src = p
                .terminal_title
                .as_deref()
                .or(p.agent_id.as_deref())
                .unwrap_or("-");
            let mins = p.captured_at_ms / 60000;
            let meta = format!("{src} · {:02}:{:02} UTC", mins / 60 % 24, mins % 60);
            let style = if i == 0 {
                t.section_tint(Role::Iris)
            } else {
                t.surface_band()
            };
            row(
                y,
                f.text.lines().next().unwrap_or_default(),
                style.patch(t.role_fg_bold(Role::Text)),
            );
            row(y + 1, &meta, style.patch(muted));
        }
        if let Some(target) = target {
            row(
                r.height - 2,
                &format!("{} {}", tr("To:", "Кому:"), self.title(&target.0)),
                t.role_fg_bold(Role::Iris),
            );
        }
    }
}
