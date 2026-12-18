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
        .min(area.height);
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
fn cells(buf: &mut Buffer, r: Rect, values: [&str; 3], cols: [u16; 3], style: Style, ascii: bool) {
    let mut x = r.x;
    for (s, w) in values.into_iter().zip(cols) {
        let span = Rect::new(x, r.y, w, 1);
        if width(s) > w && w > 3 {
            let dots = if ascii { "..." } else { "…" };
            put(buf, span, s, style);
            put(
                buf,
                Rect::new(x + w - width(dots), r.y, width(dots), 1),
                dots,
                style,
            );
        } else {
            put(buf, span, s, style);
        }
        x += w + 1;
    }
}
pub(super) fn paint_frame(f: Rect, buf: &mut Buffer, t: &Theme) {
    let ascii = t.tier().uses_ascii_frames();
    let border = if ascii {
        ['+', '+', '+', '+', '-', '|']
    } else {
        ['╭', '╮', '╰', '╯', '─', '│']
    };
    for y in f.y..f.bottom() {
        for x in f.x..f.right() {
            let c = match (x - f.x, y - f.y) {
                (0, 0) => border[0],
                (0, j) if j == f.height - 1 => border[2],
                (i, 0) if i == f.width - 1 => border[1],
                (i, j) if i == f.width - 1 && j == f.height - 1 => border[3],
                (_, j) if j == 0 || j == f.height - 1 => border[4],
                (i, _) if i == 0 || i == f.width - 1 => border[5],
                _ => ' ',
            };
            let cell = &mut buf[(x, y)];
            cell.reset();
            cell.set_char(c).set_style(t.panel());
        }
    }
}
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
        paint_frame(f, buf, t);
        let pad = if modal && f.width >= 90 { 3 } else { 1 };
        let x = f.x + pad;
        let w = f.width - 2 * pad;
        let line = |y| Rect::new(x, y, w, 1);
        let mut y = f.y + if pad == 3 { 2 } else { 1 };
        let title = if modal {
            l.tr(
                "Workspace Help / Keyboard Shortcuts",
                "Справка / Сочетания клавиш",
            )
        } else {
            l.tr("Keyboard / Shortcuts", "Клавиатура / Сочетания клавиш")
        };
        put(buf, line(y), if ascii { "*" } else { "◆" }, t.accent());
        let mut title = title.to_owned();
        if self.only_modified {
            title.push_str(if ascii { " | " } else { " · " });
            title.push_str(l.tr("filter: modified", "фильтр: изменённые"));
        }
        put(buf, Rect::new(x + 2, y, w - 2, 1), &title, t.accent());
        y += 1;
        let overlay = Rect::new(x, y, w, f.bottom() - y - 1);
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
            put(buf, self.search, search, t.accent());
            end -= 1;
        }
        if end - x > width(toggle) + 4 {
            end -= width(toggle);
            self.toggle = Rect::new(end, y, width(toggle), 1);
            put(buf, self.toggle, toggle, t.accent());
            end -= 1;
        }
        let prefix = if self.press {
            l.tr("Keys: ", "Клавиши: ")
        } else {
            l.tr("Find: ", "Поиск: ")
        };
        put(buf, Rect::new(x, y, end - x, 1), prefix, t.dim());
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
                t.selection(),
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
                put(buf, line(y), &format!("! {reason}"), t.accent());
                y += 1;
                put(buf, line(y), &format!("  {outcome}"), t.accent());
            } else {
                put(buf, line(y), &format!("! {message}"), t.accent());
            }
            y += 1;
        }
        let mut bottom = f.bottom() - 2;
        let hint = if modal {
            l.tr(
                "Enter Run | F4 Edit | Tab Press keys | F1 Search | Esc Close",
                "Enter Выполнить | F4 Правка | Tab Клавиши | F1 Поиск | Esc Закрыть",
            )
        } else {
            l.tr(
                "Enter Edit | Saves immediately | Esc Back",
                "Enter Правка | Сохраняется сразу | Esc Назад",
            )
        };
        let footer = |text: &'static str| {
            if ascii {
                std::borrow::Cow::Borrowed(text)
            } else {
                std::borrow::Cow::Owned(text.replace(" | ", " · "))
            }
        };
        put(buf, line(bottom), &footer(hint), t.dim());
        bottom -= 1;
        if bottom >= y + 6 && w >= 46 {
            bottom -= self.toolbar(Rect::new(x, bottom - 1, w, 2), buf, t, l);
        }
        if modal && f.height >= 24 && self.query.is_empty() {
            if self.screen == Some(Screen::Files) {
                put(buf,line(bottom),&footer(l.tr("Editor: F2 F9 Ctrl+F Ctrl+R Ctrl+G Ctrl+D Alt+Left Alt+E Alt+V | Markdown","Редактор: F2 F9 Ctrl+F Ctrl+R Ctrl+G Ctrl+D Alt+Left Alt+E Alt+V | Markdown")),t.dim());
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
                    t.dim(),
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
                    t.accent(),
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
                t.accent(),
            );
            put(
                buf,
                line(bottom),
                l.tr(
                    "[Enter: Terminal Key Probe]",
                    "[Enter: Проверка клавиш терминала]",
                ),
                t.accent(),
            );
            bottom -= 2;
        } else if let Some(e) = self.selected() {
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
            put(buf, line(bottom), &note, t.accent());
            bottom -= 1;
            put(buf, line(bottom), &e.name, t.panel());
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
        let mut kw = width(keys).max(8);
        let mut sw = width(scope).max(6);
        for row in visible.clone() {
            if let Row::Item(i) = row {
                let e = &self.entries[*i];
                kw = kw.max(width(&e.keys) + if e.modified { 2 } else { 0 });
                sw = sw.max(width(&e.scope));
            }
        }
        // Reserve 26 cells for actions and two separators when both side columns fit.
        let budget = w.saturating_sub(28).max(16).min(w - 2);
        let keys_cap = if w < 82 { 15 } else { 18 };
        let where_cap = if w < 72 {
            16.min(budget / 2)
        } else {
            budget - keys_cap
        };
        sw = sw.min(where_cap);
        kw = kw.min(keys_cap).min(budget - sw);
        let cols = [w.saturating_sub(kw + sw + 2), kw, sw];
        cells(
            buf,
            line(y),
            [l.tr("Action", "Действие"), keys, scope],
            cols,
            t.accent(),
            ascii,
        );
        y += 1;
        if self.rows.is_empty() && !self.notice {
            put(
                buf,
                line(y),
                if self.only_modified {
                    l.tr("No modified shortcuts", "Изменённых сочетаний нет")
                } else {
                    l.tr("No matching shortcuts", "Сочетания не найдены")
                },
                t.dim(),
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
                    t.accent(),
                ),
                Row::Item(i) => {
                    let e = &self.entries[*i];
                    let style = if self.selected == self.offset + n {
                        t.row_selection()
                    } else if e.disabled {
                        t.dim()
                    } else {
                        t.panel()
                    };
                    buf.set_style(r, style);
                    let keys = if e.modified {
                        format!("* {}", e.keys)
                    } else {
                        e.keys.clone()
                    };
                    cells(buf, r, [&e.name, &keys, &e.scope], cols, style, ascii);
                }
            }
        }
        self.draw_dialog(overlay, buf, t, l);
    }
}
