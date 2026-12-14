//! Locked monotonic worktree slot allocator and multi-repo registry.
//!
//! Persists slot assignments to `<git-common-dir>/vwt/state.toml` under an
//! exclusive OS file lock on `<git-common-dir>/vwt/state.lock`, assigns slot `0`
//! to the primary worktree and the lowest free integer `1, 2, ...` to linked
//! worktrees, writes `.env.vwt`, and tracks registered repos in `repos.toml`.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

pub(crate) mod exact;
mod registry;
pub use exact::ExactSlotReservation;

use std::collections::BTreeSet;
use std::fs::{self, File, OpenOptions};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{WtError, WtResult};
use crate::git::canonicalize_with_parents;

pub use registry::{RegisteredRepo, RepoRegistry};

/// Default port offset stride per worktree slot (`VWT_PORT_OFFSET = slot * stride`).
pub const DEFAULT_PORT_STRIDE: u16 = 100;

/// Single allocated slot entry in `<git-common-dir>/vwt/state.toml`.
///
/// ```
/// use std::path::PathBuf;
/// use vibe_wt::slots::SlotRecord;
///
/// let rec = SlotRecord {
///     slot: 1,
///     path: PathBuf::from("/ws/demo.feat"),
///     branch: "feat".to_owned(),
///     is_primary: false,
/// };
/// assert_eq!(rec.slot, 1);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct SlotRecord {
    /// Unique monotonic slot index (`0` for primary, `1..` for linked worktrees).
    pub slot: u32,
    /// Canonical worktree directory path.
    pub path: PathBuf,
    /// Branch associated with the worktree.
    pub branch: String,
    /// Whether this entry represents the repository's primary worktree.
    pub is_primary: bool,
}

/// On-disk schema of `<git-common-dir>/vwt/state.toml`.
///
/// ```
/// use vibe_wt::slots::SlotState;
///
/// let state = SlotState::default();
/// assert_eq!(state.version, 1);
/// assert!(state.allocations.is_empty());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct SlotState {
    /// Schema version number.
    pub version: u32,
    /// Currently active slot allocations sorted by slot number.
    #[serde(default)]
    pub allocations: Vec<SlotRecord>,
}

impl Default for SlotState {
    fn default() -> Self {
        Self {
            version: 1,
            allocations: Vec::new(),
        }
    }
}

/// Deterministic environment variables exported for a worktree slot and written to `.env.vwt`.
///
/// ```
/// use vibe_wt::slots::SlotEnvVars;
///
/// let vars = SlotEnvVars {
///     vwt_slot: 2,
///     vwt_port_offset: 200,
///     compose_project_name: "demo-wt-2".to_owned(),
///     vwt_base_branch: "main".to_owned(),
/// };
/// let body = vars.to_env_file_contents();
/// assert!(body.contains("VWT_SLOT=2\n"));
/// assert!(body.contains("VWT_PORT_OFFSET=200\n"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct SlotEnvVars {
    /// `VWT_SLOT`
    pub vwt_slot: u32,
    /// `VWT_PORT_OFFSET` (`slot * stride`)
    pub vwt_port_offset: u32,
    /// `COMPOSE_PROJECT_NAME`
    pub compose_project_name: String,
    /// `VWT_BASE_BRANCH`
    pub vwt_base_branch: String,
}

impl SlotEnvVars {
    /// Format the slot variables as `.env.vwt` key-value lines.
    ///
    /// ```
    /// use vibe_wt::slots::SlotEnvVars;
    ///
    /// let vars = SlotEnvVars {
    ///     vwt_slot: 0,
    ///     vwt_port_offset: 0,
    ///     compose_project_name: "app-wt-0".to_owned(),
    ///     vwt_base_branch: "main".to_owned(),
    /// };
    /// assert!(vars.to_env_file_contents().contains("COMPOSE_PROJECT_NAME=app-wt-0"));
    /// ```
    #[must_use]
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn to_env_file_contents(&self) -> String {
        format!(
            "VWT_SLOT={}\nVWT_PORT_OFFSET={}\nCOMPOSE_PROJECT_NAME={}\nVWT_BASE_BRANCH={}\n",
            self.vwt_slot, self.vwt_port_offset, self.compose_project_name, self.vwt_base_branch
        )
    }
}

