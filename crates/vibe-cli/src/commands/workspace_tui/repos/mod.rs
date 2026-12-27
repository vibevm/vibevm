#![deny(unsafe_code)]
//! Repository browser state. Disk and network work is kept off the render path.
mod bindings;
mod forge;
mod mouse;
mod surface;
#[cfg(test)]
use crate::commands::tree::tui::theme::Theme;
#[cfg(test)]
use ratatui_core::buffer::Buffer;

pub(super) mod actions;
pub(crate) mod cherry_pick;
mod cherry_pick_render;
pub(crate) mod data;
pub(super) use data::safe_text;
pub(super) mod executor;
mod form_fields;
mod forms;
mod forms_render;
mod index;
mod input;
mod local_jump;
mod menu;
mod message_source;
mod modal;
mod package_card;
mod preferences;
mod preparation;
mod preview;
mod preview_data;
mod profile_flow;
mod project_jump;
mod publish_defaults;
mod render;
mod repo_card;
mod repo_card_data;
mod repo_card_flow;
mod repo_card_render;
mod transport;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};

use ratatui_core::layout::Rect;
use ratatui_crossterm::crossterm::event::KeyEvent;

use crate::commands::tg_i18n::UiLang;
use data::{PackageRow, RepoEntry};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pane {
    Repos,
    Packages,
}

enum LoadResult {
    Repos(u64, anyhow::Result<Vec<RepoEntry>>),
    Packages(String, u64, anyhow::Result<Vec<PackageRow>>),
    LocalPaths(String, u64, data::LocalPathIndex),
    RepoCard(String, Option<repo_card_data::Snapshot>),
}

enum Packages {
    Loading,
    Ready(Vec<PackageRow>),
    Error,
}

pub(crate) struct ReposState {
    forge: forge::Strip,
    keys: super::log::live_keys::LiveKeys,
    root: PathBuf,
    index: index::OfflineIndex,
    initial: Option<String>,
    global_selection: Option<String>,
    ui_preferences: super::tui_store::repositories::RepositoriesStore,
    offline: bool,
    started: bool,
    repos: Vec<RepoEntry>,
    packages: HashMap<String, Packages>,
    local_paths: HashMap<String, data::LocalPathIndex>,
    pub(super) checkouts: super::search_worktrees::CheckoutIndex,
    repo_selection: usize,
    package_selection: usize,
    package_anchors: HashMap<String, preferences::PackageKey>,
    pane: Pane,
    filter: String,
    searching: bool,
    profile: profile_flow::ProfileFlow,
    packs: super::tui_store::packs::PacksState,
    menu_selection: Option<usize>,
    form: Option<forms::Form>,
    preparation: Option<preparation::Preparation>,
    action: Option<actions::PendingAction>,
    cherry_pick: Option<cherry_pick::CherryPick>,
    copy_plan: Option<cherry_pick::CopyPlan>,
    preview: preview::PreviewState,
    has_project: bool,
    repo_error: bool,
    repo_generation: u64,
    repo_loading: bool,
    repo_reload_pending: bool,
    package_generations: HashMap<String, u64>,
    pending_refresh: HashSet<String>,
    tx: mpsc::Sender<LoadResult>,
    rx: Receiver<LoadResult>,
}

