#![deny(unsafe_code)]
//! Inventory state is keyed by checkout identity; rectangles belong to one draw only.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-WORKTREES");
use super::*;
use crate::commands::tree::tui::settings::ui_prefs::{
    self, TreemapMetric, WorktreeViewMode as View,
};
use dir_prober::{Listing, ProbeOwner, Update};
use inventory::{SelectionKey, WorktreeModel};
use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyEvent, KeyModifiers};
use std::collections::{HashMap, HashSet};
use worktree_identity::ColorToken;
mod accent;
mod actions;
mod columns_view;
mod dialogs;
mod executor;
pub(super) mod merge_modal;
mod modal_ui;
mod modals;
mod preview;
mod recovery;
mod slot_bridge;
#[cfg(test)]
mod tests_actions;
#[cfg(test)]
mod tests_merge_modal;
#[cfg(test)]
mod tests_system;
pub(super) use actions::WorktreeJobRequest;
mod bindings;
mod bricks;
mod embedded;
mod input;
mod inventory;
mod list;
mod prefs;
mod probe;
mod render;
mod sidebar;
pub(super) mod signals;
mod squarify;
#[cfg(test)]
mod tests_d10;
#[cfg(test)]
mod tests_embedded;
#[cfg(test)]
mod tests_views;
mod treemap;
pub(super) struct Worktrees {
    keys: super::log::live_keys::LiveKeys,
    pub(crate) selector_prompt: Option<(String, Option<String>)>,
    pub(crate) selector_create: Option<super::SelectorChoice>,
    dialog: Option<dialogs::Dialog>,
    pub(super) commit_modal: Option<Box<super::changes::ChangesProviderState>>,
    pub(super) subtree_modal: Option<(PathBuf, String, super::subtree_modal::SubtreeModalState)>,
    model: WorktreeModel,
    selected: Option<SelectionKey>,
    remember: HashMap<PathBuf, PathBuf>,
    launch_path: Option<PathBuf>,
    focus: Option<(PathBuf, PathBuf)>,
    generation: u64,
    collapsed: HashSet<SelectionKey>,
    zoom: Vec<(SelectionKey, ColorToken, SelectionKey)>,
    embedded_target: Option<SelectionKey>,
    files_focus: bool,
    layout: Layout,
    dual: slot_engine::DualSlotState,
    repo_memory: slot_engine::history::RepoSlotMemoryMap,
    overlay: Option<modals::WorktreeOverlay>,
    preview_cache: Option<preview::CachedPreview>,
    columns_mode: bool,
    filter: String,
    sidebar: sidebar::Sidebar,
}
#[derive(Default)]
struct Layout {
    view: View,
    area: Rect,
    right: Rect,
    places_rect: Rect,
    files_rect: Rect,
    tiles: Vec<Tile>,
    order: Vec<usize>,
    key_hits: Vec<(Rect, u8)>,
    pills: Vec<(Rect, char)>,
    page_size: usize,
    fallback: bool,
    cluster_total_bytes: Option<u64>,
}
struct Tile {
    id: usize,
    rect: Rect,
    prefix: String,
    token: ColorToken,
}
impl Worktrees {
    pub(crate) fn selected_worktree_path(&self) -> Option<PathBuf> {
        self.cursor().map(|i| self.model.nodes[i].key.path.clone())
    }
    pub(crate) fn has_blocking_overlay(&self) -> bool {
        self.selector_prompt.is_some()
            || self.selector_create.is_some()
            || self.dialog.is_some()
            || self.overlay.is_some()
            || self.commit_modal.is_some()
            || self.subtree_modal.is_some()
    }
    pub(super) fn clear_geometry(&mut self) {
        self.layout = Layout::default();
    }
    fn cursor(&self) -> Option<usize> {
        self.selected.as_ref().and_then(|k| self.model.resolve(k))
    }
    fn select(&mut self, i: usize) {
        if let Some(n) = self.model.nodes.get(i) {
            self.selected = Some(n.key.clone());
        }
    }
    pub(super) fn common_dir(&self) -> Option<&PathBuf> {
        self.model.common.as_ref()
    }
    pub(super) fn place_labels(&self) -> impl Iterator<Item = (PathBuf, String)> + '_ {
        self.model
            .nodes
            .iter()
            .filter(|n| !n.place_label.is_empty())
            .map(|n| {
                (
                    search_worktrees::normalize(&n.key.path),
                    n.place_label.clone(),
                )
            })
    }
    pub(super) fn checkouts(&self) -> impl Iterator<Item = search_worktrees::Checkout> + '_ {
        self.model.nodes.iter().filter_map(|n| {
            Some(search_worktrees::Checkout {
                common: search_worktrees::normalize(self.model.common.as_ref()?),
                path: search_worktrees::normalize(&n.key.path),
                family_id: n.key.family_id.clone(),
                branch: repos::safe_text(n.branch.as_deref().unwrap_or("detached")),
                slot: Some(n.slot),
            })
        })
    }
    fn install(&mut self, mut model: WorktreeModel) {
        let same = self.model.common == model.common;
        self.sidebar.install(&model, same);
        let explicit = self.focus.take();
        let stale = explicit.as_ref().is_some_and(|(c, p)| {
            Some(c) != model.common.as_ref() || !model.nodes.iter().any(|n| n.key.path == *p)
        });
        if stale && let Some((_, path)) = &explicit {
            model.warning = Some(format!(
                "Requested checkout is no longer live: {}",
                repos::safe_text(&path.to_string_lossy())
            ));
        }
        let locate = |p: &PathBuf| model.nodes.iter().position(|n| n.key.path == *p);
        let selected = explicit
            .as_ref()
            .and_then(|(_, p)| locate(p))
            .or_else(|| self.selected.as_ref().and_then(|k| model.resolve(k)))
            .or_else(|| {
                model
                    .common
                    .as_ref()
                    .and_then(|c| self.remember.get(c))
                    .and_then(locate)
            })
            .or_else(|| self.launch_path.take().as_ref().and_then(locate))
            .unwrap_or(0);
        if !same || explicit.is_some() {
            self.zoom.clear();
        }
        self.zoom.retain(|(k, _, _)| model.resolve(k).is_some());
        self.install_slots(
            &model,
            self.model.common.is_some() && same && explicit.is_none(),
        );
        self.model = model;
        self.selected = None;
        let visible = self.sidebar.ordered(
            &self.model,
            &(0..self.model.nodes.len()).collect::<Vec<_>>(),
        );
        let selected = if visible.contains(&selected) {
            Some(selected)
        } else if explicit.is_none() {
            visible.first().copied()
        } else {
            None
        };
        if !stale && let Some(i) = selected {
            self.select(i);
        }
        if self.dual.link.linked
            && let Some(key) = &self.selected
        {
            let path = key.path.clone();
            if !same || explicit.is_some() {
                self.files_anchor(path);
            }
        }
        let mut ancestor = selected
            .and_then(|i| self.model.nodes.get(i))
            .and_then(|n| n.parent);
        while let Some(i) = ancestor {
            self.collapsed.remove(&self.model.nodes[i].key);
            ancestor = self.model.nodes[i].parent;
        }
        self.layout = Layout::default();
    }
}

