//! Offline inventory snapshots. Workers never mutate browser selection or start transports.
use std::sync::mpsc::{self, Receiver, Sender};

use super::{Packages, Pane, ReposState, data, profile_flow::ProfileFlow};
use crate::commands::workspace_tui::{
    published::PublishedLink,
    search_everywhere::{Category, Item, Target},
};
use data::{PackageRow, RepoEntry};

#[derive(Clone)]
pub(super) struct IndexedRepo {
    pub(super) repo: RepoEntry,
    pub(super) rows: Vec<PackageRow>,
}

pub(super) struct OfflineIndex {
    generation: u64,
    started: bool,
    entries: Vec<IndexedRepo>,
    tx: Sender<(u64, Vec<IndexedRepo>)>,
    rx: Receiver<(u64, Vec<IndexedRepo>)>,
}
impl Default for OfflineIndex {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            generation: 0,
            started: false,
            entries: Vec::new(),
            tx,
            rx,
        }
    }
}

fn alias(repo: &RepoEntry) -> &str {
    repo.registry
        .as_ref()
        .map(|r| r.name.as_str())
        .unwrap_or(&repo.name)
}
fn same_repo(a: &RepoEntry, b: &RepoEntry) -> bool {
    alias(a) == alias(b) && a.source_scope == b.source_scope
}
fn same_declaration(a: &RepoEntry, b: &RepoEntry) -> bool {
    same_repo(a, b)
        && a.root == b.root
        && a.kind == b.kind
        && a.account_id == b.account_id
        && a.repo_id == b.repo_id
        && a.peer_id == b.peer_id
        && a.registry
            .as_ref()
            .and_then(super::actions::registry_identity)
            == b.registry
                .as_ref()
                .and_then(super::actions::registry_identity)
}
fn coordinate(row: &PackageRow) -> String {
    format!("{}/{}@{}", row.group, row.name, row.version)
}