impl ReposState {
    pub(crate) fn new(root: PathBuf, selected: Option<String>, offline: bool) -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            forge: Default::default(),
            keys: Default::default(),
            root,
            index: Default::default(),
            initial: selected,
            global_selection: None,
            ui_preferences: Default::default(),
            offline,
            started: false,
            repos: Vec::new(),
            packages: HashMap::new(),
            local_paths: Default::default(),
            checkouts: Default::default(),
            repo_selection: 0,
            package_selection: 0,
            package_anchors: HashMap::new(),
            pane: Pane::Repos,
            filter: String::new(),
            searching: false,
            profile: Default::default(),
            packs: Default::default(),
            menu_selection: None,
            form: None,
            preparation: None,
            action: None,
            cherry_pick: None,
            copy_plan: None,
            preview: preview::PreviewState::default(),
            has_project: false,
            repo_error: false,
            repo_generation: 0,
            repo_loading: false,
            repo_reload_pending: false,
            package_generations: HashMap::new(),
            pending_refresh: HashSet::new(),
            tx,
            rx,
        }
    }

    #[cfg(test)]
    fn synthetic(repos: Vec<RepoEntry>, packages: Vec<(String, Vec<PackageRow>)>) -> Self {
        let mut state = Self::new(PathBuf::new(), None, true);
        state.started = true;
        state.repos = repos;
        state.packages = packages
            .into_iter()
            .map(|(name, rows)| (name, Packages::Ready(rows)))
            .collect();
        state
    }

    /// Drop any in-flight results and credentials-bound cached rows without starting I/O on another screen.
    pub(super) fn invalidate_until_activated(&mut self) {
        self.capture_pack_draft();
        let alias = self.selected_repo().map(|r| r.name.clone());
        let mut clean = Self::new(self.root.clone(), alias, self.offline);
        clean.has_project = self.has_project;
        clean.ui_preferences = self.ui_preferences.clone();
        clean.packs = std::mem::take(&mut self.packs);
        *self = clean;
        self.start_index();
    }
    pub(super) fn select_telegram_repo(&mut self, name: &str) {
        self.capture_pack_draft();
        if self.global_selection.as_deref() != Some(name) {
            self.packages.remove(name);
            if let Some(g) = self.package_generations.get_mut(name) {
                *g = g.wrapping_add(1);
            }
        }
        self.global_selection = Some(name.to_owned());
        self.searching = false;
        self.filter.clear();
        self.pane = Pane::Repos;
        self.package_selection = 0;
        self.profile = Default::default();
        self.form = None;
        self.menu_selection = None;
        self.preview.clear();
        if let Some(index) = self.repos.iter().position(|r| {
            r.registry.as_ref().is_some_and(|reg| reg.name == name) && r.source_scope == "global"
        }) {
            self.repo_selection = index;
            self.load_selected(false);
        } else {
            self.initial = Some(name.to_owned());
            self.reload_repos();
        }
    }
    pub(crate) fn activate(&mut self) {
        if !self.started {
            self.reload_repos();
        }
    }

    fn reload_repos(&mut self) {
        self.forge.refresh(&self.root, self.offline);
        self.restart_index();
        self.started = true;
        if self.repo_loading {
            self.repo_reload_pending = true;
            return;
        }
        self.repo_loading = true;
        self.repo_error = false;
        self.repo_generation += 1;
        let generation = self.repo_generation;
        let root = self.root.clone();
        let tx = self.tx.clone();
        let global = self.global_selection.clone();
        std::thread::spawn(move || {
            let _ = tx.send(LoadResult::Repos(
                generation,
                data::load_repos(&root, global.as_deref()),
            ));
        });
    }

    fn load_selected(&mut self, refresh: bool) {
        let Some(repo) = self.selected_repo() else {
            return;
        };
        let name = repo.name.clone();
        if matches!(self.packages.get(&name), Some(Packages::Loading)) {
            if refresh {
                self.pending_refresh.insert(name);
            }
            return;
        }
        if !refresh && self.packages.contains_key(&name) {
            return;
        }
        let repo = repo.clone();
        let offline = self.offline;
        let tx = self.tx.clone();
        let generation = self.package_generations.entry(name.clone()).or_default();
        *generation += 1;
        let generation = *generation;
        if let Some(key) = self.package_key() {
            self.package_anchors.insert(name.clone(), key);
        }
        self.local_paths.remove(&name);
        self.packages.insert(name.clone(), Packages::Loading);
        std::thread::spawn(move || {
            let result = data::load_indexed(&repo, offline, refresh).map(|(rows, paths)| {
                let _ = tx.send(LoadResult::LocalPaths(name.clone(), generation, paths));
                rows
            });
            let _ = tx.send(LoadResult::Packages(name, generation, result));
        });
    }

    pub(super) fn poll(&mut self) -> bool {
        let mut arrived = self.poll_index();
        arrived |= self.forge.poll(&self.root, self.offline);
        arrived |= self.preview.poll();
        arrived |= preparation::poll(self);
        while let Ok(result) = self.rx.try_recv() {
            arrived = true;
            match result {
                LoadResult::RepoCard(identity, Some(snapshot)) => {
                    if let Some(card) = &mut self.profile.repo_card
                        && card.target.registry_identity.as_deref() == Some(identity.as_str())
                    {
                        snapshot.apply(card);
                    }
                }
                LoadResult::RepoCard(_, None) => {}
                LoadResult::Repos(generation, result) if generation == self.repo_generation => {
                    self.repo_loading = false;
                    if self.repo_reload_pending {
                        self.repo_reload_pending = false;
                        self.reload_repos();
                        continue;
                    }
                    match result {
                        Ok(repos) => {
                            let selected = self
                                .initial
                                .take()
                                .or_else(|| self.selected_repo().map(|r| r.name.clone()));
                            self.repos = repos;
                            self.restore_selection(selected.as_deref());
                            if selected.is_none() {
                                self.restore_ui_selection();
                            }
                            self.repo_error = false;
                            self.load_selected(false);
                        }
                        Err(_) => self.repo_error = true,
                    }
                }
                LoadResult::LocalPaths(name, generation, paths)
                    if self.package_generations.get(&name) == Some(&generation) =>
                {
                    self.local_paths.insert(name, paths);
                }
                LoadResult::Packages(name, generation, result)
                    if self.package_generations.get(&name) == Some(&generation) =>
                {
                    let refresh = self.pending_refresh.remove(&name);
                    let selected = self.package_anchors.remove(&name);
                    self.packages.insert(
                        name.clone(),
                        match result {
                            Ok(rows) => Packages::Ready(rows),
                            Err(_) => Packages::Error,
                        },
                    );
                    if self.selected_repo().is_some_and(|repo| repo.name == name) {
                        self.restore_package_key(selected);
                    }
                    if refresh {
                        if self.selected_repo().is_some_and(|repo| repo.name == name) {
                            self.load_selected(true);
                        } else {
                            self.packages.remove(&name);
                        }
                    }
                }
                _ => {}
            }
        }
        if arrived {
            self.sync_cherry_snapshots();
        }
        arrived |= self.restore_profile();
        arrived
    }

    fn restore_selection(&mut self, alias: Option<&str>) {
        let visible = self.visible_repos();
        self.repo_selection = alias
            .and_then(|name| {
                visible.iter().position(|&i| {
                    self.repos[i]
                        .registry
                        .as_ref()
                        .is_some_and(|r| r.name == name)
                        || self.repos[i].name == name
                })
            })
            .unwrap_or(0);
    }

    fn visible_repos(&self) -> Vec<usize> {
        let filter = if self.pane == Pane::Repos {
            self.filter.to_lowercase()
        } else {
            String::new()
        };
        self.repos
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                filter.is_empty()
                    || format!(
                        "{} {} {}",
                        safe(&r.name),
                        r.kind.badge(),
                        safe(&r.channel_or_source)
                    )
                    .to_lowercase()
                    .contains(&filter)
            })
            .map(|(i, _)| i)
            .collect()
    }
    fn selected_repo(&self) -> Option<&RepoEntry> {
        self.visible_repos()
            .get(self.repo_selection)
            .and_then(|i| self.repos.get(*i))
    }
    fn visible_packages(&self) -> Vec<&PackageRow> {
        let Some(repo) = self.selected_repo() else {
            return Vec::new();
        };
        let Some(Packages::Ready(rows)) = self.packages.get(&repo.name) else {
            return Vec::new();
        };
        let filter = if self.pane == Pane::Packages {
            self.filter.to_lowercase()
        } else {
            String::new()
        };
        let mut visible: Vec<_> = rows
            .iter()
            .filter(|p| {
                filter.is_empty()
                    || format!(
                        "{} {} {} {}",
                        safe(&p.group),
                        safe(&p.name),
                        safe(&p.version),
                        safe(&p.description)
                    )
                    .to_lowercase()
                    .contains(&filter)
            })
            .collect();
        self.sort_packages(&mut visible);
        visible
    }
    pub(super) fn take_action(&mut self) -> Option<actions::PendingAction> {
        self.action.take()
    }

    pub(crate) fn set_has_project(&mut self, has_project: bool) {
        self.has_project = has_project;
    }

    pub(crate) fn resume_after_action(&mut self, preferred_alias: Option<String>) {
        self.capture_pack_draft();
        self.preview.clear();
        self.initial = preferred_alias.or_else(|| self.selected_repo().map(|r| r.name.clone()));
        self.repo_generation = self.repo_generation.wrapping_add(1);
        self.repo_loading = false;
        self.repo_reload_pending = false;
        for generation in self.package_generations.values_mut() {
            *generation = generation.wrapping_add(1);
        }
        self.pending_refresh.clear();
        self.packages.clear();
        self.form = None;
        self.menu_selection = None;
        self.profile = Default::default();
        self.reload_repos();
    }

    fn action_target(&self) -> actions::ActionTarget {
        use data::RepoKind;
        let repo = self.selected_repo();
        let coordinate = if self.pane == Pane::Packages {
            self.visible_packages()
                .get(self.package_selection)
                .map(|p| format!("{}/{}@{}", p.group, p.name, p.version))
        } else {
            None
        };
        actions::ActionTarget {
            repo: repo
                .and_then(|r| r.registry.as_ref())
                .map(|r| r.name.clone())
                .unwrap_or_default(),
            registry_identity: repo
                .and_then(|r| r.registry.as_ref())
                .and_then(actions::registry_identity),
            coordinate,
            channel: repo
                .map(|r| r.channel_or_source.clone())
                .unwrap_or_default(),
            peer_id: repo.and_then(|r| r.peer_id.clone()),
            is_spot: repo.is_some_and(|r| {
                matches!(
                    r.kind,
                    RepoKind::SpotRaw | RepoKind::SpotPlain | RepoKind::SpotEncrypted
                )
            }),
            is_git: repo.is_some_and(|r| r.kind == RepoKind::Git),
            enabled: repo.is_some_and(|r| r.enabled),
            has_project: self.has_project,
            scope: repo.map(|r| r.source_scope.clone()).unwrap_or_default(),
        }
    }

    pub(super) fn cache_shortcut_available(&self) -> bool {
        !self.captures_keys()
            || (self.repo_card_dismissible()
                && self.profile.share.is_none()
                && self.form.is_none()
                && self.menu_selection.is_none()
                && self.preparation.is_none())
    }
    pub(crate) fn captures_keys(&self) -> bool {
        self.forge.active()
            || self.cherry_pick.is_some()
            || self.searching
            || self.profile.active()
            || self.menu_selection.is_some()
            || self.form.is_some()
            || self.preparation.is_some()
    }
    pub(crate) fn handle(&mut self, key: KeyEvent, lang: UiLang) -> bool {
        self.poll();
        input::handle(self, key, lang)
    }
    #[cfg(test)]
    pub(crate) fn draw(&mut self, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
        self.draw_with_hits(area, buf, theme, lang, &mut Default::default());
    }
}

