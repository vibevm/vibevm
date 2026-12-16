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

use super::branch_tree::{
    BranchTreeGroup, BranchTreeItem, BranchTreeModel, BranchTreeRow, draw_rows,
};
use super::{Screen, Theme, UiLang, repos, return_stack, slot_engine};
use crate::commands::tree::tui::ui::DangerModalState;
pub(crate) use snapshot_view::BranchSnapshotViewer;
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};
use vibe_wt::family::BranchHome;
#[derive(Debug, Clone)]
pub(crate) struct BranchTagItem {
    pub name: String,
    pub full_ref: String,
    pub target_oid: String,
    pub annotated: bool,
}
fn load_tags(root: &Path) -> vibe_wt::WtResult<Vec<BranchTagItem>> {
    vibe_wt::git::audit::without_preview_writes(|| {
        let repo = vibe_wt::RepoContext::discover(root)?;
        let out = repo.git(root, &[
            "--no-optional-locks","for-each-ref","--sort=-creatordate",
            "--format=%(refname:short)%09%(refname)%09%(objecttype)%09%(objectname)%09%(*objectname)",
            "refs/tags",
        ])?;
        Ok(String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter_map(|row| {
                let mut fields = row.split("\t");
                let name = fields.next()?.into();
                let full_ref = fields.next()?.into();
                let annotated = fields.next()? == "tag";
                let oid = fields.next()?;
                let target_oid = fields
                    .next()
                    .filter(|s| !s.is_empty())
                    .unwrap_or(oid)
                    .into();
                Some(BranchTagItem {
                    name,
                    full_ref,
                    target_oid,
                    annotated,
                })
            })
            .collect())
    })
}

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
    RefreshAllWithNotice(String),
    Notice(String),
}
pub(crate) enum BranchOverlay {
    Subtree {
        selector: String,
        modal: Box<crate::commands::workspace_tui::subtree_modal::SubtreeModalState>,
    },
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
    pub(crate) tags: Vec<BranchTagItem>,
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
            tags: vec![],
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
        self.tags.clear();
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
        self.tags = load_tags(repo_hint).unwrap_or_default();
        self.move_selection(0);
        self.last_error = None;
        true
    }
    pub(crate) fn visible_rows(&self) -> Vec<(usize, usize, String)> {
        let Some(inv) = &self.inventory else {
            return vec![];
        };
        let filter = self.filter.to_lowercase();
        let mut included = HashSet::new();
        for (i, n) in inv.nodes.iter().enumerate() {
            if n.name.to_lowercase().contains(&filter) {
                let mut ancestor = Some(i);
                while let Some(i) = ancestor {
                    if !included.insert(i) {
                        break;
                    }
                    ancestor = inv.nodes[i].parent_index;
                }
            }
        }
        let mut rows = vec![];
        let mut stack: Vec<_> = inv
            .roots
            .iter()
            .rev()
            .filter(|i| included.contains(i))
            .map(|i| (*i, Vec::<bool>::new()))
            .collect();
        while let Some((i, ancestry)) = stack.pop() {
            let n = &inv.nodes[i];
            let mut prefix = String::new();
            for (depth, last) in ancestry.iter().enumerate() {
                prefix.push_str(if depth + 1 == ancestry.len() {
                    if *last { "└─" } else { "├─" }
                } else if *last {
                    "  "
                } else {
                    "│ "
                });
            }
            rows.push((i, ancestry.len(), prefix));
            if !self.collapsed.contains(&n.full_ref) {
                let children: Vec<_> = n.children.iter().filter(|i| included.contains(i)).collect();
                for (pos, child) in children.iter().enumerate().rev() {
                    let mut path = ancestry.clone();
                    path.push(pos + 1 == children.len());
                    stack.push((**child, path));
                }
            }
        }
        rows
    }
    fn move_selection(&mut self, delta: isize) {
        let (rows, _) = self.list_rows();
        let index = rows
            .iter()
            .position(|row| Some(&row.key) == self.selected_ref.as_ref())
            .unwrap_or_default();
        self.selected_ref = rows
            .get(
                index
                    .saturating_add_signed(delta)
                    .min(rows.len().saturating_sub(1)),
            )
            .map(|row| row.key.clone());
    }
    fn tag_key(&mut self, code: ratatui_crossterm::crossterm::event::KeyCode) -> bool {
        use ratatui_crossterm::crossterm::event::KeyCode as K;
        let group = BranchTreeGroup::Tags.key();
        let header = self.selected_ref.as_ref() == Some(&group);
        if !header
            && !self
                .selected_ref
                .as_deref()
                .is_some_and(|s| s.starts_with("refs/tags/"))
        {
            return false;
        }
        match code {
            K::Left if !header => self.selected_ref = Some(group),
            K::Left => {
                self.collapsed.insert(group);
            }
            K::Right if header => {
                if !self.collapsed.remove(&group) {
                    self.move_selection(1);
                }
            }
            K::Enter if header => {
                if !self.collapsed.remove(&group) {
                    self.collapsed.insert(group);
                }
            }
            K::Right | K::Enter | K::Insert | K::F(3..=8) | K::Char('d' | 'n' | 'M' | 'm') => {}
            _ => return false,
        }
        true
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
            RefreshAllWithNotice(msg) => {
                self.refresh_worktrees(None);
                self.branches.refresh_from_repo(&self.root);
                self.refresh_header_coords();
                self.worktree_notice(&msg);
            }
            Notice(msg) => self.worktree_notice(&msg),
        }
        rat_salsa::Control::Changed
    }
}

