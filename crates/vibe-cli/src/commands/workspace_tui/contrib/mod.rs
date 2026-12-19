#![deny(unsafe_code)]
//! Local maintainer workbench. Rendering never writes preferences or scans disk.
mod bindings;
pub(super) mod deploy;
mod helpers;
mod input;
mod modals;
mod mouse;
pub(super) mod widgets;
#[cfg(test)]
use crate::commands::tree::tui::theme::Theme;
#[cfg(test)]
use ratatui_core::{buffer::Buffer, layout::Rect};

mod render;
pub(super) mod settings;
mod state;
#[cfg(test)]
mod tests;

use super::tui_store::{TuiStoreLayout, contrib::ContribStore};
use crate::commands::tg_i18n::UiLang;
use ratatui_crossterm::crossterm::event::KeyEvent;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
};

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Keep,
    Quit,
    OpenProject(PathBuf),
    OpenFiles(PathBuf),
    FocusWorktree {
        common_dir: PathBuf,
        path: PathBuf,
    },
    EditSettings {
        area_id: String,
        package_id: Option<String>,
    },
    Deploy {
        area_id: String,
        package_ids: Vec<String>,
    },
}
#[derive(Default, PartialEq, Eq)]
pub(super) enum Pane {
    #[default]
    Areas,
    Packages,
}
#[derive(Clone, Debug)]
pub(super) struct PackageInfo {
    pub coordinate: String,
    pub version: String,
    pub path: PathBuf,
}
#[derive(Default)]
pub(crate) struct ContribState {
    keys: super::log::live_keys::LiveKeys,
    pub(crate) store: ContribStore,
    pub(super) checkouts: super::search_worktrees::CheckoutIndex,
    layout: Option<TuiStoreLayout>,
    started: bool,
    area_selection: usize,
    package_selection: usize,
    pane: Pane,
    filter: String,
    searching: bool,
    folded: BTreeSet<String>,
    accordion: bool,
    metadata: BTreeMap<String, PackageInfo>,
    modal: Option<modals::Modal>,
    member_draft: Option<Box<modals::Modal>>,
    add_draft: Option<Box<modals::Modal>>,
    pub(crate) status: String,
}
impl ContribState {
    pub(crate) fn activate(&mut self, layout: &TuiStoreLayout) {
        if self.started {
            return;
        }
        self.store = ContribStore::load(layout);
        self.layout = Some(layout.clone());
        self.started = true;
        self.area_selection = self
            .store
            .areas
            .iter()
            .position(|a| a.id == self.store.default_area_id)
            .unwrap_or(0);
        let selected = self.selected_area_id().to_owned();
        self.folded = self
            .store
            .areas
            .iter()
            .filter(|a| a.id != selected)
            .map(|a| a.id.clone())
            .collect();
        self.accordion = self.store.areas.len() > 6;
        self.refresh_metadata();
    }
    pub(crate) fn handle(&mut self, key: KeyEvent, lang: UiLang) -> Outcome {
        input::handle(self, key, lang)
    }
    #[cfg(test)]
    pub(crate) fn draw(&mut self, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
        render::draw(self, area, buf, theme, lang);
    }
    pub(crate) fn captures_keys(&self) -> bool {
        self.modal.is_some() || self.searching
    }
    pub(crate) fn paste(&mut self, text: &str) -> bool {
        let destination = match self.modal.as_mut() {
            Some(modals::Modal::Add {
                value, focus: 1, ..
            })
            | Some(modals::Modal::Name {
                value, focus: 0, ..
            }) => Some(value),
            None if self.searching => Some(&mut self.filter),
            _ => None,
        };
        let Some(value) = destination else {
            return false;
        };
        // Reject the whole paste rather than silently concatenating multiple paths.
        if text.chars().any(char::is_control) || value.len().saturating_add(text.len()) > 4096 {
            self.status = "Paste a single local path without control characters".into();
            return true;
        }
        value.push_str(text);
        true
    }
    pub(crate) fn persist(&mut self) {
        self.store.sanitize();
        if let Some(layout) = &self.layout
            && self.store.save(layout).is_err()
        {
            self.status = "Could not save contributor preferences".into();
        }
    }
    pub(crate) fn coordinate(&self, id: &str) -> Option<&str> {
        self.metadata.get(id).map(|p| p.coordinate.as_str())
    }
}
