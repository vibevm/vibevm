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
mod dialogs;
mod executor;
mod recovery;
#[cfg(test)]
mod tests_actions;
pub(super) use actions::WorktreeJobRequest;
mod bricks;
mod embedded;
mod input;
mod inventory;
mod list;
mod prefs;
mod probe;
mod render;
mod squarify;
#[cfg(test)]
mod tests_embedded;
#[cfg(test)]
mod tests_views;
mod treemap;
#[derive(Default)]
pub(super) struct Worktrees {
    dialog: Option<dialogs::Dialog>,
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
}
#[derive(Default)]
struct Layout {
    view: View,
    area: Rect,
    right: Rect,
    tiles: Vec<Tile>,
    order: Vec<usize>,
    pills: Vec<(Rect, char)>,
    page_size: usize,
    fallback: bool,
}
struct Tile {
    id: usize,
    rect: Rect,
    prefix: String,
    token: ColorToken,
}
impl Worktrees {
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
    pub(super) fn checkouts(&self) -> impl Iterator<Item = search_worktrees::Checkout> + '_ {
        self.model.nodes.iter().filter_map(|n| {
            Some(search_worktrees::Checkout {
                common: self.model.common.clone()?,
                path: n.key.path.clone(),
                branch: repos::safe_text(n.branch.as_deref().unwrap_or("detached")),
                slot: Some(n.slot),
            })
        })
    }
    fn install(&mut self, mut model: WorktreeModel) {
        let same = self.model.common == model.common;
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
        self.model = model;
        self.selected = None;
        if !stale {
            self.select(selected);
        }
        let mut ancestor = self.model.nodes.get(selected).and_then(|n| n.parent);
        while let Some(i) = ancestor {
            self.collapsed.remove(&self.model.nodes[i].key);
            ancestor = self.model.nodes[i].parent;
        }
        self.layout = Layout::default();
    }
}

impl WorkspaceApp {
    pub(super) fn worktree_quick_action(&mut self, action: search_everywhere::Action) {
        use search_everywhere::{Action::*, WorktreeView};
        match action {
            ToggleWorktreeFamily => self.toggle_worktree_pref('h'),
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
                self.persist_worktree_pref(ui_prefs::DEFAULT_VIEW, view.label().into());
            }
            _ => {}
        }
    }
}
#[cfg(test)]
impl Worktrees {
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
