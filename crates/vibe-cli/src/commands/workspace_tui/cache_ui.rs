//! Offline cache view-model. Controllers supply snapshots and execute typed outcomes.
mod render;
mod restore;
#[cfg(test)]
mod tests;

use crate::commands::tree::tui::ui::{DangerModalState, DangerOutcome};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
pub(crate) use restore::{ChatKind, RestoreMode, RestoreRequest};
use std::collections::BTreeSet;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct CacheSnapshot {
    /// Supplied by core over inventory identity, content and prune-relevant metadata.
    pub fingerprint: String,
    pub repos: Vec<CacheRepo>,
    /// Public configured aliases only, never credentials or internal account IDs.
    pub accounts: Vec<String>,
    pub existing_aliases: Vec<String>,
}
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct CacheRepo {
    pub id: String,
    pub label: String,
    pub account: String,
    pub generation: Option<u64>,
    pub meta_bytes: u64,
    pub thumbnail_bytes: u64,
    pub peer_bytes: u64,
    pub total_bytes: u64,
    pub packages: Vec<CachePackage>,
}
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct CachePackage {
    pub group: String,
    pub name: String,
    pub version: String,
    pub content_sha256: String,
    pub archive_present: bool,
    pub archive_bytes: u64,
    pub cover_present: bool,
    pub cover_bytes: u64,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PruneTarget {
    Repo {
        repo_id: String,
    },
    Package {
        repo_id: String,
        group: String,
        name: String,
        version: String,
        content_sha256: String,
    },
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PrunePlan {
    pub fingerprint: String,
    pub targets: Vec<PruneTarget>,
    pub bytes: u64,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CacheOutcome {
    None,
    Close,
    Refresh,
    Prune(PrunePlan),
    Warm {
        source_cache_id: String,
        fingerprint: String,
    },
    Restore(RestoreRequest),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pane {
    Repos,
    Packages,
}
struct Review {
    plan: PrunePlan,
    labels: Vec<String>,
    offset: usize,
    danger: DangerModalState,
}
pub(crate) struct CacheUi {
    snapshot: CacheSnapshot,
    pane: Pane,
    repo: usize,
    package: usize,
    repos: BTreeSet<usize>,
    packages: BTreeSet<(usize, usize)>,
    review: Option<Review>,
    wizard: Option<restore::Wizard>,
}
impl CacheUi {
    pub(crate) fn new(snapshot: CacheSnapshot) -> Self {
        Self {
            snapshot,
            pane: Pane::Repos,
            repo: 0,
            package: 0,
            repos: BTreeSet::new(),
            packages: BTreeSet::new(),
            review: None,
            wizard: None,
        }
    }
    /// Refresh always invalidates checkboxes and reviewed destructive/restore intent.
    #[cfg(test)]
    pub(crate) fn replace_snapshot(&mut self, snapshot: CacheSnapshot) {
        *self = Self::new(snapshot);
    }
    pub(crate) fn handle(&mut self, key: KeyEvent) -> CacheOutcome {
        if key.kind != KeyEventKind::Press
            || key
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        {
            return CacheOutcome::None;
        }
        if let Some(wizard) = &mut self.wizard {
            let outcome = wizard.handle(key, &self.snapshot);
            if matches!(outcome, CacheOutcome::Close | CacheOutcome::Restore(_)) {
                self.wizard = None;
            }
            return if outcome == CacheOutcome::Close {
                CacheOutcome::None
            } else {
                outcome
            };
        }
        if let Some(review) = &mut self.review {
            if key.code == KeyCode::Down {
                review.offset =
                    (review.offset + 4).min(review.labels.len().saturating_sub(1) / 4 * 4);
            } else if key.code == KeyCode::Up {
                review.offset = review.offset.saturating_sub(4);
            }
            // Space never submits: destructive actions require a fresh Enter on Yes.
            else if key.code != KeyCode::Char(' ') {
                match review.danger.handle_key(key) {
                    DangerOutcome::Confirmed => {
                        let plan = review.plan.clone();
                        self.review = None;
                        if plan.fingerprint == self.snapshot.fingerprint {
                            return CacheOutcome::Prune(plan);
                        }
                    }
                    DangerOutcome::Cancelled => self.review = None,
                    DangerOutcome::Pending => {}
                }
            }
            return CacheOutcome::None;
        }
        match key.code {
            KeyCode::Esc => return CacheOutcome::Close,
            KeyCode::Tab | KeyCode::BackTab => {
                self.pane = if self.pane == Pane::Repos {
                    Pane::Packages
                } else {
                    Pane::Repos
                }
            }
            KeyCode::Up => match self.pane {
                Pane::Repos => {
                    self.repo = self.repo.saturating_sub(1);
                    self.package = 0;
                }
                Pane::Packages => self.package = self.package.saturating_sub(1),
            },
            KeyCode::Down => match self.pane {
                Pane::Repos => {
                    self.repo = (self.repo + 1).min(self.snapshot.repos.len().saturating_sub(1));
                    self.package = 0;
                }
                Pane::Packages => {
                    self.package = (self.package + 1).min(
                        self.current()
                            .map_or(0, |r| r.packages.len().saturating_sub(1)),
                    )
                }
            },
            KeyCode::Char(' ') => self.toggle(),
            KeyCode::Char('a') => self.select_all(),
            KeyCode::Char('u') => match self.pane {
                Pane::Repos => self.repos.clear(),
                Pane::Packages => {
                    self.repos.remove(&self.repo);
                    self.packages.retain(|(r, _)| *r != self.repo);
                }
            },
            KeyCode::Char('d') => {
                let (plan, labels) = self.plan();
                if !plan.targets.is_empty() && !plan.fingerprint.is_empty() {
                    self.review = Some(Review {
                        plan,
                        labels,
                        offset: 0,
                        danger: DangerModalState::new(),
                    });
                }
            }
            KeyCode::Char('w') => {
                if let Some(repo) = self.current() {
                    return CacheOutcome::Warm {
                        source_cache_id: repo.id.clone(),
                        fingerprint: self.snapshot.fingerprint.clone(),
                    };
                }
            }
            KeyCode::Char('R') => {
                if self.current().is_some() {
                    self.wizard = Some(restore::Wizard::new(self.repo));
                }
            }
            KeyCode::Char('r') => return CacheOutcome::Refresh,
            _ => {}
        }
        CacheOutcome::None
    }
    pub(crate) fn mouse_danger_focus(&mut self, prompt: u64, approve: bool) -> bool {
        self.review
            .as_mut()
            .is_some_and(|review| review.danger.mouse_focus(prompt, approve))
    }

    /// Mouse focus never submits a prune or restore request.
    pub(crate) fn mouse_focus(&mut self, pane: u8) -> bool {
        match pane {
            10 | 11 if self.review.is_none() && self.wizard.is_none() => {
                self.pane = if pane == 10 {
                    Pane::Repos
                } else {
                    Pane::Packages
                };
                true
            }
            16 => self.wizard.is_some(),
            17 => self.review.is_some(),
            _ => false,
        }
    }
    pub(crate) fn mouse_select(&mut self, pane: u8, index: usize) -> bool {
        if !self.mouse_focus(pane) {
            return false;
        }
        match pane {
            10 if index < self.snapshot.repos.len() => {
                if self.repo != index {
                    self.package = 0;
                }
                self.repo = index;
            }
            11 if self.current().is_some_and(|r| index < r.packages.len()) => self.package = index,
            16 if index <= 10 => {
                if let Some(wizard) = &mut self.wizard {
                    wizard.focus = index;
                }
            }
            17 if index <= 1 => {
                if let Some(review) = &mut self.review {
                    review.danger.confirmed_selected = index == 1;
                }
            }
            _ => return false,
        }
        true
    }

    fn current(&self) -> Option<&CacheRepo> {
        self.snapshot.repos.get(self.repo)
    }
    fn toggle(&mut self) {
        match self.pane {
            Pane::Repos if self.current().is_some() => {
                if !self.repos.remove(&self.repo) {
                    self.repos.insert(self.repo);
                }
            }
            Pane::Packages
                if self
                    .current()
                    .is_some_and(|r| self.package < r.packages.len()) =>
            {
                // Narrowing a checked bucket keeps every other package selected.
                if self.repos.remove(&self.repo) {
                    let n = self.current().map_or(0, |r| r.packages.len());
                    self.packages.extend((0..n).map(|p| (self.repo, p)));
                }
                if !self.packages.remove(&(self.repo, self.package)) {
                    self.packages.insert((self.repo, self.package));
                }
            }
            _ => {}
        }
    }
    fn select_all(&mut self) {
        match self.pane {
            Pane::Repos => self.repos.extend(0..self.snapshot.repos.len()),
            Pane::Packages => {
                self.repos.remove(&self.repo);
                let n = self.current().map_or(0, |r| r.packages.len());
                self.packages.extend((0..n).map(|p| (self.repo, p)));
            }
        }
    }
    fn plan(&self) -> (PrunePlan, Vec<String>) {
        let mut plan = PrunePlan {
            fingerprint: self.snapshot.fingerprint.clone(),
            targets: vec![],
            bytes: 0,
        };
        let mut labels = vec![];
        for (i, repo) in self.snapshot.repos.iter().enumerate() {
            if self.repos.contains(&i) {
                plan.targets.push(PruneTarget::Repo {
                    repo_id: repo.id.clone(),
                });
                plan.bytes = plan.bytes.saturating_add(repo.total_bytes);
                labels.push(format!("{} [{}]", repo.label, repo.id));
                continue;
            }
            for (_, package) in repo
                .packages
                .iter()
                .enumerate()
                .filter(|(p, _)| self.packages.contains(&(i, *p)))
            {
                plan.targets.push(PruneTarget::Package {
                    repo_id: repo.id.clone(),
                    group: package.group.clone(),
                    name: package.name.clone(),
                    version: package.version.clone(),
                    content_sha256: package.content_sha256.clone(),
                });
                plan.bytes = plan
                    .bytes
                    .saturating_add(package.archive_bytes)
                    .saturating_add(package.cover_bytes);
                labels.push(format!(
                    "{}: {}/{}@{} [{}]",
                    repo.label,
                    package.group,
                    package.name,
                    package.version,
                    package.content_sha256
                ));
            }
        }
        (plan, labels)
    }
}
