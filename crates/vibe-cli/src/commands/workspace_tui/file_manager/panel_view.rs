#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
use super::{pane::PaneViewMode::*, render::safe, *};
use crate::commands::tree::tui::{theme::Theme, ui::hit_map::HitTarget};
use ratatui_core::{buffer::Buffer, layout::Rect, widgets::Widget};
use ratatui_widgets::paragraph::Paragraph;
pub(super) struct Columns(pub Vec<(u16, u16, &'static str)>, pub usize);
impl FileManagerWidget {
    pub(super) fn frame(
        &mut self,
        i: usize,
        r: Rect,
        b: &mut Buffer,
        t: &Theme,
    ) -> Option<Columns> {
        if r.width < 5 || r.height < 4 {
            return None;
        }
        let focused = self.host_focused && self.focus == i;
        let ascii = t.tier().uses_ascii_frames();
        let [tl, tr, bl, br, h, v, join, bottom, line] = if ascii {
            ["+", "+", "+", "+", "-", "|", "+", "+", "|"]
        } else if focused {
            ["╔", "╗", "╚", "╝", "═", "║", "┴", "╧", "│"]
        } else {
            ["┌", "┐", "└", "┘", "─", "│", "┴", "┴", "│"]
        };
        let (x, y, w, end) = (r.x + 1, r.y, r.width - 2, r.bottom() - 1);
        let style = if focused { t.accent() } else { t.border() };
        let rule = h.repeat(w as usize);
        b.set_string(r.x, y, format!("{tl}{rule}{tr}"), style);
        b.set_string(r.x, end, format!("{bl}{rule}{br}"), style);
        for row in y + 1..end {
            b.set_string(r.x, row, v, style);
            b.set_string(x + w, row, v, style);
        }
        if i != self.focus
            && let Some(kind) = self.preview
        {
            let p = &self.panes[self.focus];
            let (title, text) = if kind == 'q' {
                (
                    "Quick View",
                    self.quick
                        .as_ref()
                        .filter(|v| p.selected().is_some_and(|r| r.0 == v.0))
                        .map(|v| v.2.clone())
                        .unwrap_or_default(),
                )
            } else {
                (
                    "Info",
                    p.selected()
                        .map(|(path, _)| {
                            format!(
                                "{}\n{:#?}",
                                safe(&path.display().to_string()),
                                p.meta.get(path)
                            )
                        })
                        .unwrap_or_default(),
                )
            };
            b.set_stringn(x, y, title, w as usize, t.title());
            Paragraph::new(text).render(Rect::new(x, y + 1, w, r.height - 2), b);
            return None;
        }
        let p = &mut self.panes[i];
        let columns = match p.view {
            Long if w >= 46 => vec![
                ("Perms", 10),
                ("Lnk", 3),
                ("Size", 7),
                ("MTime", 16),
                ("Name", w - 40),
            ],
            Brief if w >= 12 => vec![("Name", w / 2), ("Name", w - w / 2 - 1)],
            _ if w >= 38 => vec![("Name", w - 26), ("Size", 8), ("MTime", 16)],
            _ if w >= 17 => vec![("Name", w - 9), ("Size", 8)],
            _ => vec![("Name", w)],
        };
        let has_mini = r.height >= 10;
        let height = (r.height - 3 - 2 * u16::from(has_mini)) as usize;
        let divider = end - 2 * u16::from(has_mini);
        if has_mini {
            let (l, dash, r) = if ascii {
                ("+", "-", "+")
            } else if focused {
                ("╟", "─", "╢")
            } else {
                ("├", "─", "┤")
            };
            b.set_string(
                x - 1,
                divider,
                format!("{l}{}{r}", dash.repeat(w as usize)),
                style,
            );
        }
        p.page = height * if p.view == Brief && w >= 12 { 2 } else { 1 };
        let mut cols = Vec::new();
        let mut left = x;
        let hit = |index| HitTarget::ToggleRow {
            pane: i as u8,
            index,
        };
        for (name, width) in columns {
            if left > x {
                b.set_string(
                    left - 1,
                    divider,
                    if has_mini { join } else { bottom },
                    style,
                );
                for row in y + 1..divider {
                    b.set_string(left - 1, row, line, style);
                }
            }
            let arrow = match (format!("{:?}", p.sort) == name, ascii, p.sort_rev) {
                (false, _, _) => "",
                (_, true, true) => "v",
                (_, true, false) => "^",
                (_, _, true) => "▼",
                _ => "▲",
            };
            b.set_stringn(
                left,
                y + 1,
                format!("{name}{arrow}"),
                width as usize,
                t.header(),
            );
            let index = match name {
                "Size" => 3,
                "MTime" => 4,
                _ => 2,
            };
            self.hits.push(Rect::new(left, y + 1, width, 1), hit(index));
            cols.push((left, width, name));
            left += width + 1;
        }
        let badge = if focused { t.selection() } else { t.dim() };
        let mut label = safe(&p.root.display().to_string());
        if !p.filter.is_empty() {
            label = format!("[{}] {label}", safe(&p.filter));
        }
        if p.panelized {
            label = format!("[Panelized: {}] {label}", p.rows.len());
        }
        if w >= 6 {
            for (n, (start, key)) in [(x, "[^]"), (x + w - 3, "[v]")].into_iter().enumerate() {
                b.set_string(start, y, key, style);
                self.hits.push(Rect::new(start, y, 3, 1), hit(n));
            }
            b.set_stringn(x + 3, y, format!(" {label} "), (w - 6) as usize, badge);
        } else {
            b.set_stringn(x, y, label, w as usize, badge);
        }
        if has_mini {
            let status = if p.up() {
                self.lang.tr("UP-DIR", "Вверх").into()
            } else if !p.marks.is_empty() {
                match self.lang {
                    UiLang::Ru => format!("Отмечено: {}", p.marks.len()),
                    _ => format!("{} marked", p.marks.len()),
                }
            } else {
                p.selected()
                    .map(|(path, _)| {
                        let target = p
                            .meta
                            .get(path)
                            .and_then(|m| m.symlink_target.as_ref())
                            .unwrap_or(path);
                        safe(&target.display().to_string())
                    })
                    .unwrap_or_default()
            };
            b.set_stringn(x, end - 1, status, w as usize, t.dim());
        }
        Some(Columns(cols, height))
    }
}
