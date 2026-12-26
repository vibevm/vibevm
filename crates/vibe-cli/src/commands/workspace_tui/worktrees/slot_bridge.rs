#![deny(unsafe_code)]
//! Provider identity, navigation and refresh are independent of screen geometry.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use ratatui_crossterm::crossterm::event::KeyModifiers as M;
use slot_engine::history::{RepoSlotMemory, SlotViewKind};
use slot_engine::{DualSlotState, SlotKind, SlotRootAnchor as Anchor, SlotState};

impl Default for Worktrees {
    fn default() -> Self {
        Self {
            keys: Default::default(),
            selector_prompt: None,
            selector_create: None,
            dialog: None,
            commit_modal: None,
            subtree_modal: None,
            model: Default::default(),
            selected: None,
            remember: Default::default(),
            launch_path: None,
            focus: None,
            generation: 0,
            collapsed: Default::default(),
            zoom: vec![],
            embedded_target: None,
            files_focus: false,
            layout: Default::default(),
            dual: DualSlotState::for_worktrees(PathBuf::new(), String::new(), PathBuf::new()),
            repo_memory: Default::default(),
            overlay: None,
            preview_cache: None,
            columns_mode: false,
            filter: String::new(),
            sidebar: Default::default(),
        }
    }
}
impl inventory::Node {
    pub(super) fn stable_id(&self) -> String {
        self.key
            .family_id
            .clone()
            .unwrap_or_else(|| self.key.path.display().to_string())
    }
    pub(super) fn display_coordinate(&self) -> String {
        let label = if self.place_label.is_empty() {
            &self.label
        } else {
            &self.place_label
        };
        match self.branch.as_deref() {
            Some(branch) if branch == label => label.clone(),
            Some(branch) => format!("{label} : {branch}"),
            None => format!(
                "{label} : @{}",
                self.head
                    .as_deref()
                    .unwrap_or("?")
                    .chars()
                    .take(7)
                    .collect::<String>()
            ),
        }
    }
    fn anchor(&self, common: PathBuf) -> Anchor {
        Anchor::PlaceNode {
            common_dir: common,
            place_id: self.key.family_id.clone().unwrap_or_default(),
            place_label: self.place_label.clone(),
            branch: self.branch.clone(),
            path: self.key.path.clone(),
        }
    }
}
impl Worktrees {
    pub(in crate::commands::workspace_tui) fn capture_return_frame(
        &self,
        reason: return_stack::NavReturnReason,
    ) -> return_stack::NavReturnFrame {
        return_stack::NavReturnFrame {
            screen: Screen::Worktrees,
            reason,
            dual: Some(self.dual.clone()),
            filter: self.filter.clone(),
            columns_mode: self.columns_mode,
            common_dir: self.model.common.clone(),
            selected_path: self.selected.as_ref().map(|k| k.path.clone()),
            selected_branch: self
                .cursor()
                .and_then(|i| self.model.nodes[i].branch.clone()),
            files_left: None,
            files_right: None,
            files_focus: 0,
        }
    }
    pub(in crate::commands::workspace_tui) fn restore_return_frame(
        &mut self,
        frame: &return_stack::NavReturnFrame,
    ) {
        if let Some(dual) = &frame.dual {
            self.dual = dual.clone();
        }
        self.filter = frame.filter.clone();
        self.columns_mode = frame.columns_mode;
        self.sync_focus();
        self.selected = self
            .model
            .nodes
            .iter()
            .find(|n| Some(&n.key.path) == frame.selected_path.as_ref())
            .map(|n| n.key.clone());
        self.focus = if self.selected.is_none() {
            frame.common_dir.clone().zip(frame.selected_path.clone())
        } else {
            None
        };
    }
    pub(super) fn marked_roots(&self) -> std::collections::BTreeSet<String> {
        slot_engine::marks::deduplicate_subtrees(self.dual.marks.ids(), |id| {
            let node = self.model.nodes.iter().find(|n| n.stable_id() == id)?;
            node.parent.map(|p| self.model.nodes[p].stable_id())
        })
    }
    pub(super) fn slot_at(&self, index: usize) -> &SlotState {
        if index == 0 {
            &self.dual.left
        } else {
            &self.dual.right
        }
    }
    fn slot_at_mut(&mut self, index: usize) -> &mut SlotState {
        if index == 0 {
            &mut self.dual.left
        } else {
            &mut self.dual.right
        }
    }
    pub(super) fn active_slot(&self) -> &SlotState {
        self.slot_at(self.dual.focus)
    }
    pub(super) fn active_slot_mut(&mut self) -> &mut SlotState {
        self.slot_at_mut(self.dual.focus)
    }
    pub(super) fn files_slot_index(&self) -> Option<usize> {
        (0..2).find(|&i| self.slot_at(i).kind == SlotKind::Files)
    }
    pub(super) fn places_slot_index(&self) -> Option<usize> {
        (0..2).find(|&i| self.slot_at(i).kind == SlotKind::Places)
    }
    pub(super) fn is_files_focused(&self) -> bool {
        !self.dual.quick_preview && self.active_slot().kind == SlotKind::Files
    }
    pub(super) fn sync_focus(&mut self) {
        self.files_focus = self.is_files_focused();
    }
    pub(in crate::commands::workspace_tui) fn active_root_anchor(&self) -> &Anchor {
        &self.active_slot().root_anchor
    }
    pub(in crate::commands::workspace_tui) fn slot_state(&self) -> &DualSlotState {
        &self.dual
    }
    pub(super) fn files_anchor(&mut self, path: PathBuf) {
        if let Some(i) = self.files_slot_index() {
            let slot = self.slot_at_mut(i);
            let anchor = Anchor::Directory { path };
            if slot.root_anchor != anchor {
                slot.enter_node(anchor);
            }
        }
    }
    fn repo_anchor(model: &WorktreeModel) -> Anchor {
        let common_dir = model.common.clone().unwrap_or_default();
        let repo_name = common_dir
            .parent()
            .and_then(|p| p.file_name())
            .unwrap_or_default()
            .to_string_lossy()
            .into();
        Anchor::RepoRoot {
            common_dir,
            repo_name,
        }
    }
    pub(super) fn install_slots(&mut self, model: &WorktreeModel, same_repo: bool) {
        if !same_repo {
            if let Some(common) = &self.model.common {
                self.repo_memory.insert(
                    common.to_string_lossy().into(),
                    RepoSlotMemory {
                        view_mode: self.active_slot().view_mode,
                        tree_columns: self.dual.tree_columns,
                        slot_linked: self.dual.link.linked,
                        ..Default::default()
                    },
                );
            }
            let memory = model
                .common
                .as_ref()
                .and_then(|c| self.repo_memory.get(c.to_string_lossy().as_ref()))
                .cloned()
                .unwrap_or_default();
            self.dual.tree_columns = memory.tree_columns;
            self.dual.link.linked = memory.slot_linked;
            self.columns_mode = memory.view_mode == SlotViewKind::Columns;
            if let Some(i) = self.places_slot_index() {
                let slot = self.slot_at_mut(i);
                *slot = SlotState::new(SlotKind::Places, Self::repo_anchor(model));
                slot.view_mode = memory.view_mode;
            }
            self.embedded_target = None;
        } else if let Some(i) = self.places_slot_index() {
            let slot = self.slot_at_mut(i);
            if let Anchor::PlaceNode { place_id, path, .. } = &slot.root_anchor {
                slot.root_anchor = model
                    .nodes
                    .iter()
                    .find(|n| {
                        (!place_id.is_empty() && n.key.family_id.as_ref() == Some(place_id))
                            || n.key.path == *path
                    })
                    .map(|n| n.anchor(model.common.clone().unwrap_or_default()))
                    .unwrap_or_else(|| Self::repo_anchor(model));
            }
        }
        self.sync_focus();
    }
    fn enter_selected(&mut self) {
        if let Some(i) = self.cursor() {
            let anchor = self.model.nodes[i].anchor(self.model.common.clone().unwrap_or_default());
            self.active_slot_mut().enter_node(anchor);
        }
    }
}
impl WorkspaceApp {
    pub(in crate::commands::workspace_tui) fn restore_worktrees_return_frame(
        &mut self,
        frame: &return_stack::NavReturnFrame,
    ) {
        self.worktrees.restore_return_frame(frame);
        self.sync_embedded();
    }
    pub(in crate::commands::workspace_tui) fn slot_key(
        &mut self,
        k: KeyEvent,
    ) -> Option<Control<AppEvent>> {
        if self.worktrees.overlay.is_some() {
            return self.slot_overlay_event(&Event::Key(k));
        }
        if self.worktrees.dialog.is_some()
            || self.worktrees.commit_modal.is_some()
            || self.worktrees.subtree_modal.is_some()
        {
            return self.lifecycle_event(&Event::Key(k));
        }
        if self.embedded_focused() && self.embedded_files.captures() {
            return None;
        }
        if self.is_selector()
            && (matches!(k.code, K::F(4..=6) | K::F(8))
                || k.modifiers == M::SHIFT && k.code == K::Delete
                || k.modifiers == M::CONTROL && k.code == K::Char('z')
                || k.modifiers.is_empty()
                    && matches!(k.code, K::Char('d' | 'в' | 'm' | 'ь' | 'a' | 'ф')))
        {
            return Some(self.inspection_only());
        }
        let w = &mut self.worktrees;
        match (k.modifiers, k.code) {
            (M::NONE, K::Tab) if w.columns_mode => {
                w.dual.toggle_focus();
                w.sync_focus();
            }
            (M::CONTROL, K::Char('u')) => {
                w.dual.swap_slots();
                w.sync_focus();
            }
            (M::CONTROL, K::Char('t')) => {
                w.dual.cycle_slot_kind(w.dual.focus);
                w.sync_focus();
            }
            (mods, K::Char('>' | '<')) if mods == M::ALT || mods == (M::ALT | M::SHIFT) => {
                self.worktree_prefs.tree_columns = slot_engine::columns::adjust_tree_columns(
                    self.worktree_prefs.tree_columns,
                    if k.code == K::Char('>') { 1 } else { -1 },
                );
                w.dual.tree_columns = self.worktree_prefs.tree_columns;
                w.columns_mode = true;
                w.active_slot_mut().view_mode = SlotViewKind::Columns;
            }
            (_, K::F(2) | K::F(9)) => {
                w.overlay = Some(modals::WorktreeOverlay::Menu(0));
            }
            (M::NONE, K::F(3)) => {
                w.dual.link.relink();
                w.embedded_target = None;
                self.worktree_prefs.right_pane_visible = true;
            }
            (M::SHIFT, K::F(3)) => {
                let path = w.selected.as_ref()?.path.clone();
                self.navigate(
                    Screen::Files,
                    NavIntent::OpenFiles {
                        left: path,
                        right: None,
                    },
                );
            }
            _ if w.is_files_focused() => return None,
            (M::NONE, K::F(4)) => {
                if self.is_selector() {
                    return Some(self.inspection_only());
                }
                let path = self.worktrees.selected.as_ref()?.path.clone();
                return Some(self.request_foreground(ForegroundRequest::Agent(path)));
            }
            (M::NONE, K::F(7)) => {
                return Some(self.worktree_command(KeyEvent::new(K::Char('n'), M::NONE)));
            }
            (M::SHIFT, K::F(8) | K::Delete) => {
                if self.is_selector() {
                    return Some(self.inspection_only());
                }
                self.open_purge();
            }
            (M::NONE, K::Char('d' | 'в')) => {
                if self.is_selector() {
                    return Some(self.inspection_only());
                }
                return Some(self.remove_clean_leaf());
            }
            (M::NONE, K::F(5) | K::F(6)) => {
                use super::super::subtree_modal::{SubtreeModalKind, exec::open_modal_for_place};
                if self.is_selector() {
                    return Some(self.inspection_only());
                }
                let n = &self.worktrees.model.nodes[self.worktrees.cursor()?];
                let selector = n
                    .key
                    .family_id
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .unwrap_or_else(|| n.key.path.to_string_lossy().into_owned());
                let kind = if k.code == K::F(5) {
                    SubtreeModalKind::Copy
                } else {
                    SubtreeModalKind::Move
                };
                match open_modal_for_place(&n.key.path, &selector, kind) {
                    Ok(modal) => {
                        self.worktrees.subtree_modal = Some((n.key.path.clone(), selector, modal))
                    }
                    Err(msg) => self.worktree_notice(&msg),
                }
            }
            (M::SHIFT, K::F(6)) => {
                if self.is_selector() {
                    return Some(self.inspection_only());
                }
                let w = &mut self.worktrees;
                let n = &w.model.nodes[w.cursor()?];
                w.overlay = Some(modals::WorktreeOverlay::Relabel(
                    n.key.path.clone(),
                    n.place_label.clone(),
                ));
            }
            (M::NONE, K::Char(' ' | 'i')) => {
                self.refresh_place_preview();
                self.worktree_prefs.right_pane_visible = true;
                if k.code == K::Char('i') {
                    self.worktrees.overlay = Some(modals::WorktreeOverlay::Properties);
                } else {
                    self.worktrees.dual.quick_preview = !self.worktrees.dual.quick_preview;
                    self.worktrees.sync_focus();
                }
            }
            (M::CONTROL, K::Char('z')) => {
                if self.is_selector() {
                    return Some(self.inspection_only());
                }
                self.preview_undo();
            }
            (M::ALT, K::Char('y' | 'u')) => {
                if k.code == K::Char('y') {
                    w.active_slot_mut().history_back();
                } else {
                    w.active_slot_mut().history_forward();
                }
            }
            (M::ALT, K::Char('h')) => w.overlay = Some(modals::WorktreeOverlay::History(0)),
            (M::CONTROL, K::Char('\\')) => w.overlay = Some(modals::WorktreeOverlay::Virtual(0)),
            (M::NONE, K::Char('/')) => w.overlay = Some(modals::WorktreeOverlay::Filter),
            (M::NONE, K::Insert) | (M::SHIFT, K::Up | K::Down) => {
                let n = &w.model.nodes[w.cursor()?];
                w.dual.marks.toggle(
                    n.key
                        .family_id
                        .clone()
                        .unwrap_or_else(|| n.key.path.display().to_string()),
                );
                if k.code != K::Insert {
                    return Some(self.worktree_command(KeyEvent::new(k.code, M::NONE)));
                }
            }
            (M::NONE, K::Char('+' | '-' | '*')) => {
                let ids: Vec<_> = w
                    .model
                    .nodes
                    .iter()
                    .map(|n| {
                        n.key
                            .family_id
                            .clone()
                            .unwrap_or_else(|| n.key.path.display().to_string())
                    })
                    .collect();
                match k.code {
                    K::Char('-') => w.dual.marks.clear(),
                    K::Char('+') => w.dual.marks.extend_range(ids),
                    _ => w.dual.marks.invert(ids.iter().map(String::as_str)),
                }
            }
            (M::ALT, K::Right | K::Left) => {
                let key = w.selected.clone()?;
                if k.code == K::Left {
                    w.collapsed.insert(key);
                } else {
                    w.collapsed.remove(&key);
                }
            }
            (M::NONE, K::Enter)
                if !self.is_selector() && self.worktree_prefs.default_view != View::Treemap =>
            {
                self.worktrees.enter_selected()
            }
            (M::CONTROL, K::PageUp) | (M::NONE, K::Backspace)
                if self.worktree_prefs.default_view != View::Treemap =>
            {
                let w = &mut self.worktrees;
                if matches!(w.active_root_anchor(), Anchor::RepoRoot { .. }) {
                    let frame =
                        w.capture_return_frame(return_stack::NavReturnReason::AboveRepoToRepos);
                    if self.navigate(Screen::Repos, NavIntent::Plain) {
                        self.push_return_frame(frame);
                    }
                } else {
                    let parent = match w.active_root_anchor() {
                        Anchor::PlaceNode { path, .. } => w
                            .model
                            .nodes
                            .iter()
                            .find(|n| n.key.path == *path)
                            .and_then(|n| n.parent),
                        _ => None,
                    };
                    let root = parent
                        .map(|i| {
                            w.model.nodes[i].anchor(w.model.common.clone().unwrap_or_default())
                        })
                        .unwrap_or_else(|| Worktrees::repo_anchor(&w.model));
                    w.active_slot_mut().go_up(root);
                }
            }
            _ => return None,
        }
        Some(Control::Changed)
    }
}
