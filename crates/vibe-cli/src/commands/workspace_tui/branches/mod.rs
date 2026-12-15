specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
mod input;
mod merge_modal;
mod render;
mod snapshot_view;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_merge;

use super::{Screen, Theme, UiLang, repos, return_stack, slot_engine};
use crate::commands::tree::tui::ui::DangerModalState;
pub(crate) use snapshot_view::BranchSnapshotViewer;
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};
use vibe_wt::family::BranchHome;

#[derive(Debug, Clone)]
pub(crate) struct BranchPlaceItem {
    pub id: String,
    pub label: String,
    pub branch: Option<String>,
    #[allow(
        dead_code,
        reason = "Reserved for Wave 4/5 Branches menu and place detail extensions"
    )]
    pub path: PathBuf,
    #[allow(
        dead_code,
        reason = "Reserved for Wave 4/5 Branches menu and place detail extensions"
    )]
    pub is_primary: bool,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum BranchActionOutcome {
    Handled,
    OpenLiveFiles(PathBuf),
    OpenInFilesTab(PathBuf),
    JumpToPlace {
        common_dir: PathBuf,
        path: PathBuf,
    },
    JumpToRepos,
    #[allow(
        dead_code,
        reason = "Reserved for Wave 4/5 Branches menu and place detail extensions"
    )]
    SwitchScreen(Screen),
    RefreshAll,
    Notice(String),
}
pub(crate) enum BranchOverlay {
    Merge(Box<merge_modal::BranchMergeModal>),
    Menu(usize),
    Create {
        from_branch: String,
        name: String,
        error: Option<String>,
    },
    Rename {
        old_name: String,
        new_name: String,
        error: Option<String>,
    },
    SwitchInPlace {
        branch: String,
        places: Vec<BranchPlaceItem>,
        selected: usize,
        error: Option<String>,
    },
    DeleteConfirm {
        branch: String,
        summary: Vec<String>,
        state: DangerModalState,
    },
    UndoConfirm {
        cwd: PathBuf,
        op_id: Option<String>,
        summary: String,
        state: DangerModalState,
    },
    Filter,
    History(usize),
}
pub(crate) struct BranchesState {
    pub(crate) dual: slot_engine::DualSlotState,
    pub(crate) inventory: Option<vibe_wt::BranchTreeInventory>,
    pub(crate) places: Vec<BranchPlaceItem>,
    pub(crate) selected_ref: Option<String>,
    pub(crate) collapsed: HashSet<String>,
    pub(crate) filter: String,
    pub(crate) columns_mode: bool,
    pub(crate) tree_columns: u8,
    pub(crate) snapshot_viewer: Option<BranchSnapshotViewer>,
    pub(crate) overlay: Option<BranchOverlay>,
    pub(crate) repo_root: PathBuf,
    pub(crate) last_error: Option<String>,
}
impl BranchesState {
    pub(crate) fn new(repo_root: PathBuf) -> Self {
        Self {
            dual: slot_engine::DualSlotState::for_branches(PathBuf::new(), String::new()),
            inventory: None,
            places: vec![],
            selected_ref: None,
            collapsed: HashSet::new(),
            filter: String::new(),
            columns_mode: false,
            tree_columns: 2,
            snapshot_viewer: None,
            overlay: None,
            repo_root,
            last_error: None,
        }
    }
    pub(crate) fn refresh_from_repo(&mut self, repo_hint: &Path) -> bool {
        let result = vibe_wt::inspect_branch_tree_inventory(repo_hint, &vibe_wt::WtEnv::empty())
            .and_then(|inv| {
                let doc = vibe_wt::family::overlay_live_inventory(
                    &vibe_wt::family::FamilyStore::new(&inv.common_dir),
                )?;
                Ok((inv, doc))
            });
        let (inv, doc) = match result {
            Ok(value) => value,
            Err(e) => {
                self.last_error = Some(e.to_string());
                return false;
            }
        };
        if self
            .inventory
            .as_ref()
            .is_none_or(|old| old.common_dir != inv.common_dir)
        {
            self.dual = slot_engine::DualSlotState::for_branches(
                inv.common_dir.clone(),
                inv.repo_name.clone(),
            );
            self.snapshot_viewer = None;
            self.selected_ref = None;
            self.collapsed.clear();
        }
        self.places = doc
            .places
            .values()
            .map(|p| BranchPlaceItem {
                id: p.id.clone(),
                label: p.label.clone(),
                branch: p.attachment.attached_branch().map(str::to_owned),
                path: PathBuf::from(&p.path),
                is_primary: p.git_id == "primary",
            })
            .collect();
        self.repo_root = repo_hint.to_path_buf();
        self.inventory = Some(inv);
        if self.selected_node().is_none() {
            self.selected_ref = self.visible_rows().first().and_then(|(i, _, _)| {
                self.inventory
                    .as_ref()?
                    .nodes
                    .get(*i)
                    .map(|n| n.full_ref.clone())
            });
        }
        self.last_error = None;
        true
    }
    pub(crate) fn visible_rows(&self) -> Vec<(usize, usize, String)> {
        let Some(inv) = &self.inventory else {
            return vec![];
        };
        let mut rows = vec![];
        let mut stack: Vec<_> = inv.roots.iter().rev().map(|i| (*i, 0)).collect();
        let filter = self.filter.to_lowercase();
        while let Some((i, depth)) = stack.pop() {
            let n = &inv.nodes[i];
            if n.name.to_lowercase().contains(&filter) {
                rows.push((
                    i,
                    depth,
                    if depth == 0 {
                        String::new()
                    } else {
                        format!("{}└─", "  ".repeat(depth - 1))
                    },
                ));
            }
            if !self.collapsed.contains(&n.full_ref) {
                stack.extend(n.children.iter().rev().map(|i| (*i, depth + 1)));
            }
        }
        rows
    }
    pub(crate) fn selected_node(&self) -> Option<&vibe_wt::BranchTreeNode> {
        self.inventory
            .as_ref()?
            .nodes
            .iter()
            .find(|n| Some(&n.full_ref) == self.selected_ref.as_ref())
    }
    pub(crate) fn active_root_anchor(&self) -> Option<&slot_engine::SlotRootAnchor> {
        self.inventory
            .as_ref()
            .map(|_| self.dual.active_root_anchor())
    }
    pub(crate) fn captures(&self) -> bool {
        self.overlay.is_some()
    }
    fn active_slot_mut(&mut self) -> &mut slot_engine::SlotState {
        if self.dual.focus == 0 {
            &mut self.dual.left
        } else {
            &mut self.dual.right
        }
    }
    fn branch_slot(&self) -> usize {
        usize::from(self.dual.left.kind != slot_engine::SlotKind::Branches)
    }
    fn focus_branch(&mut self) {
        self.dual.focus = self.branch_slot();
    }
    fn root_anchor(&self) -> Option<slot_engine::SlotRootAnchor> {
        self.inventory
            .as_ref()
            .map(|inv| slot_engine::SlotRootAnchor::RepoRoot {
                common_dir: inv.common_dir.clone(),
                repo_name: inv.repo_name.clone(),
            })
    }
    fn node_anchor(&self, n: &vibe_wt::BranchTreeNode) -> Option<slot_engine::SlotRootAnchor> {
        Some(slot_engine::SlotRootAnchor::BranchNode {
            common_dir: self.inventory.as_ref()?.common_dir.clone(),
            full_ref: n.full_ref.clone(),
            name: n.name.clone(),
        })
    }
    pub(crate) fn capture_return_frame(
        &self,
        reason: return_stack::NavReturnReason,
    ) -> return_stack::NavReturnFrame {
        return_stack::NavReturnFrame {
            screen: Screen::Branches,
            reason,
            dual: Some(self.dual.clone()),
            filter: self.filter.clone(),
            columns_mode: self.columns_mode,
            common_dir: self.inventory.as_ref().map(|i| i.common_dir.clone()),
            selected_path: None,
            selected_branch: self.selected_ref.clone(),
            files_left: None,
            files_right: None,
            files_focus: 0,
        }
    }
    pub(crate) fn restore_return_frame(&mut self, frame: &return_stack::NavReturnFrame) {
        if frame.screen != Screen::Branches {
            return;
        }
        if let Some(dual) = &frame.dual {
            self.dual = dual.clone();
        }
        self.tree_columns = self.dual.tree_columns;
        self.filter.clone_from(&frame.filter);
        self.columns_mode = frame.columns_mode;
        self.selected_ref.clone_from(&frame.selected_branch);
    }
}

