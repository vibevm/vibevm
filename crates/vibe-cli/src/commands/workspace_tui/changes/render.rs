specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);

use super::{ChangesMode, ChangesProviderState, descendant, plural_files};
use crate::commands::{tg_i18n::UiLang, tree::tui::theme::Theme, workspace_tui::repos::safe_text};
use ratatui_core::{
    buffer::Buffer,
    layout::{Constraint, Direction, Layout, Rect},
    style::Style,
    text::Line,
    widgets::Widget,
};
use ratatui_widgets::{block::Block, paragraph::Paragraph};
use vibe_wt::git_client::{CheckState, DiffLineKind};

impl ChangesProviderState {
    pub(crate) fn draw(&self, area: Rect, buf: &mut Buffer, theme: &Theme, _lang: UiLang) {
        let title = match &self.mode {
            ChangesMode::CarryOutsideGit {
                source_label,
                target_label,
            } => format!(
                " Carry files outside Git: {} → {} ",
                safe_text(source_label),
                safe_text(target_label)
            ),
            ChangesMode::CommitSelected => self.branch.as_ref().map_or_else(
                || " Commit selected changes ".into(),
                |branch| format!(" Commit selected changes · {} ", safe_text(branch)),
            ),
        };
        let frame = Block::bordered()
            .title(title)
            .style(theme.panel())
            .border_style(theme.border());
        let inner = frame.inner(area);
        frame.render(area, buf);
        let areas = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Min(0),
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Length(1),
            ])
            .split(inner);
        let panes = Layout::default()
            .direction(Direction::Horizontal)
            .constraints(if self.diff_preview.is_some() {
                vec![Constraint::Percentage(50), Constraint::Percentage(50)]
            } else {
                vec![Constraint::Percentage(100)]
            })
            .split(areas[0]);
        self.draw_tree(panes[0], buf, theme);
        if let Some(diff) = &self.diff_preview {
            let block = Block::bordered()
                .title(format!("Diff · {}", safe_text(&diff.rel_path)))
                .border_style(theme.border());
            let content = block.inner(panes[1]);
            block.render(panes[1], buf);
            let mut lines = Vec::new();
            if diff.is_secret_masked {
                lines.push(Line::styled(
                    if diff
                        .rel_path
                        .rsplit('/')
                        .next()
                        .is_some_and(|p| p.starts_with(".env"))
                    {
                        "Hidden: the file name matches .env* · r: reveal"
                    } else {
                        "Hidden: protected secret or key file · r: reveal"
                    },
                    theme.warning(),
                ));
            }
            if diff.is_binary && !diff.is_secret_masked {
                lines.push(Line::styled("Binary file", theme.dim()));
            }
            for hunk in diff.hunks.iter().filter(|_| !diff.is_secret_masked) {
                lines.push(Line::styled(safe_text(&hunk.header), theme.dim()));
                for line in &hunk.lines {
                    let style = match line.kind {
                        DiffLineKind::Added => theme.success(),
                        DiffLineKind::Removed => theme.danger(),
                        DiffLineKind::Masked => theme.warning(),
                        _ => theme.text(),
                    };
                    // Explicit reveal permits credential content, never terminal controls.
                    // Filenames and UI messages still use the credential-safe sanitizer.
                    let content = if self.reveal_secrets {
                        line.text.chars().filter(|c| !c.is_control()).collect()
                    } else {
                        safe_text(&line.text)
                    };
                    lines.push(Line::styled(content, style));
                }
            }
            if diff.truncated && !diff.is_secret_masked {
                lines.push(Line::styled("[preview truncated]", theme.warning()));
            }
            Paragraph::new(lines).render(content, buf);
        }
        text(
            areas[1],
            buf,
            &"─".repeat(usize::from(inner.width)),
            theme.border(),
        );
        let (selected, bytes, left, left_bytes) = self.selected_summary();
        let summary = if let Some(msg) = &self.commit_message {
            format!("Commit message: {}_", safe_text(msg))
        } else {
            match self.mode {
                ChangesMode::CarryOutsideGit { .. } => format!(
                    "carried: {}, {} · left behind: {}, {} (to trash)",
                    plural_files(selected),
                    size(bytes),
                    plural_files(left),
                    size(left_bytes)
                ),
                ChangesMode::CommitSelected => format!(
                    "selected: {}, {} · uncommitted: {}",
                    plural_files(selected),
                    size(bytes),
                    plural_files(left)
                ),
            }
        };
        text(areas[2], buf, &summary, theme.text());
        let notice = self.error.as_deref().map(safe_text).unwrap_or_else(|| {
            if self.filter_active || !self.filter.is_empty() {
                format!(
                    "Filter: {}{}",
                    safe_text(&self.filter),
                    if self.filter_active { "_" } else { "" }
                )
            } else {
                String::new()
            }
        });
        text(areas[3], buf, &notice, theme.warning());
        let buttons = match self.mode {
            ChangesMode::CarryOutsideGit { .. } => format!(
                "[ Carry {} ]   [ All ]   [ None ]   [ Cancel ]",
                if selected == 0 {
                    "none".into()
                } else {
                    plural_files(selected)
                }
            ),
            ChangesMode::CommitSelected if self.commit_message.is_some() => {
                "[ Commit ]   [ Back ]".into()
            }
            ChangesMode::CommitSelected => {
                "[ Next: message ]   [ All ]   [ None ]   [ Cancel ]".into()
            }
        };
        text(areas[4], buf, &buttons, theme.accent());
        text(areas[5], buf, self.hint(), theme.dim());
    }

    fn draw_tree(&self, area: Rect, buf: &mut Buffer, theme: &Theme) {
        let size_w = area.width.min(8);
        // The full-width view reserves room for the complete cache explanation.
        // With a diff, give filenames a larger share of the narrower tree pane.
        let name_w = (area.width / if self.diff_preview.is_some() { 3 } else { 4 })
            .clamp(16, 40)
            .min(area.width.saturating_sub(size_w + 8));
        let status_w = area.width.saturating_sub(name_w + size_w);
        for (x, width, label) in [
            (
                area.x,
                name_w,
                truncate_cells("File", usize::from(name_w.saturating_sub(1))),
            ),
            (
                area.x + name_w,
                status_w,
                truncate_cells("Status", usize::from(status_w.saturating_sub(1))),
            ),
            (area.right() - size_w, size_w, right_aligned("Size", size_w)),
        ] {
            text(
                Rect::new(x, area.y, width, area.height.min(1)),
                buf,
                &label,
                theme.dim(),
            );
        }
        let area = Rect::new(
            area.x,
            area.y.saturating_add(area.height.min(1)),
            area.width,
            area.height.saturating_sub(1),
        );
        let visible = self.visible_rows();
        let cursor = self.cursor.min(visible.len().saturating_sub(1));
        let offset = cursor.saturating_sub(usize::from(area.height).saturating_sub(1));
        for (screen_y, (position, &index)) in visible
            .iter()
            .enumerate()
            .skip(offset)
            .take(usize::from(area.height))
            .enumerate()
        {
            let row = &self.rows[index];
            let selectable = self
                .leaf_paths
                .iter()
                .any(|p| p == &row.rel_path || row.is_dir && descendant(p, &row.rel_path));
            let state = if selectable {
                self.selection
                    .state_for_with_leaves(&row.rel_path, row.is_dir, &self.leaf_paths)
            } else {
                CheckState::Unchecked
            };
            let check = match state {
                CheckState::Checked => "[x]",
                CheckState::Partial => "[-]",
                CheckState::Unchecked => "[ ]",
            };
            let detail = if row.is_cache {
                format!(
                    "{} · build cache · not carried by default · removed with the worktree",
                    plural_files(row.collapsed_file_count.unwrap_or(0))
                )
            } else if row.is_dir {
                let leaves: Vec<_> = self
                    .leaf_paths
                    .iter()
                    .filter(|p| descendant(p, &row.rel_path))
                    .collect();
                let selected = leaves
                    .iter()
                    .filter(|p| self.selection.is_selected(p))
                    .count();
                if selected == 0 {
                    plural_files(leaves.len())
                } else {
                    format!("{selected} of {}", leaves.len())
                }
            } else {
                safe_text(&row.status_tag)
            };
            let marker = if row.is_dir {
                if self.collapsed_dirs.contains(&row.rel_path) {
                    "▸ "
                } else {
                    "▾ "
                }
            } else {
                ""
            };
            let label = format!(
                "{}{} {}{}{}",
                " ".repeat(row.depth.saturating_mul(4)),
                check,
                marker,
                safe_text(&row.name),
                if row.is_dir { "/" } else { "" }
            );
            let style = if row.is_cache {
                theme.dim()
            } else if position == cursor {
                theme.row_selection()
            } else {
                theme.text()
            };
            let label = truncate_cells(&label, usize::from(name_w.saturating_sub(1)));
            let detail = truncate_cells(&detail, usize::from(status_w.saturating_sub(1)));
            let bytes = right_aligned(&size(row.size_bytes), size_w);
            let y = area.y + screen_y as u16;
            text(Rect::new(area.x, y, name_w, 1), buf, &label, style);
            text(
                Rect::new(area.x + name_w, y, status_w, 1),
                buf,
                &detail,
                style,
            );
            text(
                Rect::new(area.right() - size_w, y, size_w, 1),
                buf,
                &bytes,
                style,
            );
        }
    }
}

/// Bound text by terminal cells, keeping combining marks with the retained prefix.
pub(super) fn truncate_cells(value: &str, width: usize) -> String {
    if width == 0 {
        return String::new();
    }
    if Line::raw(value).width() <= width {
        return value.into();
    }
    let mut end = 0;
    for (index, ch) in value.char_indices() {
        let next = index + ch.len_utf8();
        if Line::raw(&value[..next]).width() > width - 1 {
            break;
        }
        end = next;
    }
    format!("{}…", &value[..end])
}

fn right_aligned(value: &str, width: u16) -> String {
    let value = truncate_cells(value, usize::from(width));
    format!("{:>w$}", value, w = usize::from(width))
}

fn text(area: Rect, buf: &mut Buffer, value: &str, style: Style) {
    Paragraph::new(value).style(style).render(area, buf);
}
fn size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 * 1024 {
        format!("{:.1} G", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    } else if bytes >= 1024 * 1024 {
        format!("{:.1} M", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.0} K", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}
