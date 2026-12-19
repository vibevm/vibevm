//! Files slot state and cached Finder geometry, without filesystem reads in draw.
#![deny(unsafe_code)]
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
            if !matches!(&slot.root_anchor, SlotRootAnchor::Directory {path} if path == &pane.root)
            {
                slot.enter_node(SlotRootAnchor::Directory {
                    path: pane.root.clone(),
                });
            }
            if !pane.pending
                && pane.listing_rev > 0
                && self
                    .column_cache_rev
                    .get(&pane.root)
                    .is_none_or(|&rev| pane.listing_rev > rev)
            {
                self.column_cache_rev
                    .insert(pane.root.clone(), pane.listing_rev);
                #[cfg(test)]
                {
                    self.column_cache_writes += 1;
                }
                self.column_cache
                    .insert(pane.root.clone(), pane.rows.clone());
            }
        }
    }
    pub(super) fn slot_key(&mut self, k: KeyEvent) -> bool {
        match (k.modifiers, k.code) {
            (mods, K::Char('>' | '<')) if mods == M::ALT || mods == (M::ALT | M::SHIFT) => {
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
            format!(
                "{}: {}",
                self.shortcut("pane"),
                self.lang.tr("switch slot", "сменить слот")
            )
        } else if self.columns_mode && plan.clamped {
            format!(
                "{} {}→{}",
                self.lang.tr("Cols", "Столбцы"),
                plan.requested_columns,
                plan.effective_columns
            )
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

#[cfg(test)]
impl FileManagerWidget {
    pub(super) fn column_cache_writes_for_test(&self) -> usize {
        self.column_cache_writes
    }
    pub(super) fn mark_panes_ready_for_test(&mut self) {
        for p in &mut self.panes {
            p.pending = false;
        }
    }
}
#[test]
fn shared_root_only_publishes_fresh_listings() {
    let root = PathBuf::from("shared");
    let mut f = FileManagerWidget::new(FileManagerMode::DualPane, root.clone(), Some(root.clone()))
        .with_probe_owner(ProbeOwner::FilesLeft, Some(ProbeOwner::FilesRight));
    f.mark_panes_ready_for_test();
    for (owner, name) in [(ProbeOwner::FilesLeft, "a"), (ProbeOwner::FilesRight, "b")] {
        f.apply_probe_updates(owner, Update::Files(vec![(root.join(name), false)], false));
        f.sync_slots();
    }
    f.panes[0].sort = pane::SortKey::Size;
    f.apply_probe_updates(ProbeOwner::FilesLeft, Update::EntryMeta(Default::default()));
    f.sync_slots();
    assert_eq!(f.column_cache[&root][0].0, root.join("b"));
    f.panes[0].enter(root.clone());
    f.mark_panes_ready_for_test();
    assert_eq!(f.panes[0].listing_rev, 0);
    f.sync_slots();
    assert_eq!(f.column_cache[&root][0].0, root.join("b"));
    assert_eq!(f.column_cache_writes, 2);
}