/// Exclusive-locked monotonic slot allocator rooted at `<git-common-dir>/vwt/`.
///
/// ```
/// use vibe_wt::slots::{DEFAULT_PORT_STRIDE, SlotAllocator};
///
/// let dir = tempfile::tempdir().unwrap();
/// let alloc = SlotAllocator::new(dir.path(), "my-app", DEFAULT_PORT_STRIDE);
/// let wt0 = dir.path().join("main");
/// let wt1 = dir.path().join("feat-a");
/// std::fs::create_dir_all(&wt0).unwrap();
/// std::fs::create_dir_all(&wt1).unwrap();
/// let r0 = alloc.allocate(&wt0, "main", true, &[wt0.clone(), wt1.clone()]).unwrap();
/// let r1 = alloc.allocate(&wt1, "feat-a", false, &[wt0, wt1.clone()]).unwrap();
/// assert_eq!(r0.slot, 0);
/// assert_eq!(r1.slot, 1);
/// ```
#[derive(Debug, Clone)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub struct SlotAllocator {
    state_path: PathBuf,
    lock_path: PathBuf,
    repo_name: String,
    port_stride: u16,
}

impl SlotAllocator {
    /// Create a [`SlotAllocator`] storing state under `<git_common_dir>/vwt/state.toml`.
    ///
    /// ```
    /// use std::path::Path;
    /// use vibe_wt::slots::{DEFAULT_PORT_STRIDE, SlotAllocator};
    ///
    /// let alloc = SlotAllocator::new(Path::new("/repo/.git"), "repo", DEFAULT_PORT_STRIDE);
    /// assert!(alloc.state_path().ends_with("vwt/state.toml"));
    /// ```
    #[must_use]
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn new(git_common_dir: &Path, repo_name: impl Into<String>, port_stride: u16) -> Self {
        let vwt_dir = git_common_dir.join("vwt");
        Self {
            state_path: vwt_dir.join("state.toml"),
            lock_path: vwt_dir.join("state.lock"),
            repo_name: repo_name.into(),
            port_stride,
        }
    }

    /// Return the path to `state.toml`.
    ///
    /// ```
    /// use std::path::Path;
    /// use vibe_wt::slots::SlotAllocator;
    ///
    /// let alloc = SlotAllocator::new(Path::new("/repo/.git"), "repo", 100);
    /// assert_eq!(alloc.state_path(), Path::new("/repo/.git/vwt/state.toml"));
    /// ```
    #[must_use]
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn state_path(&self) -> &Path {
        &self.state_path
    }

    /// Allocate (or return the existing) slot for `worktree_path` under an exclusive file lock.
    ///
    /// ```
    /// use vibe_wt::slots::SlotAllocator;
    ///
    /// let dir = tempfile::tempdir().unwrap();
    /// let alloc = SlotAllocator::new(dir.path(), "repo", 100);
    /// let wt = dir.path().join("wt-a");
    /// std::fs::create_dir_all(&wt).unwrap();
    /// let rec = alloc.allocate(&wt, "feat", false, &[wt.clone()]).unwrap();
    /// assert_eq!(rec.slot, 1);
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn allocate(
        &self,
        worktree_path: &Path,
        branch: &str,
        is_primary: bool,
        live_worktrees: &[PathBuf],
    ) -> WtResult<SlotRecord> {
        let _guard = self.acquire_lock()?;
        let mut state = self.load_unlocked()?;
        let canon_target = canonicalize_with_parents(worktree_path);
        let live_set: BTreeSet<PathBuf> = live_worktrees
            .iter()
            .map(|p| canonicalize_with_parents(p))
            .collect();

        if self.lock_state(&canon_target)? == (true, false) {
            return Err(WtError::SafetyGate{gate:"slot-releasing".into(),path:canon_target,reason:"worktree removal is still completing post-remove cleanup for this path; wait for removal to finish before reusing the path".into()});
        }
        if !live_set.is_empty() {
            for rec in std::mem::take(&mut state.allocations) {
                if rec.path == canon_target
                    || live_set.contains(&rec.path)
                    || self.lock_state(&rec.path)?.0
                {
                    state.allocations.push(rec);
                }
            }
        }
        let quarantined = match self.state_path.parent().and_then(Path::parent) {
            Some(c) => crate::hooks::unreleased::quarantined_slots(c)?,
            None => BTreeSet::new(),
        };
        state
            .allocations
            .retain(|r| r.path != canon_target || !quarantined.contains(&r.slot));
        if let Some(existing) = state
            .allocations
            .iter_mut()
            .find(|r| r.path == canon_target)
        {
            existing.branch = branch.to_owned();
            existing.is_primary = is_primary;
            let result = existing.clone();
            self.save_unlocked(&state)?;
            return Ok(result);
        }

        let mut used: BTreeSet<u32> = state.allocations.iter().map(|r| r.slot).collect();
        used.extend(quarantined);
        let slot = if is_primary {
            0
        } else {
            (1u32..)
                .find(|candidate| !used.contains(candidate))
                .unwrap_or(1)
        };
        let record = SlotRecord {
            slot,
            path: canon_target,
            branch: branch.to_owned(),
            is_primary,
        };
        state.allocations.push(record.clone());
        state.allocations.sort_by_key(|r| r.slot);
        self.save_unlocked(&state)?;
        Ok(record)
    }