impl WorkspaceApp {
    fn choose_worktree(&mut self) -> Control<AppEvent> {
        let Purpose::SelectWorktree {
            originating_common,
            selected,
        } = &mut self.purpose
        else {
            return Control::Continue;
        };
        let Some(node) = self
            .worktrees
            .cursor()
            .map(|i| &self.worktrees.model.nodes[i])
        else {
            self.unavailable();
            return Control::Changed;
        };
        if node.key.common.as_ref() != Some(originating_common) {
            self.worktree_notice(self.lang.tr(
                "Choose a worktree from the originating repository",
                "Выберите рабочее дерево исходного репозитория",
            ));
            return Control::Changed;
        }
        if node
            .pin
            .as_ref()
            .and_then(|pin| pin.root_identity().ok())
            .is_none_or(|id| {
                vibe_safefs::Project::open(&node.key.path)
                    .and_then(|p| p.root_identity())
                    .ok()
                    != Some(id)
            })
        {
            self.unavailable();
            return Control::Changed;
        }
        *selected = Some(node.key.path.clone());
        Control::Quit
    }
    pub(super) fn worktree_quick_action(&mut self, action: search_everywhere::Action) {
        use search_everywhere::{Action::*, WorktreeView};
        match action {
            ToggleWorktreeFamily => self.toggle_worktree_pref('h'),
            ToggleWorktreeTreemapMetric => self.toggle_worktree_pref('w'),
            ToggleWorktreeColor => self.toggle_worktree_pref('c'),
            WorktreeNewChild => {
                let _ = self.worktree_key(KeyEvent::new(K::Char('n'), KeyModifiers::NONE));
            }
            SetWorktreeView(view) => {
                let view = match view {
                    WorktreeView::List => View::List,
                    WorktreeView::Bricks => View::Bricks,
                    WorktreeView::Treemap => View::Treemap,
                };
                self.change_worktree_pref(
                    WorktreePrefs {
                        default_view: view,
                        ..self.worktree_prefs
                    },
                    ui_prefs::DEFAULT_VIEW,
                    view.label().into(),
                );
            }
            _ => {}
        }
    }
}
#[cfg(test)]
impl Worktrees {
    pub(super) fn wtw5_seed_family(&mut self, root: &std::path::Path) -> Result<()> {
        let common = root.join(".git");
        let mut model = WorktreeModel {
            common: Some(common.clone()),
            ..Default::default()
        };
        for (i, path) in [root.to_owned(), root.join("child")]
            .into_iter()
            .enumerate()
        {
            model.nodes.push(inventory::Node {
                key: SelectionKey {
                    common: Some(common.clone()),
                    path: path.clone(),
                    family_id: Some(i.to_string()),
                },
                pin: Some(std::sync::Arc::new(vibe_safefs::Project::open(&path)?)),
                parent: (i == 1).then_some(0),
                ..Default::default()
            });
        }
        model.finish();
        self.install(model);
        Ok(())
    }
    pub(super) fn pending_focus(&self) -> Option<&(PathBuf, PathBuf)> {
        self.focus.as_ref()
    }
    pub(in crate::commands::workspace_tui) fn seed_test_checkout(&mut self, path: PathBuf) {
        let mut model = WorktreeModel::default();
        model.nodes.push(inventory::Node {
            key: SelectionKey {
                path: path.clone(),
                ..Default::default()
            },
            ..Default::default()
        });
        model.nodes.push(inventory::Node {
            key: SelectionKey {
                path: path.join("primary"),
                ..Default::default()
            },
            primary: true,
            ..Default::default()
        });
        model.finish();
        self.install(model);
    }
}