#[cfg(test)]
pub(super) fn profile_nav_fixture(multiple: bool) -> ReposState {
    let mut repos = Vec::new();
    let mut packages = Vec::new();
    for (name, version) in [("one", "1.10.0"), ("two", "2.0.0")]
        .into_iter()
        .take(if multiple { 2 } else { 1 })
    {
        repos.push(RepoEntry {
            name: name.into(),
            kind: data::RepoKind::Local,
            enabled: true,
            channel_or_source: String::new(),
            account: None,
            account_id: None,
            depth: None,
            repo_id: None,
            peer_id: None,
            source_scope: "project".into(),
            registry: None,
            root: PathBuf::new(),
        });
        packages.push((
            name.into(),
            vec![PackageRow {
                group: "group".into(),
                name: "needle".into(),
                version: version.into(),
                kind: "feat".into(),
                description: String::new(),
                content_sha256: None,
                post_msg_id: None,
                repo: name.into(),
            }],
        ));
    }
    ReposState::synthetic(repos, packages)
}

// Treat untrusted metadata conservatively: URLs and credential-bearing text are
// never painted, even if a loader unexpectedly returns an unsafe label.
fn safe(value: &str) -> String {
    let lower = value.to_ascii_lowercase();
    if lower.contains("://")
        || lower.contains("t.me/+")
        || lower.contains("joinchat/")
        || lower.contains("token=")
        || lower.contains("key=")
        || lower.contains("hash=")
        || lower.contains("@+")
    {
        return "[redacted]".to_owned();
    }
    value.chars().filter(|c| !c.is_control()).collect()
}

#[cfg(test)]
#[path = "browser_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "preview_flow_tests.rs"]
mod preview_flow_tests;
