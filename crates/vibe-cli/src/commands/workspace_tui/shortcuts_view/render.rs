#![deny(unsafe_code)]
use super::*;
use ratatui_core::style::Style;
fn width(s: &str) -> u16 {
    s.chars().count() as u16
}
fn frame(area: Rect, modal: bool) -> Rect {
    if !modal {
        return area;
    }
    let w = (area.width.saturating_mul(88) / 100)
        .clamp(68, 112)
        .min(area.width);
    let h = (area.height.saturating_mul(82) / 100)
        .clamp(18, 30)
        .min(area.height.saturating_sub(2));
    Rect::new(
        area.x + (area.width - w) / 2,
        area.y + (area.height - h) / 2,
        w,
        h,
    )
}
fn put(buf: &mut Buffer, r: Rect, s: &str, style: Style) {
    if !r.is_empty() {
        buf.set_stringn(r.x, r.y, s, r.width as usize, style);
    }
}
use crate::commands::tree::tui::ui::{
    Window,
    modal_frame::ModalAir,
    system::{
        cursor::{CursorState, paint_row_bg},
        empty::EmptyState,
        hint_bar::{HintBar, HintEntry},
        panel::Panel,
        style::SystemStyle,
        table::*,
        wrap,
    },
};
use ratatui_core::text::Line;
impl ShortcutsView {
    pub(in crate::commands::workspace_tui) fn draw(
        &mut self,
        area: Rect,
        buf: &mut Buffer,
        t: &Theme,
        l: UiLang,
    ) {
        let modal = self.host == ShortcutsHost::HelpModal;
        let ascii = t.tier().uses_ascii_frames();
        let f = frame(area, modal);
        self.frame = f;
        self.buttons.clear();
        self.search = Rect::default();
        self.toggle = Rect::default();
        self.probe = Rect::default();
        self.table = Rect::default();
        if f.width < 12 || f.height < 8 {
            return;
        }
        let ink = SystemStyle(t);
        let title = if modal {
            l.tr(
                "Workspace Help / Keyboard Shortcuts",
                "Справка / Сочетания клавиш",
            )
        } else {
            l.tr("Keyboard / Shortcuts", "Клавиатура / Сочетания клавиш")
        };
        let mut title = title.to_owned();
        if self.only_modified {
            title.push_str(if ascii { " | " } else { " · " });
            title.push_str(l.tr("filter: modified", "фильтр: изменённые"));
        }
        let overlay = if modal {
            let inner = Window::paint_popup(
                area,
                buf,
                Line::default(),
                f,
                ink.modal_border(false),
                t,
                true,
            );
            let entries = [
                ("Enter", l.tr("Run", "Выполнить")),
                ("Esc", l.tr("Close", "Закрыть")),
                ("Tab", l.tr("Press keys", "Клавиши")),
                ("F4", l.tr("Edit", "Правка")),
                ("F1", l.tr("Search", "Поиск")),
            ];
            let hints: Vec<_> = entries
                .into_iter()
                .enumerate()
                .filter(|(i, _)| {
                    if self.dialog.is_some() {
                        *i == 1
                    } else {
                        !matches!(*i, 0 | 3) || self.selected().is_some()
                    }
                })
                .map(|(i, (key, label))| HintEntry {
                    key,
                    label,
                    priority: i as u8,
                    is_help: false,
                })
                .collect();
            HintBar::paint(
                Rect::new(area.x, area.bottom() - 1, area.width, 1),
                &hints,
                true,
                t,
                buf,
            );
            ModalAir::for_inner(inner, 12, 0, 42).content_rect(inner)
        } else {
            Panel::paint(f, &title, false, t, buf)
        };
        let x = overlay.x;
        let w = overlay.width;
        let mut y = overlay.y;
        let line = |y| Rect::new(x, y, w, 1);
        if w < 6 || overlay.height < 6 {
            return;
        }
        if modal {
            put(
                buf,
                line(y),
                &format!("{} {title}", if ascii { "*" } else { "◆" }),
                ink.heading(),
            );
            y += 1;
        }
        let toggle = match (self.press, ascii) {
            (true, false) => l.tr("[Search · Tab]", "[Поиск · Tab]"),
            (true, true) => l.tr("[Search | Tab]", "[Поиск | Tab]"),
            (false, true) => l.tr("[Press keys | Tab]", "[Нажать | Tab]"),
            _ => l.tr("[Press keys · Tab]", "[Нажать · Tab]"),
        };
        let search = if ascii {
            l.tr("[Search Everywhere | F1]", "[Поиск везде | F1]")
        } else {
            l.tr("[Search Everywhere · F1]", "[Поиск везде · F1]")
        };
        let mut end = x + w;
        if modal && w > width(search) + width(toggle) + 6 {
            end -= width(search);
            self.search = Rect::new(end, y, width(search), 1);
            put(buf, self.search, search, ink.heading());
            end -= 1;
        }
        if end - x > width(toggle) + 4 {
            end -= width(toggle);
            self.toggle = Rect::new(end, y, width(toggle), 1);
            put(buf, self.toggle, toggle, ink.heading());
            end -= 1;
        }
        let prefix = if self.press {
            l.tr("Keys: ", "Клавиши: ")
        } else {
            l.tr("Find: ", "Поиск: ")
        };
        put(buf, Rect::new(x, y, end - x, 1), prefix, ink.muted());
        let len = (end - x).saturating_sub(width(prefix));
        if len > 0 {
            let start = self
                .query
                .char_indices()
                .rev()
                .nth(len.saturating_sub(1) as usize)
                .map_or(0, |(i, _)| i);
            put(
                buf,
                Rect::new(x + width(prefix), y, len, 1),
                &self.query[start..],
                ink.text(),
            );
        }
        y += 1;
        if let Some(message) = &self.issue_banner {
            let message = if ascii {
                message.replace(" · ", " | ")
            } else {
                message.clone()
            };
            if width(&message) + 2 > w
                && let Some((reason, outcome)) =
                    message.rsplit_once(if ascii { " | " } else { " · " })
            {
                put(buf, line(y), &format!("! {reason}"), ink.heading());
                y += 1;
                put(buf, line(y), &format!("  {outcome}"), ink.heading());
            } else {
                put(buf, line(y), &format!("! {message}"), ink.heading());
            }
            y += 1;
        }
        let mut bottom = overlay.bottom() - 1;
        let footer = |text: &'static str| {
            if ascii {
                std::borrow::Cow::Borrowed(text)
            } else {
                std::borrow::Cow::Owned(text.replace(" | ", " · "))
            }
        };
        if !modal {
            put(
                buf,
                line(bottom),
                l.tr("Saves immediately", "Сохраняется сразу"),
                ink.muted(),
            );
            bottom -= 1;
        }
        if bottom >= y + 6 && w >= 46 {
            bottom -= self.toolbar(Rect::new(x, bottom - 1, w, 2), buf, t, l);
        }
        if modal && f.height >= 24 && self.query.is_empty() {
            if self.screen == Some(Screen::Files) {
                put(buf,line(bottom),&footer(l.tr("Editor: F2 F9 Ctrl+F Ctrl+R Ctrl+G Ctrl+D Alt+Left Alt+E Alt+V | Markdown","Редактор: F2 F9 Ctrl+F Ctrl+R Ctrl+G Ctrl+D Alt+Left Alt+E Alt+V | Markdown")),ink.muted());
                bottom -= 1;
            }
            if self.screen == Some(Screen::Branches) && !ascii {
                put(
                    buf,
                    line(bottom),
                    l.tr(
                        "○ clean · ✎ dirty/shelved · ☁ remote · ! missing",
                        "○ чисто · ✎ изменения · ☁ удалённая · ! отсутствует",
                    ),
                    ink.muted(),
                );
                bottom -= 1;
            }
        }
        if let Some(path) = &self.issue_path {
            let chars: Vec<_> = path.chars().collect();
            for chunk in chars.chunks(w as usize).rev() {
                if bottom <= y + 2 {
                    break;
                }
                put(
                    buf,
                    line(bottom),
                    &chunk.iter().collect::<String>(),
                    ink.heading(),
                );
                bottom -= 1;
            }
        }
        if self.notice && bottom > y + 3 {
            self.probe = Rect::new(x, bottom - 1, w, 2);
            put(
                buf,
                line(bottom - 1),
                l.tr(
                    "Terminal may not send this combination separately",
                    "Терминал может не различать это сочетание",
                ),
                ink.heading(),
            );
            put(
                buf,
                line(bottom),
                l.tr(
                    "[Enter: Terminal Key Probe]",
                    "[Enter: Проверка клавиш терминала]",
                ),
                ink.heading(),
            );
            bottom -= 2;
        } else if bottom > y + 2
            && let Some(e) = self.selected()
        {
            let note = if !modal {
                let sep = if ascii { " | " } else { " · " };
                let status = if e.modified {
                    l.tr("Modified", "Изменено")
                } else {
                    l.tr("Default", "Стандартное")
                };
                let keys = if e.keys.is_empty() {
                    l.tr("Unbound", "Не назначено")
                } else {
                    &e.keys
                };
                let mut note = format!("{status}{sep}{keys}");
                if e.disabled {
                    note.push_str(sep);
                    note.push_str(l.tr("Read-only", "Только чтение"));
                }
                note
            } else if e.modified {
                format!("{}  {}", l.tr("Modified", "Изменено"), e.note)
            } else {
                e.note.clone()
            };
            put(buf, line(bottom), &note, ink.heading());
            bottom -= 1;
            if modal && !e.keys.is_empty() {
                let lines = wrap::wrap_text(&e.keys, w.into());
                for text in lines.iter().rev() {
                    if bottom <= y + 1 {
                        break;
                    }
                    put(buf, line(bottom), text, ink.heading());
                    bottom -= 1;
                }
            }
            put(buf, line(bottom), &e.name, ink.text());
            bottom -= 1;
        }
        if bottom <= y {
            self.draw_dialog(overlay, buf, t, l);
            return;
        }
        let table_h = bottom - y;
        self.table = Rect::new(x, y + 1, w, table_h);
        self.offset = self
            .offset
            .min(self.selected)
            .max((self.selected + 1).saturating_sub(table_h as usize));
        let visible = self.rows.iter().skip(self.offset).take(table_h as usize);
        let keys = l.tr("Keys", "Клавиши");
        let scope = l.tr("Where", "Где");
        let col = |id, title: &str, min, weight, drop_rank| TableCol {
            id,
            title: title.into(),
            min,
            weight,
            drop_rank,
            align: TableAlign::Left,
            truncate: TruncateMode::Tail,
        };
        let mut kw = 8;
        let mut sw = 6;
        for row in visible.clone() {
            if let Row::Item(i) = row {
                let e = &self.entries[*i];
                kw = kw.max(width(&e.keys) + 2 * u16::from(e.modified));
                sw = sw.max(width(&e.scope));
            }
        }
        let budget = w.saturating_sub(30 + u16::from(ascii));
        let kw = kw
            .min(if w < 82 { 15 } else { 26 })
            .min(budget.saturating_sub(6).max(8));
        let sw = sw.min(budget.saturating_sub(kw).max(6));
        let cols = [
            col("action", l.tr("Action", "Действие"), 12, 1, None),
            col("keys", keys, kw, 0, Some(1)),
            col("scope", scope, sw, 0, Some(0)),
        ];
        let geom = TableGeometry::plan(w - u16::from(ascii), &cols);
        paint_table_header(line(y), &geom, &cols, t, buf);
        y += 1;
        if self.rows.is_empty() && !self.notice {
            EmptyState::paint(
                self.table,
                if self.only_modified {
                    l.tr("No modified shortcuts", "Изменённых сочетаний нет")
                } else {
                    l.tr("No matching shortcuts", "Сочетания не найдены")
                },
                None,
                t,
                buf,
            );
        }
        for (n, row) in visible.enumerate() {
            let r = line(y + n as u16);
            match row {
                Row::Heading(i) => put(
                    buf,
                    r,
                    [
                        l.tr("Current screen", "Текущий экран"),
                        l.tr("Everywhere", "Везде"),
                        l.tr("Other", "Остальные"),
                    ][*i],
                    ink.heading(),
                ),
                Row::Item(i) => {
                    let e = &self.entries[*i];
                    let r = if self.selected == self.offset + n {
                        paint_row_bg(r, CursorState::Active, t, buf)
                    } else {
                        buf.set_style(r, if e.disabled { ink.muted() } else { ink.text() });
                        r
                    };
                    let keys = if e.modified {
                        format!("* {}", e.keys)
                    } else {
                        e.keys.clone()
                    };
                    paint_table_row(r, &geom, &cols, &[&e.name, &keys, &e.scope], t, buf);
                }
            }
        }
        self.draw_dialog(overlay, buf, t, l);
    }
}