    /// Release the slot held by `worktree_path`, returning the reclaimed slot number if found.
    ///
    /// ```
    /// use vibe_wt::slots::SlotAllocator;
    ///
    /// let dir = tempfile::tempdir().unwrap();
    /// let alloc = SlotAllocator::new(dir.path(), "repo", 100);
    /// let wt = dir.path().join("wt-a");
    /// std::fs::create_dir_all(&wt).unwrap();
    /// let rec = alloc.allocate(&wt, "feat", false, &[wt.clone()]).unwrap();
    /// assert_eq!(alloc.release(&wt).unwrap(), Some(rec.slot));
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn release(&self, worktree_path: &Path) -> WtResult<Option<u32>> {
        let _guard = self.acquire_lock()?;
        let mut state = self.load_unlocked()?;
        let canon_target = canonicalize_with_parents(worktree_path);
        let mut removed = None;
        state.allocations.retain(|rec| {
            if rec.path == canon_target {
                removed = Some(rec.slot);
                false
            } else {
                true
            }
        });
        if removed.is_some() {
            self.save_unlocked(&state)?;
        }
        Ok(removed)
    }

    /// Reclaim slots whose paths are absent from `live_worktrees` or no longer exist on disk.
    ///
    /// ```
    /// use vibe_wt::slots::SlotAllocator;
    ///
    /// let dir = tempfile::tempdir().unwrap();
    /// let alloc = SlotAllocator::new(dir.path(), "repo", 100);
    /// let wt = dir.path().join("wt-gone");
    /// std::fs::create_dir_all(&wt).unwrap();
    /// alloc.allocate(&wt, "feat", false, &[wt.clone()]).unwrap();
    /// std::fs::remove_dir_all(&wt).unwrap();
    /// let reclaimed = alloc.reclaim_vanished(&[]).unwrap();
    /// assert_eq!(reclaimed, vec![1]);
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn reclaim_vanished(&self, live_worktrees: &[PathBuf]) -> WtResult<Vec<u32>> {
        Ok(self
            .reclaim_vanished_records(live_worktrees)?
            .into_iter()
            .map(|r| r.slot)
            .collect())
    }

    fn lock_state(&self, path: &Path) -> WtResult<(bool, bool)> {
        match self.state_path.parent().and_then(Path::parent) {
            Some(c) => crate::lease::inspect_worktree_lock_state_readonly(c, path),
            None => Ok((false, false)),
        }
    }
    pub(crate) fn reclaim_vanished_records(
        &self,
        live_worktrees: &[PathBuf],
    ) -> WtResult<Vec<SlotRecord>> {
        let _guard = self.acquire_lock()?;
        let mut state = self.load_unlocked()?;
        let live_set: BTreeSet<PathBuf> = live_worktrees
            .iter()
            .map(|p| canonicalize_with_parents(p))
            .collect();
        let mut reclaimed = Vec::new();
        for rec in std::mem::take(&mut state.allocations) {
            if ((live_set.is_empty() || live_set.contains(&rec.path)) && rec.path.exists())
                || self.lock_state(&rec.path)?.0
            {
                state.allocations.push(rec)
            } else {
                reclaimed.push(rec)
            }
        }
        if !reclaimed.is_empty() {
            self.save_unlocked(&state)?;
        }
        Ok(reclaimed)
    }

    /// Return all currently persisted [`SlotRecord`] entries.
    ///
    /// ```
    /// use vibe_wt::slots::SlotAllocator;
    ///
    /// let dir = tempfile::tempdir().unwrap();
    /// let alloc = SlotAllocator::new(dir.path(), "repo", 100);
    /// assert!(alloc.list().unwrap().is_empty());
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn list(&self) -> WtResult<Vec<SlotRecord>> {
        let _guard = self.acquire_lock()?;
        Ok(self.load_unlocked()?.allocations)
    }

