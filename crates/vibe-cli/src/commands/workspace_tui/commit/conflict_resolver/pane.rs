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
        use crate::commands::tree::tui::ui::{
            diff::{DiffKind, LinePainter},
            system::{
                cursor::{CursorState, paint_row_bg},
                style::SystemStyle,
            },
        };
        use ResolverChunkKind::*;
        let edited = self.editor.as_ref().map(CommitMessageBuf::lines_vec);
        let cursor = self.editor.as_ref().map(CommitMessageBuf::cursor_row_col);
        let height = |i: usize, c: &ResolverChunk, len: usize| {
            self.chunk_bases[i]
                .len()
                .max(c.ours.len())
                .max(c.theirs.len())
                .max(len)
                .max(1)
        };
        let selected = self
            .chunks
            .iter()
            .take(self.cursor)
            .enumerate()
            .map(|(i, c)| height(i, c, c.result.len()) + usize::from(c.kind != Common))
            .sum::<usize>()
            + cursor.map_or(0, |(row, _)| row + 1);
        let mut skip = selected.saturating_sub(usize::from(inner.height / 2));
        let mut y = inner.y;
        let mut number = 0;
        let mut changed = 0;
        for (i, c) in self.chunks.iter().enumerate() {
            if y >= inner.bottom() {
                break;
            }
            let active = i == self.cursor;
            let edit = edited.as_ref().filter(|_| active);
            let result = edit.unwrap_or(&c.result);
            let lines: &[String] = match pane {
                0 => &c.ours,
                2 => &c.theirs,
                _ => result,
            };
            let state = self.states[i];
            if c.kind != Common {
                changed += 1;
                if skip > 0 {
                    skip -= 1;
                } else {
                    let label = if pane == 1
                        || (self.last_layout.get() == ResolverLayout::OneColumn
                            && state == Unresolved)
                    {
                        let (mark, status) = resolver_status(state, c.kind, theme, lang);
                        format!(" {mark} {changed} · {status}")
                    } else {
                        format!("  {changed}")
                    };
                    let style = SystemStyle(theme);
                    let (focus, ink) = if !active {
                        (CursorState::None, theme.diff_hunk_header())
                    } else if pane == 1 || self.last_layout.get() == ResolverLayout::OneColumn {
                        (CursorState::Active, style.active())
                    } else {
                        (CursorState::Inactive, style.inactive())
                    };
                    let slot =
                        paint_row_bg(Rect::new(inner.x, y, inner.width, 1), focus, theme, buf);
                    Line::styled(display(&label, theme.tier()).into_owned(), ink).render(slot, buf);
                    y += 1;
                }
            }
            let rows = height(i, c, result.len());
            let start = skip.min(rows);
            skip -= start;
            let first = number;
            number += lines.len();
            let unresolved = c.kind == Conflict && state == Unresolved;
            for row in start..rows {
                if y >= inner.bottom() {
                    break;
                }
                let mut slot = Rect::new(inner.x, y, inner.width, 1);
                y += 1;
                let line = lines.get(row);
                let base = self.chunk_bases[i].get(row);
                let (kind, sign) = match (line, base) {
                    (None, None) if !(pane == 1 && unresolved && row == 0) => continue,
                    _ if pane == 1 && unresolved => (DiffKind::Conflict, "!"),
                    (None, _) => (DiffKind::Removed, "-"),
                    (Some(_), None) => (DiffKind::Added, "+"),
                    (Some(a), Some(b)) if a != b => (DiffKind::Modified, "~"),
                    _ => (DiffKind::Context, " "),
                };
                let mut prefix = sign.to_owned();
                if numbers && line.is_some() {
                    prefix.push_str(&format!("{:>4} ", first + row + 1));
                }
                let mut painter =
                    LinePainter::new(theme, CursorState::None, buf, self.horiz_scroll());
                let width = slot.width.min(prefix.len() as u16);
                painter.gutter(Rect { width, ..slot }, &prefix[..usize::from(width)], kind);
                slot.x += width;
                slot.width -= width;
                let Some(text) = line else {
                    if let Some(old) = base {
                        painter.body(slot, kind, true, old, &[], &[]);
                    }
                    continue;
                };
                if pane == 1 && edit.is_some() {
                    let mut code = clean_text(text);
                    if let Some((_, col)) = cursor.filter(|&(r, _)| r == row) {
                        let at = code.char_indices().nth(col).map_or(code.len(), |(b, _)| b);
                        code.insert(at, '|');
                    }
                    painter.body(slot, kind, false, &code, &[], &[]);
                    continue;
                }
                if pane == 1 && unresolved {
                    let tag = if numbers {
                        lang.tr("base ", "база ")
                    } else {
                        lang.tr(" base ", " база ")
                    };
                    let width = slot.width.min(tag.chars().count() as u16);
                    Line::styled(tag, theme.diff_conflict_sign())
                        .render(Rect { width, ..slot }, painter.buf);
                    slot.x += width;
                    slot.width -= width;
                }
                let highlights = &self.highlights.chunks[i][pane][row];
                painter.body(
                    slot,
                    kind,
                    false,
                    text,
                    &highlights.syntax,
                    &highlights.words,
                );
            }
        }
    }
}