impl ReposState {
    /// Call at workspace startup, even when the Repositories screen is not active.
    pub(crate) fn start_index(&mut self) {
        if self.index.started {
            return;
        }
        self.index.started = true;
        let root = self.root.clone();
        let tx = self.index.tx.clone();
        let generation = self.index.generation;
        // Synthetic states have no project root and must not consult user configuration.
        if root.as_os_str().is_empty() {
            return;
        }
        std::thread::spawn(move || {
            let entries = data::all_repos(&root)
                .unwrap_or_default()
                .into_iter()
                .map(|repo| {
                    let rows = data::load_packages(&repo, true, false).unwrap_or_default();
                    IndexedRepo { repo, rows }
                })
                .collect();
            let _ = tx.send((generation, entries));
        });
    }
    /// Refresh only the reviewed endpoints, retaining all other scoped snapshots.
    pub(super) fn refresh_copy_index(&mut self, plan: &super::cherry_pick::CopyPlan) {
        let mut entries = self.indexed_repos();
        let pins = [plan.source.clone(), plan.target.clone()];
        for pin in &pins {
            if self
                .repos
                .iter()
                .any(|r| super::cherry_pick::CopyRepoPin::of(r) == *pin)
            {
                self.packages.remove(&pin.alias);
                let generation = self
                    .package_generations
                    .entry(pin.alias.clone())
                    .or_default();
                *generation = generation.wrapping_add(1);
                self.pending_refresh.remove(&pin.alias);
            }
        }
        self.index.generation = self.index.generation.wrapping_add(1);
        let generation = self.index.generation;
        let tx = self.index.tx.clone();
        let offline = self.offline;
        std::thread::spawn(move || {
            // Re-resolve declarations before making contact: a changed alias is not
            // authority to refresh a different account/channel after a job.
            for entry in &mut entries {
                let pin = super::cherry_pick::CopyRepoPin::of(&entry.repo);
                if pins.contains(&pin) {
                    if entry.repo.kind == data::RepoKind::Embedded {
                        entry.rows =
                            data::load_packages(&entry.repo, true, false).unwrap_or_default();
                        continue;
                    }
                    let current = data::all_repos(&entry.repo.root).ok().and_then(|repos| {
                        repos
                            .into_iter()
                            .find(|r| super::cherry_pick::CopyRepoPin::of(r) == pin)
                    });
                    if let Some(repo) = current {
                        entry.rows = data::load_packages(&repo, offline, true).unwrap_or_default();
                    } else {
                        entry.rows.clear();
                    }
                }
            }
            let _ = tx.send((generation, entries));
        });
    }
    pub(super) fn restart_index(&mut self) {
        self.index.generation = self.index.generation.wrapping_add(1);
        self.index.started = false;
        self.index.entries.clear();
        self.start_index();
    }
    pub(crate) fn poll_index(&mut self) -> bool {
        let mut changed = false;
        while let Ok((generation, entries)) = self.index.rx.try_recv() {
            if generation == self.index.generation {
                self.index.entries = entries;
                changed = true;
            }
        }
        changed
    }
    /// Overlay loaded/synthetic inventories without discarding still-unactivated scopes.
    pub(super) fn indexed_repos(&self) -> Vec<IndexedRepo> {
        let mut entries = self.index.entries.clone();
        for repo in &self.repos {
            let old = entries
                .iter()
                .position(|entry| same_repo(&entry.repo, repo));
            let rows = match self.packages.get(&repo.name) {
                Some(Packages::Ready(rows)) => rows.clone(),
                _ => old
                    .and_then(|i| {
                        same_declaration(&entries[i].repo, repo).then(|| entries[i].rows.clone())
                    })
                    .unwrap_or_default(),
            };
            let entry = IndexedRepo {
                repo: repo.clone(),
                rows,
            };
            if let Some(i) = old {
                entries[i] = entry;
            } else {
                entries.push(entry);
            }
        }
        entries
    }
    /// Only known matches can be automatic defaults. Project-scoped aliases are
    /// not interchangeable across the managed package and the active tree.
    pub(crate) fn publish_choices(
        &self,
        coordinate: Option<&str>,
    ) -> Vec<super::super::tui_store::contrib::PublishTarget> {
        use super::super::tui_store::contrib::PublishTarget as T;
        let mut choices = Vec::new();
        for entry in self.indexed_repos() {
            if coordinate.is_some_and(|coord| {
                !entry
                    .rows
                    .iter()
                    .any(|row| format!("{}/{}", row.group, row.name) == coord)
            }) {
                continue;
            }
            let r = entry.repo;
            let Some(reg) = r.registry else {
                continue;
            };
            let target = match r.kind {
                data::RepoKind::SpotRaw
                | data::RepoKind::SpotPlain
                | data::RepoKind::SpotEncrypted
                    if r.source_scope == "global" =>
                {
                    T::Spot { alias: reg.name }
                }
                data::RepoKind::Git if coordinate.is_none() => T::Git { alias: reg.name },
                data::RepoKind::Local => {
                    let p = r
                        .root
                        .join(reg.url.strip_prefix("file://").unwrap_or(&reg.url));
                    if !p.is_absolute() {
                        continue;
                    }
                    T::Local {
                        path: p.to_string_lossy().into_owned(),
                    }
                }
                _ => continue,
            };
            if target.is_safe() && !choices.contains(&target) {
                choices.push(target);
            }
        }
        choices
    }
    pub(crate) fn search_rows(&self) -> Vec<Item> {
        let mut rows = Vec::new();
        for entry in self.indexed_repos() {
            let repo = &entry.repo;
            let name = alias(repo).to_owned();
            rows.push(Item {
                title: data::safe_text(&repo.name),
                subtitle: format!(
                    "{} · {} · {}",
                    repo.kind.badge(),
                    data::safe_text(&repo.source_scope),
                    data::safe_text(&repo.channel_or_source)
                ),
                aliases: vec!["repository репозиторий".into()],
                category: Category::Repo,
                target: Target::Repo {
                    repo: name.clone(),
                    scope: repo.source_scope.clone(),
                },
            });
            let identity = repo
                .registry
                .as_ref()
                .and_then(super::actions::registry_identity);
            for package in entry.rows {
                let viewed = self.packs.recent().iter().any(|r| {
                    r.repo == name
                        && r.scope == repo.source_scope
                        && Some(&r.registry_identity) == identity.as_ref()
                        && r.coordinate() == coordinate(&package)
                });
                rows.push(Item {
                    title: data::safe_text(&coordinate(&package)),
                    subtitle: format!(
                        "{} · {} · {}{}",
                        data::safe_text(&repo.name),
                        repo.kind.badge(),
                        data::safe_text(&package.description),
                        if viewed { "  ◷" } else { "" }
                    ),
                    aliases: vec!["package пакет".into()],
                    category: Category::Package,
                    target: Target::Package {
                        repo: name.clone(),
                        scope: repo.source_scope.clone(),
                        coordinate: coordinate(&package),
                    },
                });
            }
        }
        rows
    }
    fn indexed_target(&self, repo: &str, scope: &str) -> Option<IndexedRepo> {
        self.indexed_repos()
            .into_iter()
            .find(|entry| alias(&entry.repo) == repo && entry.repo.source_scope == scope)
    }
    /// Install a pinned snapshot; outstanding browser loads cannot redirect this selection.
    fn teleport(&mut self, entry: IndexedRepo) {
        self.capture_pack_draft();
        self.repo_generation = self.repo_generation.wrapping_add(1);
        self.repo_loading = false;
        self.repo_reload_pending = false;
        self.initial = None;
        self.global_selection = None;
        self.started = true;
        self.repo_error = false;
        self.filter.clear();
        self.searching = false;
        self.profile = ProfileFlow::default();
        self.form = None;
        self.menu_selection = None;
        self.preview.clear();
        let name = entry.repo.name.clone();
        // Browser package caches are alias-keyed: keep only the chosen scope for this alias.
        self.repos.retain(|r| r.name != name);
        self.repos.push(entry.repo);
        self.repo_selection = self.repos.len().saturating_sub(1);
        self.package_selection = 0;
        let generation = self.package_generations.entry(name.clone()).or_default();
        *generation = generation.wrapping_add(1);
        self.pending_refresh.remove(&name);
        self.packages.insert(name, Packages::Ready(entry.rows));
        self.pane = Pane::Repos;
    }
    pub(crate) fn jump_repo(&mut self, repo: &str, scope: &str) -> bool {
        let Some(entry) = self.indexed_target(repo, scope) else {
            return false;
        };
        self.teleport(entry);
        true
    }
    pub(crate) fn jump_package(&mut self, repo: &str, scope: &str, coord: &str) -> bool {
        let Some(entry) = self.indexed_target(repo, scope) else {
            return false;
        };
        let Some(pos) = entry.rows.iter().position(|row| coordinate(row) == coord) else {
            return false;
        };
        self.teleport(entry);
        self.package_selection = pos;
        self.pane = Pane::Packages;
        // Search/jump opens metadata only, never starts image preview I/O.
        let Some(repo) = self.selected_repo().cloned() else {
            return false;
        };
        let Some(row) = self.visible_packages().get(pos).copied().cloned() else {
            return false;
        };
        let mut target = self.action_target();
        target.repo = alias(&repo).to_owned();
        self.profile.card = Some(super::package_card::PackageCard::new(
            repo,
            row,
            target,
            self.root.clone(),
        ));
        self.remember_pack_open();
        true
    }
    pub(crate) fn published_matches(&self, project_coord: &str) -> Vec<PublishedLink> {
        self.indexed_repos()
            .into_iter()
            .filter_map(|entry| {
                let version = super::super::published::newest(
                    entry
                        .rows
                        .iter()
                        .filter(|row| format!("{}/{}", row.group, row.name) == project_coord)
                        .map(|row| row.version.as_str()),
                )?;
                Some(PublishedLink {
                    repo: alias(&entry.repo).to_owned(),
                    scope: entry.repo.source_scope,
                    coordinate: format!("{project_coord}@{version}"),
                    version,
                    kind: entry.repo.kind.badge().into(),
                })
            })
            .collect()
    }
}

#[cfg(test)]
#[path = "index_tests.rs"]
mod tests;
