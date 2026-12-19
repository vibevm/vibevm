#![deny(unsafe_code)]
use super::*;
impl ConflictResolverModal {
    pub(super) fn draw_pane(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        lang: UiLang,
        pane: usize,
        numbers: bool,
    ) {
        let title = match pane {
            0 => format!(
                "{} · {}",
                lang.tr("Ours", "Наше"),
                clean_text(&self.ours_label)
            ),
            2 => format!(
                "{} · {}",
                lang.tr("Theirs", "Их"),
                clean_text(&self.theirs_label)
            ),
            _ => lang.tr("Result", "Результат").into(),
        };
        use crate::commands::tree::tui::ui::system::panel::PanelSpec;
        let inner = Panel::paint_spec(
            area,
            PanelSpec {
                title: &title,
                focused: pane == 1 || self.last_layout.get() == ResolverLayout::OneColumn,
                min_content_width: area.width.saturating_sub(2),
            },
            theme,
            buf,
        )
        .inner;
        let mut selected_header = None;
        let mut lines = vec![];
        let mut number = 0;
        let mut selected_row = 0;
        let mut changed = 0;
        for (i, c) in self.chunks.iter().enumerate() {
            let selected = i == self.cursor;
            let editor = self.editor.as_ref().filter(|_| selected);
            let edited = editor.map(CommitMessageBuf::lines_vec);
            let result = edited.as_ref().unwrap_or(&c.result);
            let cursor = editor.map(CommitMessageBuf::cursor_row_col);
            let text = match pane {
                0 => &c.ours,
                2 => &c.theirs,
                _ => result,
            };
            let state = self.states[i];
            let common = c.kind == ResolverChunkKind::Common;
            let base = !common && state == Unresolved && editor.is_none();
            let style = match (common, pane, state) {
                (true, _, _) => theme.text(),
                (_, 0, _) => theme.text(),
                (_, 2, _) => theme.warning(),
                (_, _, Unresolved) => theme.danger(),
                (_, _, AutoMerged) => theme.text(),
                _ => theme.success(),
            };
            if !common {
                changed += 1;
                if selected {
                    selected_row = lines.len();
                }
                let pointer = " ";
                if selected {
                    selected_header = Some(lines.len());
                }
                let label = if pane == 1
                    || (self.last_layout.get() == ResolverLayout::OneColumn && state == Unresolved)
                {
                    let status = resolver_status(state, c.kind, theme, lang);
                    format!("{pointer}{} {changed} · {}", status.0, status.1)
                } else {
                    format!("{pointer} {changed}")
                };
                lines.push(Line::styled(
                    display(&label, theme.tier()).into_owned(),
                    style,
                ));
            }
            if let Some((row, _)) = cursor {
                selected_row = lines.len() + row;
            }
            let height = c.ours.len().max(c.theirs.len()).max(result.len());
            for row in 0..height {
                let Some(s) = text.get(row) else {
                    lines.push(Line::default());
                    continue;
                };
                number += 1;
                let mut s = clean_text(s);
                if pane == 1 {
                    if let Some((_, col)) = cursor.filter(|&(r, _)| r == row) {
                        let at = s.char_indices().nth(col).map_or(s.len(), |(b, _)| b);
                        s.insert(at, '|');
                    }
                }
                let code: String = s.chars().skip(self.horiz_scroll()).collect();
                let prefix = if numbers {
                    format!("{number:>4} ")
                } else {
                    String::new()
                };
                let tag = if pane == 1 && base {
                    lang.tr("base ", "база ")
                } else {
                    ""
                };
                lines.push(Line::styled(
                    ellipsis(&format!("{prefix}{tag}{code}"), inner.width, theme),
                    style,
                ));
            }
        }
        let scroll = selected_row.saturating_sub((inner.height / 2) as usize);
        use crate::commands::tree::tui::ui::system::{
            cursor::{CursorState, paint_row_bg},
            style::SystemStyle,
        };
        for (y, (i, line)) in lines
            .into_iter()
            .enumerate()
            .skip(scroll)
            .take(inner.height as usize)
            .enumerate()
        {
            let r = Rect::new(inner.x, inner.y + y as u16, inner.width, 1);
            if Some(i) == selected_header {
                let active = pane == 1 || self.last_layout.get() == ResolverLayout::OneColumn;
                let r = paint_row_bg(
                    r,
                    if active {
                        CursorState::Active
                    } else {
                        CursorState::Inactive
                    },
                    theme,
                    buf,
                );
                line.style(if active {
                    SystemStyle(theme).active()
                } else {
                    SystemStyle(theme).inactive()
                })
                .render(r, buf);
            } else {
                line.render(r, buf);
            }
        }
    }
}
