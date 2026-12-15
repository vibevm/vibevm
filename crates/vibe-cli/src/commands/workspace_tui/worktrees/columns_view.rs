//! Finder columns consume only the installed inventory and cached preview.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use slot_engine::columns::{build_sliding_chain, plan_columns};
impl WorkspaceApp {
    pub(super) fn draw_worktree_columns(&mut self, area: Rect, buf: &mut Buffer) {
        if area.is_empty() {
            return;
        }
        let w = &mut self.worktrees;
        let swapped = w.places_slot_index() == Some(1);
        let content = Rect::new(
            area.x,
            area.y + 1,
            area.width,
            area.height.saturating_sub(1),
        );
        let mut plan = plan_columns(
            content,
            self.worktree_prefs.tree_columns,
            w.dual.focus ^ usize::from(swapped),
        );
        if swapped {
            for r in plan
                .left_columns
                .iter_mut()
                .chain(plan.right_rect.iter_mut())
            {
                r.x = content.x + content.right() - r.right();
            }
        }
        let mut chain = Vec::new();
        let mut next = w.cursor();
        while let Some(i) = next {
            chain.push(i);
            next = w.model.nodes[i].parent;
        }
        chain.reverse();
        let ascii = self.theme.tier().uses_ascii_frames();
        let hidden = chain.len() > plan.effective_columns as usize;
        let overflow = if hidden {
            if ascii { "< " } else { "‹ " }
        } else {
            ""
        };
        let crumb = chain
            .iter()
            .map(|&i| w.model.nodes[i].display_coordinate())
            .collect::<Vec<_>>()
            .join(if ascii { " > " } else { " ▸ " });
        let label = if !plan.dual_pane {
            "Columns · Tab: switch slot".into()
        } else {
            format!("Columns · {overflow}{crumb}")
        };
        let mut suffix = if plan.dual_pane && plan.clamped {
            format!(
                " · Cols {}→{}",
                plan.requested_columns, plan.effective_columns
            )
        } else {
            String::new()
        };
        if !w.dual.marks.ids().is_empty() {
            suffix.push_str(&format!(" · {} marked roots", w.marked_roots().len()));
        }
        let reserved = ratatui_core::text::Line::raw(&suffix)
            .width()
            .min(area.width as usize);
        buf.set_style(
            Rect::new(area.x, area.y, area.width, 1),
            self.theme.status_bar(),
        );
        let (end, _) = buf.set_stringn(
            area.x,
            area.y,
            label,
            area.width as usize - reserved,
            self.theme.status_bar(),
        );
        buf.set_stringn(end, area.y, suffix, reserved, self.theme.status_bar());
        let mut layout = Layout {
            view: View::List,
            ..Default::default()
        };
        layout.files_rect = plan.right_rect.unwrap_or_default();
        layout.right = layout.files_rect;
        if let (Some(first), Some(last)) = (plan.left_columns.first(), plan.left_columns.last()) {
            layout.places_rect = Rect::new(
                first.x.min(last.x),
                content.y,
                plan.left_columns.iter().map(|r| r.width).sum(),
                content.height,
            );
        }
        layout.area = layout.places_rect;
        let columns = build_sliding_chain(
            &chain,
            |depth| {
                let candidates = if depth == 0 {
                    &w.model.roots
                } else {
                    &w.model.nodes[chain[depth - 1]].children
                };
                candidates
                    .iter()
                    .copied()
                    .filter(|&i| {
                        let name = w.model.nodes[i].display_coordinate().to_lowercase();
                        let mut chars = name.chars();
                        w.filter
                            .to_lowercase()
                            .chars()
                            .all(|c| chars.by_ref().any(|v| v == c))
                    })
                    .collect()
            },
            plan.effective_columns as usize,
        );
        for (column, (r, col)) in plan.left_columns.iter().zip(columns).enumerate() {
            for y in r.y..r.bottom() {
                if r.width > 0 {
                    buf.set_string(
                        r.right() - 1,
                        y,
                        if ascii { "|" } else { "│" },
                        self.theme.dim(),
                    );
                }
            }
            let selected = col.entries.iter().position(|e| e.in_chain).unwrap_or(0);
            let start = selected.saturating_sub(r.height.saturating_sub(1) as usize);
            for (row, entry) in col
                .entries
                .iter()
                .skip(start)
                .take(r.height as usize)
                .enumerate()
            {
                let n = &w.model.nodes[entry.id];
                let id = n
                    .key
                    .family_id
                    .clone()
                    .unwrap_or_else(|| n.key.path.display().to_string());
                let text = format!(
                    "{}{}{}{} {}",
                    if hidden && column == 0 && row == 0 {
                        if ascii { "<" } else { "‹" }
                    } else {
                        ""
                    },
                    if entry.in_chain {
                        if ascii { "|" } else { "▌" }
                    } else {
                        " "
                    },
                    if w.dual.marks.ids().contains(&id) {
                        "*"
                    } else {
                        " "
                    },
                    n.display_coordinate(),
                    if n.children.is_empty() {
                        ""
                    } else if ascii {
                        ">"
                    } else {
                        "▸"
                    }
                );
                let tile = Rect::new(r.x, r.y + row as u16, r.width.saturating_sub(1), 1);
                let style = if Some(entry.id) == w.cursor() && !w.files_focus {
                    self.theme.selection()
                } else {
                    self.theme.text()
                };
                buf.set_stringn(tile.x, tile.y, text, tile.width as usize, style);
                layout.order.push(entry.id);
                layout.tiles.push(Tile {
                    id: entry.id,
                    rect: tile,
                    prefix: String::new(),
                    token: ColorToken {
                        slot: n.slot,
                        step: 0,
                    },
                });
            }
        }
        w.layout = layout;
        let right = w.layout.files_rect;
        if !right.is_empty() {
            if w.dual.quick_preview {
                if let Some(p) = &w.preview_cache {
                    p.draw_quick(right, buf, &self.theme, self.lang);
                }
            } else {
                self.embedded_files.set_host_focused(w.is_files_focused());
                self.embedded_files.draw(
                    right,
                    buf,
                    &self.theme,
                    &self.color_policy,
                    &self.dir_cache,
                    self.lang,
                );
            }
        }
    }
}
