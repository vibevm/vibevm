//! Snapshot-only transfer review. Execution belongs to the workspace job runner.
use std::{collections::BTreeSet, path::PathBuf};

use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use super::{
    ReposState,
    actions::registry_identity,
    data::{PackageRow, RepoEntry, RepoKind},
    index::IndexedRepo,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CopyRepoPin {
    pub alias: String,
    pub scope: String,
    pub root: PathBuf,
    pub registry_identity: Option<String>,
    pub repo_id: Option<String>,
    pub peer_id: Option<String>,
    pub account: Option<String>,
    pub account_id: Option<String>,
}
impl CopyRepoPin {
    pub(super) fn of(repo: &RepoEntry) -> Self {
        Self {
            alias: repo
                .registry
                .as_ref()
                .map(|r| r.name.clone())
                .unwrap_or_else(|| repo.name.clone()),
            scope: repo.source_scope.clone(),
            root: repo.root.clone(),
            registry_identity: repo.registry.as_ref().and_then(registry_identity),
            repo_id: repo.repo_id.clone(),
            peer_id: repo.peer_id.clone(),
            account: repo.account.clone(),
            account_id: repo.account_id.clone(),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CopyPackagePin {
    pub coordinate: String,
    pub version: String,
    pub content_sha256: Option<String>,
    pub target_content_sha256: Option<String>,
    pub target_exists: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CopyPlan {
    pub source: CopyRepoPin,
    pub target: CopyRepoPin,
    pub packages: Vec<CopyPackagePin>,
    pub replace: bool,
    pub delete_old: bool,
    pub offline: bool,
}
impl CopyPlan {
    /// A preview only: callers must revalidate both declaration pins and package
    /// expectations before executing, rather than resolving an alias afresh.
    #[cfg(test)]
    pub(crate) fn args(&self) -> Vec<String> {
        let mut args = vec![
            "registry".into(),
            "spot".into(),
            "copy".into(),
            self.source.alias.clone(),
            self.target.alias.clone(),
        ];
        args.extend(self.packages.iter().map(|p| p.coordinate.clone()));
        if self.replace {
            args.push("--replace".into());
        }
        if self.delete_old {
            args.push("--delete-old".into());
        }
        if self.offline {
            args.push("--offline".into());
        }
        args.push("--json".into());
        args
    }
    pub(super) fn conflicts(&self) -> bool {
        self.packages.iter().any(|p| p.target_exists)
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Diff {
    New,
    Update,
    Same,
    Older,
}
pub(super) fn coordinate(row: &PackageRow) -> String {
    format!("{}/{}@{}", row.group, row.name, row.version)
}
pub(super) fn diff(row: &PackageRow, other: &[PackageRow]) -> Diff {
    let peers: Vec<_> = other
        .iter()
        .filter(|p| p.group == row.group && p.name == row.name)
        .collect();
    if peers.iter().any(|p| p.version == row.version) {
        return Diff::Same;
    }
    if peers.is_empty() {
        return Diff::New;
    }
    let Ok(version) = semver::Version::parse(&row.version) else {
        return Diff::Older;
    };
    if peers
        .iter()
        .all(|p| semver::Version::parse(&p.version).is_ok_and(|v| version > v))
    {
        Diff::Update
    } else {
        Diff::Older
    }
}
pub(super) fn writable(repo: &RepoEntry) -> bool {
    repo.enabled
        && matches!(
            repo.kind,
            RepoKind::SpotRaw | RepoKind::SpotPlain | RepoKind::SpotEncrypted
        )
        && matches!(repo.source_scope.as_str(), "global" | "user")
        && repo.registry.is_some()
}
fn same_endpoint(a: &RepoEntry, b: &RepoEntry) -> bool {
    CopyRepoPin::of(a) == CopyRepoPin::of(b)
        || (a.repo_id.is_some()
            && a.peer_id.is_some()
            && a.repo_id == b.repo_id
            && a.peer_id == b.peer_id)
        || (a.registry.is_some()
            && b.registry.is_some()
            && a.registry.as_ref().map(|r| &r.name) == b.registry.as_ref().map(|r| &r.name))
}
#[derive(Default)]
pub(super) struct TransferPane {
    pub repo: usize,
    pub cursor: usize,
    pub marked: BTreeSet<String>,
    pub filter: String,
    pub missing: bool,
    pub searching: bool,
}
pub(super) struct Review {
    pub plan: CopyPlan,
    pub copy_focused: bool,
    pub scroll: u16,
}
pub(super) struct CherryPick {
    pub entries: Vec<IndexedRepo>,
    pub panes: [TransferPane; 2],
    pub active: usize,
    pub review: Option<Review>,
    pub notice: String,
}
impl CherryPick {
    /// Mouse interaction only selects rows or confirmation focus; it cannot copy.
    pub(crate) fn mouse_focus(&mut self, pane: u8) -> bool {
        if pane == 15 {
            return self.review.is_some();
        }
        if self.review.is_some() || self.panes[self.active].searching {
            return false;
        }
        let Some(side) = pane.checked_sub(12).filter(|side| *side < 2) else {
            return false;
        };
        self.active = usize::from(side);
        true
    }
    pub(crate) fn mouse_select(&mut self, pane: u8, index: usize) -> bool {
        if !self.mouse_focus(pane) {
            return false;
        }
        if pane == 15 {
            if index > 1 {
                return false;
            }
            if let Some(review) = &mut self.review {
                review.copy_focused = index == 1;
            }
            return true;
        }
        if index >= self.visible(self.active).len() {
            return false;
        }
        self.panes[self.active].cursor = index;
        true
    }

    pub fn visible(&self, side: usize) -> Vec<&PackageRow> {
        let pane = &self.panes[side];
        let Some(entry) = self.entries.get(pane.repo) else {
            return vec![];
        };
        let other = self
            .entries
            .get(self.panes[1 - side].repo)
            .map(|e| e.rows.as_slice())
            .unwrap_or_default();
        let query = pane.filter.to_lowercase();
        entry
            .rows
            .iter()
            .filter(|row| {
                (!pane.missing || matches!(diff(row, other), Diff::New | Diff::Update))
                    && format!("{} {}", coordinate(row), row.description)
                        .to_lowercase()
                        .contains(&query)
            })
            .collect()
    }
    fn plan(&self, offline: bool) -> Option<CopyPlan> {
        let source = self.entries.get(self.panes[self.active].repo)?;
        let target = self.entries.get(self.panes[1 - self.active].repo)?;
        if !writable(&target.repo)
            || !source.repo.enabled
            || same_endpoint(&source.repo, &target.repo)
            || !matches!(
                source.repo.kind,
                RepoKind::SpotRaw
                    | RepoKind::SpotPlain
                    | RepoKind::SpotEncrypted
                    | RepoKind::Local
                    | RepoKind::Embedded
            )
        {
            return None;
        }
        let pane = &self.panes[self.active];
        let selected: Vec<_> = if pane.marked.is_empty() {
            self.visible(self.active)
                .get(pane.cursor)
                .copied()
                .into_iter()
                .collect()
        } else {
            source
                .rows
                .iter()
                .filter(|row| pane.marked.contains(&coordinate(row)))
                .collect()
        };
        if target.repo.account_id.is_none()
            || (matches!(
                source.repo.kind,
                RepoKind::SpotRaw | RepoKind::SpotPlain | RepoKind::SpotEncrypted
            ) && source.repo.account_id.is_none())
            || selected.iter().any(|row| row.content_sha256.is_none())
            || selected.is_empty()
            || selected.len() != pane.marked.len().max(1)
        {
            return None;
        }
        let packages = selected
            .into_iter()
            .map(|row| {
                let dest = target
                    .rows
                    .iter()
                    .find(|p| coordinate(p) == coordinate(row));
                CopyPackagePin {
                    coordinate: coordinate(row),
                    version: row.version.clone(),
                    content_sha256: row.content_sha256.clone(),
                    target_content_sha256: dest.and_then(|p| p.content_sha256.clone()),
                    target_exists: dest.is_some(),
                }
            })
            .collect();
        Some(CopyPlan {
            source: CopyRepoPin::of(&source.repo),
            target: CopyRepoPin::of(&target.repo),
            packages,
            replace: false,
            delete_old: false,
            offline,
        })
    }
    fn cycle(&mut self, backward: bool) {
        let count = self.entries.len();
        if count == 0 {
            return;
        }
        let pane = &mut self.panes[self.active];
        pane.repo = (pane.repo + if backward { count - 1 } else { 1 }) % count;
        pane.cursor = 0;
        pane.marked.clear();
        pane.filter.clear();
    }
    fn key(&mut self, key: KeyEvent, offline: bool) -> Option<CopyPlan> {
        // Repeats must never turn opening review into approval.
        if key.kind != KeyEventKind::Press {
            return None;
        }
        if let Some(mut review) = self.review.take() {
            match key.code {
                KeyCode::Esc => return None,
                KeyCode::Up | KeyCode::PageUp => review.scroll = review.scroll.saturating_sub(1),
                KeyCode::Down | KeyCode::PageDown => {
                    review.scroll = review.scroll.saturating_add(1).min(
                        review
                            .plan
                            .packages
                            .len()
                            .saturating_sub(1)
                            .min(u16::MAX as usize) as u16,
                    )
                }
                KeyCode::Tab | KeyCode::Left | KeyCode::Right => {
                    review.copy_focused = !review.copy_focused
                }
                KeyCode::Char('r') if review.plan.conflicts() => {
                    review.plan.replace = !review.plan.replace;
                    if !review.plan.replace {
                        review.plan.delete_old = false;
                    }
                    review.copy_focused = false;
                }
                KeyCode::Char('d') if review.plan.conflicts() && review.plan.replace => {
                    review.plan.delete_old = !review.plan.delete_old;
                    review.copy_focused = false;
                }
                KeyCode::Enter => {
                    if !review.copy_focused {
                        return None;
                    }
                    let mut current = self.plan(offline);
                    if let Some(plan) = current.as_mut() {
                        plan.replace = review.plan.replace;
                        plan.delete_old = review.plan.delete_old;
                    }
                    if current.as_ref() == Some(&review.plan)
                        && (!review.plan.conflicts() || review.plan.replace)
                    {
                        return Some(review.plan);
                    }
                    self.notice = "Review expired or conflicts need Replace; review again".into();
                    return None;
                }
                _ => {}
            }
            self.review = Some(review);
            return None;
        }
        let side = self.active;
        if self.panes[side].searching {
            let pane = &mut self.panes[side];
            match key.code {
                KeyCode::Esc | KeyCode::Enter => pane.searching = false,
                KeyCode::Backspace => {
                    pane.filter.pop();
                }
                KeyCode::Char(c)
                    if !key
                        .modifiers
                        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
                {
                    pane.filter.push(c)
                }
                _ => {}
            }
            pane.cursor = 0;
            return None;
        }
        match key.code {
            KeyCode::Tab => self.active = 1 - side,
            KeyCode::Char('[') => self.cycle(true),
            KeyCode::Char(']') | KeyCode::Char('s') => self.cycle(false),
            KeyCode::Left if key.modifiers.contains(KeyModifiers::CONTROL) => self.cycle(true),
            KeyCode::Right if key.modifiers.contains(KeyModifiers::CONTROL) => self.cycle(false),
            KeyCode::Up => self.panes[side].cursor = self.panes[side].cursor.saturating_sub(1),
            KeyCode::Down => {
                self.panes[side].cursor =
                    (self.panes[side].cursor + 1).min(self.visible(side).len().saturating_sub(1))
            }
            KeyCode::Char(' ') => {
                if let Some(row) = self.visible(side).get(self.panes[side].cursor) {
                    let coord = coordinate(row);
                    if !self.panes[side].marked.remove(&coord) {
                        self.panes[side].marked.insert(coord);
                    }
                    self.panes[side].cursor = (self.panes[side].cursor + 1)
                        .min(self.visible(side).len().saturating_sub(1));
                }
            }
            KeyCode::Char('a') => {
                self.panes[side].marked = self.visible(side).iter().map(|r| coordinate(r)).collect()
            }
            KeyCode::Char('u') => self.panes[side].marked.clear(),
            KeyCode::Char('n') => {
                self.panes[side].missing = !self.panes[side].missing;
                self.panes[side].cursor = 0;
            }
            KeyCode::Char('/') => {
                self.panes[side].searching = true;
                self.panes[side].filter.clear();
                self.panes[side].cursor = 0;
            }
            KeyCode::F(5) | KeyCode::Enter => {
                if let Some(plan) = self.plan(offline) {
                    self.review = Some(Review {
                        plan,
                        copy_focused: false,
                        scroll: 0,
                    });
                    self.notice.clear();
                } else {
                    self.notice =
                        "Select packages and a different writable Spot destination".into();
                }
            }
            _ => {}
        }
        None
    }
}
impl ReposState {
    pub(super) fn open_cherry_pick(&mut self) {
        let entries = self.indexed_repos();
        let selected = self.selected_repo().map(CopyRepoPin::of);
        let left = entries
            .iter()
            .position(|e| Some(CopyRepoPin::of(&e.repo)) == selected)
            .unwrap_or(0);
        let right = (1..=entries.len())
            .map(|offset| (left + offset) % entries.len())
            .find(|&i| writable(&entries[i].repo) && i != left)
            .unwrap_or(left);
        self.menu_selection = None;
        self.cherry_pick = Some(CherryPick {
            entries,
            panes: [
                TransferPane {
                    repo: left,
                    ..Default::default()
                },
                TransferPane {
                    repo: right,
                    ..Default::default()
                },
            ],
            active: 0,
            review: None,
            notice: String::new(),
        });
    }
    pub(super) fn cherry_key(&mut self, key: KeyEvent) {
        if key.kind != KeyEventKind::Press {
            return;
        }
        if key.code == KeyCode::Char('w') && key.modifiers.contains(KeyModifiers::CONTROL) {
            self.cherry_pick = None;
            return;
        }
        if let Some(mode) = self.cherry_pick.as_mut() {
            if key.code == KeyCode::Esc
                && mode.review.is_none()
                && !mode.panes[mode.active].searching
            {
                self.cherry_pick = None;
                return;
            }
            self.sync_cherry_snapshots();
            if let Some(mode) = self.cherry_pick.as_mut() {
                self.copy_plan = mode.key(key, self.offline);
            }
        }
    }
    pub(super) fn sync_cherry_snapshots(&mut self) {
        if self.cherry_pick.is_none() {
            return;
        }
        let entries = self.indexed_repos();
        if let Some(mode) = self.cherry_pick.as_mut() {
            for old in &mut mode.entries {
                if let Some(new) = entries.iter().find(|e| {
                    e.repo.name == old.repo.name && e.repo.source_scope == old.repo.source_scope
                }) {
                    *old = new.clone();
                } else {
                    old.repo.enabled = false;
                    old.rows.clear();
                }
            }
            for side in 0..2 {
                mode.panes[side].cursor = mode.panes[side]
                    .cursor
                    .min(mode.visible(side).len().saturating_sub(1));
            }
        }
    }
    pub(crate) fn take_copy_plan(&mut self) -> Option<CopyPlan> {
        self.copy_plan.take()
    }
    pub(crate) fn resume_after_copy(&mut self, plan: &CopyPlan) {
        self.refresh_copy_index(plan);
        if let Some(mode) = self.cherry_pick.as_mut() {
            mode.review = None;
            for pane in &mut mode.panes {
                pane.marked.clear();
            }
            mode.notice = "Refreshing source and destination inventories".into();
        }
    }
}

#[cfg(test)]
#[path = "cherry_pick_tests.rs"]
mod tests;