    /// Derive deterministic [`SlotEnvVars`] for `record` and `base_branch`.
    ///
    /// ```
    /// use std::path::PathBuf;
    /// use vibe_wt::slots::{SlotAllocator, SlotRecord};
    ///
    /// let alloc = SlotAllocator::new(PathBuf::from("/repo/.git").as_path(), "My App", 100);
    /// let rec = SlotRecord { slot: 3, path: PathBuf::from("/ws/x"), branch: "x".into(), is_primary: false };
    /// let env = alloc.env_vars_for(&rec, "main");
    /// assert_eq!(env.vwt_port_offset, 300);
    /// assert_eq!(env.compose_project_name, "my-app-wt-3");
    /// ```
    #[must_use]
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn env_vars_for(&self, record: &SlotRecord, base_branch: &str) -> SlotEnvVars {
        SlotEnvVars {
            vwt_slot: record.slot,
            vwt_port_offset: record.slot.saturating_mul(u32::from(self.port_stride)),
            compose_project_name: format!(
                "{}-wt-{}",
                sanitize_compose_token(&self.repo_name),
                record.slot
            ),
            vwt_base_branch: base_branch.to_owned(),
        }
    }

    /// Write `<worktree_path>/.env.vwt` containing the slot environment variables.
    ///
    /// ```
    /// use vibe_wt::slots::{SlotAllocator, SlotEnvVars};
    ///
    /// let dir = tempfile::tempdir().unwrap();
    /// let alloc = SlotAllocator::new(dir.path(), "demo", 100);
    /// let vars = SlotEnvVars {
    ///     vwt_slot: 1,
    ///     vwt_port_offset: 100,
    ///     compose_project_name: "demo-wt-1".into(),
    ///     vwt_base_branch: "main".into(),
    /// };
    /// let env_file = alloc.write_env_file(dir.path(), &vars).unwrap();
    /// assert!(std::fs::read_to_string(env_file).unwrap().contains("VWT_SLOT=1"));
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
    )]
    pub fn write_env_file(&self, worktree_path: &Path, vars: &SlotEnvVars) -> WtResult<PathBuf> {
        exact::write_env_file_with_hook(worktree_path, vars, || {})
    }

    fn acquire_lock(&self) -> WtResult<LockGuard> {
        if let Some(parent) = self.lock_path.parent() {
            fs::create_dir_all(parent).map_err(|err| WtError::io(parent, err))?;
        }
        let file = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(&self.lock_path)
            .map_err(|err| WtError::SlotLock {
                path: self.lock_path.clone(),
                source: err,
            })?;
        file.lock().map_err(|err| WtError::SlotLock {
            path: self.lock_path.clone(),
            source: err,
        })?;
        Ok(LockGuard(file))
    }

    pub(crate) fn list_unlocked(&self) -> WtResult<Vec<SlotRecord>> {
        Ok(self.load_unlocked()?.allocations)
    }
    fn load_unlocked(&self) -> WtResult<SlotState> {
        match fs::read_to_string(&self.state_path) {
            Ok(raw) => toml::from_str(&raw).map_err(|err| WtError::ConfigParse {
                path: self.state_path.clone(),
                message: err.to_string(),
            }),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(SlotState::default()),
            Err(err) => Err(WtError::io(&self.state_path, err)),
        }
    }

    fn save_unlocked(&self, state: &SlotState) -> WtResult<()> {
        if let Some(parent) = self.state_path.parent() {
            fs::create_dir_all(parent).map_err(|err| WtError::io(parent, err))?;
        }
        let encoded = toml::to_string_pretty(state).map_err(|err| WtError::ConfigSerialize {
            path: self.state_path.clone(),
            message: err.to_string(),
        })?;
        let tmp_path = self.state_path.with_extension("toml.tmp");
        fs::write(&tmp_path, encoded).map_err(|err| WtError::io(&tmp_path, err))?;
        fs::rename(&tmp_path, &self.state_path)
            .map_err(|err| WtError::io(&self.state_path, err))?;
        Ok(())
    }
}

struct LockGuard(File);

impl Drop for LockGuard {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

fn sanitize_compose_token(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('-');
    if trimmed.is_empty() {
        "vwt".to_owned()
    } else {
        trimmed.to_owned()
    }
}
