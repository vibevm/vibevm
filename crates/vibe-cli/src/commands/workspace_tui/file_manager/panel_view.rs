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
        use crate::commands::tree::tui::ui::system::{panel::Panel, table::*, wrap};
        let inner = Panel::paint(r, "", focused, t, b);
        let (x, y, w, end) = (
            inner.x.max(r.x + 1),
            r.y,
            inner.width.min(r.width - 2),
            r.bottom() - 1,
        );
        let style = t.panel_title(focused);
        let lang = self.lang;
        if i != self.focus
            && let Some(kind) = self.preview
        {
            let p = &self.panes[self.focus];
            let (title, text) = if kind == 'q' {
                (
                    lang.tr("Quick View", "Быстрый просмотр"),
                    self.quick
                        .as_ref()
                        .filter(|v| p.selected().is_some_and(|r| r.0 == v.0))
                        .map(|v| v.2.clone())
                        .unwrap_or_default(),
                )
            } else {
                (
                    lang.tr("Info", "Сведения"),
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
            b.set_stringn(x, y, title, w as usize, style);
            Paragraph::new(text).render(Rect::new(x, y + 1, w, r.height - 2), b);
            return None;
        }
        let p = &mut self.panes[i];
        let col = |id: &'static str, ru: &'static str, min, drop_rank| {
            let arrow = match (format!("{:?}", p.sort) == id, ascii, p.sort_rev) {
                (false, _, _) => "",
                (_, true, true) => "v",
                (_, true, false) => "^",
                (_, _, true) => "▼",
                _ => "▲",
            };
            TableCol {
                id,
                title: format!("{}{arrow}", lang.tr(id, ru)),
                min,
                weight: u16::from(id == "Name"),
                align: if matches!(id, "Size" | "MTime") {
                    TableAlign::Right
                } else {
                    TableAlign::Left
                },
                truncate: TruncateMode::Tail,
                drop_rank,
            }
        };
        let brief = p.view == Brief && w >= 12;
        let mut columns = vec![col(
            "Name",
            "Имя",
            if p.view == Full { 14 } else { 7 },
            None,
        )];
        if brief {
            columns.push(col("Name", "Имя", 7, None));
        } else {
            columns.extend([
                col("Size", "Размер", 8, Some(3)),
                col("MTime", "Изменён", 16, Some(2)),
            ]);
            if p.view == Long {
                columns.extend([
                    col("Perms", "Права", 10, Some(1)),
                    col("Lnk", "Ссылки", 6, Some(0)),
                ]);
            }
        }
        let has_mini = r.height >= 10;
        let height = (r.height - 3 - u16::from(has_mini)) as usize;
        p.page = height * if brief { 2 } else { 1 };
        let geom = TableGeometry::plan(w, &columns);
        paint_table_header(Rect::new(x, y + 1, w, 1), &geom, &columns, t, b);
        let mut cols = Vec::new();
        let hit = |index| HitTarget::ToggleRow {
            pane: i as u8,
            index,
        };
        for span in geom.columns {
            let name = columns[span.index].id;
            let (left, width) = (x + span.x, span.width);
            let index = match name {
                "Size" => 3,
                "MTime" => 4,
                _ => 2,
            };
            self.hits.push(Rect::new(left, y + 1, width, 1), hit(index));
            cols.push((left, width, name));
        }
        let badge = style;
        let mut label = safe(&p.root.display().to_string());
        if !p.filter.is_empty() {
            label = format!("[{}] {label}", safe(&p.filter));
        }
        if p.panelized {
            label = format!(
                "[{}: {}] {label}",
                lang.tr("Panelized", "Выборка"),
                p.rows.len()
            );
        }
        if w >= 6 {
            for (n, (start, key)) in [(x, "[^]"), (x + w - 3, "[v]")].into_iter().enumerate() {
                b.set_string(start, y, key, style);
                self.hits.push(Rect::new(start, y, 3, 1), hit(n));
            }
            let label = wrap::truncate_head(&label, w.saturating_sub(8).into(), t.tier());
            b.set_stringn(x + 3, y, format!(" {label} "), (w - 6) as usize, badge);
        } else {
            b.set_stringn(x, y, label, w as usize, badge);
        }
        if has_mini {
            let status = if let Some(banner) = &self.owner_banner {
                banner.clone()
            } else if p.up() {
                self.lang.tr("UP-DIR", "НАВЕРХ").into()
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
            let status = wrap::truncate_head(&status, w.into(), t.tier());
            b.set_stringn(x, end - 1, status, w as usize, t.context_muted());
        }
        Some(Columns(cols, height))
    }
}
