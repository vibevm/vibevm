//! Files slot state and cached Finder geometry, without filesystem reads in draw.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::super::slot_engine::{self, SlotRootAnchor};
use super::*;
use crate::commands::tree::tui::theme::Theme;
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyEvent, KeyModifiers as M};
impl FileManagerWidget {
    pub(in crate::commands::workspace_tui) fn slot_state(&self) -> &slot_engine::DualSlotState {
        &self.slot_state
    }
    pub(in crate::commands::workspace_tui) fn set_owner_banner(&mut self, banner: Option<String>) {
        self.owner_banner = banner;
    }
    pub(super) fn sync_slots(&mut self) {
        self.slot_state.focus = self.focus;
        for (pane, slot) in self
            .panes
            .iter()
            .zip([&mut self.slot_state.left, &mut self.slot_state.right])
        {
            let anchor = SlotRootAnchor::Directory {
                path: pane.root.clone(),
            };
            if slot.root_anchor != anchor {
                slot.enter_node(anchor);
            }
            if !pane.pending {
                self.column_cache
                    .insert(pane.root.clone(), pane.rows.clone());
            }
        }
    }
    pub(super) fn slot_key(&mut self, k: KeyEvent) -> bool {
        match (k.modifiers, k.code) {
            (M::ALT, K::Char('>' | '<')) => {
                self.tree_columns = slot_engine::columns::adjust_tree_columns(
                    self.tree_columns,
                    if k.code == K::Char('>') { 1 } else { -1 },
                );
                self.slot_state.tree_columns = self.tree_columns;
                self.columns_mode = self.tree_columns >= 2;
            }
            (M::ALT, K::Char('y' | 'u')) => {
                let slot = if self.focus == 0 {
                    &mut self.slot_state.left
                } else {
                    &mut self.slot_state.right
                };
                if k.code == K::Char('y') {
                    slot.history_back();
                } else {
                    slot.history_forward();
                }
                if let SlotRootAnchor::Directory { path } = &slot.root_anchor {
                    self.panes[self.focus].enter(path.clone());
                }
            }
            _ => return false,
        }
        true
    }
    pub(super) fn slot_rects(&self, area: Rect) -> Vec<(usize, Rect)> {
        if self.mode == FileManagerMode::SinglePane {
            return vec![(0, area)];
        }
        if area.width < slot_engine::columns::DUAL_SLOT_MIN_WIDTH {
            return vec![(self.focus, area)];
        }
        if self.columns_mode {
            let plan = slot_engine::columns::plan_columns(area, self.tree_columns, 0);
            return vec![
                (self.focus, *plan.left_columns.last().unwrap()),
                (1 - self.focus, plan.right_rect.unwrap()),
            ];
        }
        let half = area.width / 2;
        vec![
            (0, Rect::new(area.x, area.y, half, area.height)),
            (
                1,
                Rect::new(area.x + half, area.y, area.width - half, area.height),
            ),
        ]
    }
    pub(super) fn slot_hint(&self, area: Rect) -> String {
        if self.mode != FileManagerMode::DualPane {
            return String::new();
        }
        let plan = slot_engine::columns::plan_columns(area, self.tree_columns, self.focus);
        if !plan.dual_pane {
            "Tab: switch slot".into()
        } else if self.columns_mode && plan.clamped {
            format!("Cols {}→{}", plan.requested_columns, plan.effective_columns)
        } else {
            String::new()
        }
    }
    pub(super) fn draw_ancestors(&self, area: Rect, buf: &mut Buffer, theme: &Theme) {
        if !self.columns_mode || self.mode != FileManagerMode::DualPane {
            return;
        }
        let plan = slot_engine::columns::plan_columns(area, self.tree_columns, 0);
        let chain: Vec<_> = self
            .active_root()
            .ancestors()
            .map(Path::to_owned)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        let cols = slot_engine::columns::build_sliding_chain(
            &chain,
            |depth| {
                if depth > 0 {
                    self.column_cache
                        .get(&chain[depth - 1])
                        .map(|rows| {
                            rows.iter()
                                .filter(|(_, dir)| *dir)
                                .map(|(p, _)| p.clone())
                                .collect()
                        })
                        .unwrap_or_else(|| vec![chain[depth].clone()])
                } else {
                    vec![chain[depth].clone()]
                }
            },
            plan.effective_columns as usize,
        );
        let marker = if theme.tier().uses_ascii_frames() {
            "|"
        } else {
            "▌"
        };
        for (r, col) in plan.left_columns.iter().zip(cols) {
            for (y, entry) in col.entries.iter().take(r.height as usize).enumerate() {
                let text = format!(
                    "{} {}",
                    if entry.in_chain { marker } else { " " },
                    entry
                        .id
                        .file_name()
                        .unwrap_or(entry.id.as_os_str())
                        .to_string_lossy()
                );
                buf.set_stringn(r.x, r.y + y as u16, text, r.width as usize, theme.text());
            }
        }
    }
}