impl super::WorkspaceApp {
    pub(super) fn branches_key(
        &mut self,
        key: ratatui_crossterm::crossterm::event::KeyEvent,
    ) -> rat_salsa::Control<super::AppEvent> {
        use BranchActionOutcome::*;
        match self.branches.handle_key(key, self.is_selector()) {
            Handled => {}
            OpenLiveFiles(path) | OpenInFilesTab(path) => {
                self.navigate(
                    Screen::Files,
                    super::NavIntent::OpenFiles {
                        left: path,
                        right: None,
                    },
                );
            }
            JumpToPlace { common_dir, path } => {
                self.navigate(
                    Screen::Worktrees,
                    super::NavIntent::FocusWorktree { common_dir, path },
                );
            }
            JumpToRepos => {
                let frame = self
                    .branches
                    .capture_return_frame(return_stack::NavReturnReason::AboveRepoToRepos);
                if self.navigate(Screen::Repos, super::NavIntent::Plain) {
                    self.push_return_frame(frame);
                }
            }
            SwitchScreen(screen) => {
                self.navigate(screen, super::NavIntent::Plain);
            }
            RefreshAll => {
                self.refresh_worktrees(None);
                self.branches.refresh_from_repo(&self.root);
                self.refresh_header_coords();
            }
            Notice(msg) => self.worktree_notice(&msg),
        }
        rat_salsa::Control::Changed
    }
}