#[cfg(test)]
mod tests_slot_engine_ui;

#[cfg(test)]
impl WorkspaceApp {
    pub(in crate::commands::workspace_tui) fn parity_invalid_create_request(
        &self,
    ) -> Result<WorktreeJobRequest> {
        self.lifecycle_request(actions::WorktreeCommand::Create)
    }
}

#[cfg(test)]
impl WorkspaceApp {
    pub(super) fn atlas_worktrees(&mut self, name: &str) {
        let mut model = tests_views::model(4, true);
        for (i, (place, branch)) in [
            ("atlas", "main"),
            ("clock", "feature/clock"),
            ("maps", "feature/maps"),
            ("review", "review"),
        ]
        .into_iter()
        .enumerate()
        {
            let n = &mut model.nodes[i];
            n.place_label = place.into();
            n.label = place.into();
            n.branch = Some(branch.into());
            n.slot = i as u64;
            n.key.path = PathBuf::from("/tmp/vwt-uis").join(place);
        }
        self.worktrees.install(model);
        self.worktrees.columns_mode = name.ends_with("columns");
        self.worktree_prefs.tree_columns = 2;
        self.worktree_prefs.family_mode = true;
        self.worktree_prefs.right_pane_visible = true;
        self.worktree_prefs.split_percent = 50;
        self.worktree_prefs.color_heuristic = true;
        self.worktree_prefs.default_view = if name.ends_with("bricks") {
            View::Bricks
        } else {
            View::List
        };
        self.worktrees.embedded_target = self.worktrees.selected.clone();
        self.embedded_files.atlas_files(true, false);
        self.sync_embedded();
    }
}

impl Worktrees {
    pub(super) fn poll(&mut self) -> bool {
        self.commit_modal.as_mut().is_some_and(|p| p.poll())
            | self
                .dialog
                .as_mut()
                .and_then(|d| d.carry_picker.as_mut())
                .is_some_and(|p| p.poll())
    }
}