fn tree_label(text: String, theme: &Theme) -> String {
    if theme.tier() == crate::commands::tree::tui::theme::Tier::T0 {
        text.replace('├', "|")
            .replace('└', "`")
            .replace('│', "|")
            .replace('─', "-")
    } else {
        text
    }
}

#[cfg(test)]
mod tests_connectors {
    use super::*;
    use ratatui_core::{buffer::Buffer, layout::Rect};
    fn fixture() -> (tempfile::TempDir, BranchesState) {
        let dir = tempfile::tempdir().unwrap();
        for args in [
            vec!["init", "-qb", "main"],
            vec![
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "--allow-empty",
                "-qm",
                "init",
            ],
        ] {
            assert!(
                std::process::Command::new("git")
                    .current_dir(dir.path())
                    .args(args)
                    .output()
                    .unwrap()
                    .status
                    .success()
            );
        }
        for (name, parent) in [
            ("alpha", "main"),
            ("alpha-leaf", "alpha"),
            ("beta", "main"),
            ("beta-leaf", "beta"),
        ] {
            vibe_wt::run_branch_create(
                dir.path(),
                &vibe_wt::WtEnv::empty(),
                name,
                Some(parent),
                None,
                false,
            )
            .unwrap();
        }
        let mut state = BranchesState::new(dir.path().into());
        assert!(state.refresh_from_repo(dir.path()));
        (dir, state)
    }
    fn prefixes(state: &BranchesState) -> Vec<(String, String)> {
        state
            .visible_rows()
            .into_iter()
            .map(|(i, _, prefix)| {
                (
                    state.inventory.as_ref().unwrap().nodes[i].name.clone(),
                    prefix,
                )
            })
            .collect()
    }
    #[test]
    fn sibling_connectors_survive_filter_and_collapse() {
        let (_dir, mut state) = fixture();
        let rows = prefixes(&state);
        for (name, prefix) in [
            ("alpha", "├─"),
            ("alpha-leaf", "│ └─"),
            ("beta", "└─"),
            ("beta-leaf", "  └─"),
        ] {
            assert!(rows.contains(&(name.into(), prefix.into())), "{rows:?}");
        }
        state.collapsed.insert("refs/heads/alpha".into());
        assert!(!prefixes(&state).iter().any(|(n, _)| n == "alpha-leaf"));
        assert!(prefixes(&state).contains(&("alpha".into(), "├─".into())));
        state.filter = "beta-leaf".into();
        assert_eq!(
            prefixes(&state),
            vec![
                ("main".into(), "".into()),
                ("beta".into(), "└─".into()),
                ("beta-leaf".into(), "  └─".into())
            ]
        );
    }
    #[test]
    fn long_branch_keeps_delta_and_narrow_buffers_are_safe() {
        let (_dir, mut state) = fixture();
        let n = state
            .inventory
            .as_mut()
            .unwrap()
            .nodes
            .iter_mut()
            .find(|n| n.name == "alpha")
            .unwrap();
        n.name = "feat/billing-ui-with-a-very-long-name".into();
        n.ahead_of_target = 1;
        let theme = Theme::default();
        for width in [0, 1, 8, 24, 58, 120, 180] {
            let area = Rect::new(0, 0, width, 24);
            let mut buf = Buffer::empty(area);
            state.draw(area, &mut buf, &theme, UiLang::En);
            let view: String = (0..24)
                .map(|y| (0..width).map(|x| buf[(x, y)].symbol()).collect::<String>() + "\n")
                .collect();
            if width >= 58 {
                assert!(view.contains("[+1/-0]"), "{view}");
            }
        }
        let ascii = Theme::new(
            crate::commands::tree::tui::theme::PaletteName::RosePine,
            crate::commands::tree::tui::theme::Tier::T0,
        );
        assert_eq!(tree_label("│ ├─x └─y".into(), &ascii), "| |-x `-y");
    }
}
