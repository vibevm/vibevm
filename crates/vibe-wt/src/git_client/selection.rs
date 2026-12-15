specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);

use super::{invalid, relative, root, safe_path};
use crate::{RepoContext, WtError, WtResult};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};

/// Subtree checkbox state.
/// ```
/// let _ = vibe_wt::git_client::CheckState::Partial;
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckState {
    /// No selected leaves.
    Unchecked,
    /// Some selected leaves.
    Partial,
    /// All selected leaves.
    Checked,
}
/// Reserved inclusive line interval.
/// ```
/// let _ = vibe_wt::git_client::LineRange { start: 1, end: 2 };
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineRange {
    /// First line.
    pub start: usize,
    /// Last line.
    pub end: usize,
}
/// Reserved hunk selection; commits currently operate on whole leaves.
/// ```
/// let _ = vibe_wt::git_client::HunkSelection { hunk_index: 0, lines: None };
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HunkSelection {
    /// Zero-based hunk number.
    pub hunk_index: usize,
    /// Selected lines, or the whole hunk.
    pub lines: Option<Vec<LineRange>>,
}
/// Explicit inclusion and exclusion rules; initially nothing is selected.
/// ```
/// assert!(!vibe_wt::git_client::SelectionSet::default().is_selected("a"));
/// ```
#[derive(Debug, Clone, Default)]
pub struct SelectionSet {
    included: BTreeSet<String>,
    excluded: BTreeSet<String>,
    hunk_selections: BTreeMap<String, Vec<HunkSelection>>,
}
fn within(path: &str, parent: &str) -> bool {
    path == parent
        || path
            .strip_prefix(parent)
            .is_some_and(|s| s.starts_with('/'))
}
fn normalized(path: &str) -> Option<&str> {
    relative(path.trim_matches('/')).ok()
}
impl SelectionSet {
    /// Toggle a leaf or an entire subtree; malformed paths are ignored.
    /// ```
    /// let mut s = vibe_wt::git_client::SelectionSet::default();
    /// s.toggle_path("dir", true, &["dir/a".into()]);
    /// assert!(s.is_selected("dir/a"));
    /// ```
    pub fn toggle_path(&mut self, path: &str, is_dir: bool, all_leaf_paths: &[String]) {
        let Some(path) = normalized(path) else {
            return;
        };
        let checked =
            self.state_for_with_leaves(path, is_dir, all_leaf_paths) == CheckState::Checked;
        self.hunk_selections.retain(|p, _| !within(p, path));
        self.included.retain(|p| !within(p, path));
        self.excluded.retain(|p| !within(p, path));
        if checked {
            self.excluded.insert(path.into());
        } else {
            self.included.insert(path.into());
        }
        // Collapse a fully unchecked known subtree, so the rule-only checkbox
        // agrees with the exact finite inventory after its last leaf is toggled.
        let empty: Vec<_> = self
            .included
            .iter()
            .filter(|p| {
                let leaves: Vec<_> = all_leaf_paths
                    .iter()
                    .filter(|leaf| within(leaf, p))
                    .collect();
                !leaves.is_empty() && leaves.iter().all(|leaf| !self.is_selected(leaf))
            })
            .cloned()
            .collect();
        for parent in empty {
            self.included.retain(|p| !within(p, &parent));
            self.excluded.retain(|p| !within(p, &parent));
            self.excluded.insert(parent);
        }
    }
    /// Select exactly the supplied paths.
    /// ```
    /// let mut s = vibe_wt::git_client::SelectionSet::default();
    /// s.select_all(&["a".into()]); assert!(s.is_selected("a"));
    /// ```
    pub fn select_all(&mut self, paths: &[String]) {
        self.clear_all();
        self.included.extend(
            paths
                .iter()
                .filter_map(|s| normalized(s).map(str::to_owned)),
        );
    }
    /// Clear path and reserved hunk selection.
    /// ```
    /// vibe_wt::git_client::SelectionSet::default().clear_all();
    /// ```
    pub fn clear_all(&mut self) {
        self.included.clear();
        self.excluded.clear();
        self.hunk_selections.clear();
    }
    /// Evaluate the most specific rule for a leaf.
    /// ```
    /// assert!(!vibe_wt::git_client::SelectionSet::default().is_selected("a"));
    /// ```
    pub fn is_selected(&self, leaf_path: &str) -> bool {
        let Some(path) = normalized(leaf_path) else {
            return false;
        };
        let inc = self
            .included
            .iter()
            .filter(|p| within(path, p))
            .map(String::len)
            .max();
        let exc = self
            .excluded
            .iter()
            .filter(|p| within(path, p))
            .map(String::len)
            .max();
        inc.is_some() && inc > exc
    }
    /// Infer state from rules; use the leaf-aware API for an exact finite tree.
    /// ```
    /// use vibe_wt::git_client::{SelectionSet, CheckState};
    /// assert_eq!(SelectionSet::default().state_for("dir", true), CheckState::Unchecked);
    /// ```
    pub fn state_for(&self, path: &str, is_dir: bool) -> CheckState {
        let Some(path) = normalized(path) else {
            return CheckState::Unchecked;
        };
        if self
            .hunk_selections
            .iter()
            .any(|(p, h)| !h.is_empty() && (p == path || is_dir && within(p, path)))
        {
            return CheckState::Partial;
        }
        let selected = self.is_selected(path);
        if is_dir
            && (self
                .included
                .iter()
                .any(|p| p != path && within(p, path) && self.is_selected(p))
                && !selected
                || self
                    .excluded
                    .iter()
                    .any(|p| p != path && within(p, path) && !self.is_selected(p))
                    && selected)
        {
            CheckState::Partial
        } else if selected {
            CheckState::Checked
        } else {
            CheckState::Unchecked
        }
    }
    /// Evaluate the exact state over known descendants.
    /// ```
    /// let _ = vibe_wt::git_client::SelectionSet::state_for_with_leaves;
    /// ```
    pub fn state_for_with_leaves(
        &self,
        path: &str,
        is_dir: bool,
        all_leaf_paths: &[String],
    ) -> CheckState {
        let Some(path) = normalized(path) else {
            return CheckState::Unchecked;
        };
        if !is_dir {
            return self.state_for(path, false);
        }
        let leaves: Vec<_> = all_leaf_paths.iter().filter(|p| within(p, path)).collect();
        if leaves.is_empty() {
            return self.state_for(path, true);
        }
        if leaves.iter().any(|p| {
            self.hunk_selections
                .get(p.as_str())
                .is_some_and(|h| !h.is_empty())
        }) {
            return CheckState::Partial;
        }
        let count = leaves.iter().filter(|p| self.is_selected(p)).count();
        if count == 0 {
            CheckState::Unchecked
        } else if count == leaves.len() {
            CheckState::Checked
        } else {
            CheckState::Partial
        }
    }
    /// Resolve only exact candidate leaves, never directory selection rules.
    /// ```
    /// let s = vibe_wt::git_client::SelectionSet::default();
    /// assert!(s.resolve_selected_paths(&["a".into()]).is_empty());
    /// ```
    pub fn resolve_selected_paths<'a>(&self, candidates: &'a [String]) -> Vec<&'a str> {
        candidates
            .iter()
            .filter(|p| {
                relative(p).is_ok()
                    && (self.is_selected(p)
                        || self
                            .hunk_selections
                            .get(p.as_str())
                            .is_some_and(|h| !h.is_empty()))
            })
            .filter(|p| !candidates.iter().any(|q| q != *p && within(q, p)))
            .map(String::as_str)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }
    /// Count only changed raw lines, honoring hunk precedence over file rules.
    /// ```
    /// let _ = vibe_wt::git_client::SelectionSet::state_for_raw_hunks;
    /// ```
    pub fn state_for_raw_hunks(&self, rel_path: &str, hunks: &[super::RawHunk]) -> CheckState {
        let Some(selections) = self.hunk_selections.get(rel_path).filter(|h| !h.is_empty()) else {
            return self.state_for(rel_path, false);
        };
        let (mut total, mut selected) = (0, 0);
        for h in hunks {
            for (i, l) in h
                .lines
                .iter()
                .enumerate()
                .filter(|(_, l)| l.kind != super::RawLineKind::Context)
            {
                let _ = l;
                total += 1;
                selected += usize::from(selections.iter().any(|s| {
                    s.hunk_index == h.hunk_index
                        && s.lines
                            .as_ref()
                            .is_none_or(|rs| rs.iter().any(|r| r.start <= i && i <= r.end))
                }));
            }
        }
        if selected == 0 {
            CheckState::Unchecked
        } else if selected == total {
            CheckState::Checked
        } else {
            CheckState::Partial
        }
    }
    /// Store a reserved hunk selection, replacing the same hunk index.
    /// ```
    /// let mut s = vibe_wt::git_client::SelectionSet::default();
    /// s.select_hunk("a", vibe_wt::git_client::HunkSelection { hunk_index: 0, lines: None });
    /// ```
    pub fn select_hunk(&mut self, path: &str, selection: HunkSelection) {
        if let Some(path) = normalized(path) {
            let hunks = self.hunk_selections.entry(path.into()).or_default();
            hunks.retain(|h| h.hunk_index != selection.hunk_index);
            hunks.push(selection);
            hunks.sort_by_key(|h| h.hunk_index);
        }
    }
    /// Clear reserved selections for one path.
    /// ```
    /// vibe_wt::git_client::SelectionSet::default().clear_hunks("a");
    /// ```
    pub fn clear_hunks(&mut self, path: &str) {
        if let Some(path) = normalized(path) {
            self.hunk_selections.remove(path);
        }
    }
    /// Reserved selections indexed by normalized relative path.
    /// ```
    /// assert!(vibe_wt::git_client::SelectionSet::default().hunk_selections().is_empty());
    /// ```
    pub fn hunk_selections(&self) -> &BTreeMap<String, Vec<HunkSelection>> {
        &self.hunk_selections
    }
}

/// Published commit and its exact selected leaves.
/// ```
/// let _: Option<vibe_wt::git_client::SelectiveCommitReport> = None;
/// ```
#[derive(Debug, Clone)]
pub struct SelectiveCommitReport {
    /// New commit identifier.
    pub commit_oid: String,
    /// Sorted unique committed paths.
    pub committed_paths: Vec<String>,
}
/// Deterministic transaction failure injection for recovery witnesses.
/// ```
/// let _ = vibe_wt::git_client::SelectiveCommitFailpoint::None;
/// ```
#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectiveCommitFailpoint {
    /// Normal publication.
    None,
    /// Offline real-index preparation failed.
    AfterFirstTempIndexOp,
    /// HEAD advanced but index has not been published.
    BeforeAtomicIndexRename,
}
/// Commit whole selected leaves while preserving unrelated staging.
/// ```
/// let _ = vibe_wt::git_client::commit_selected_changes;
/// ```
pub fn commit_selected_changes(
    worktree_root: &Path,
    selection: &SelectionSet,
    candidates: &[String],
    message: &str,
) -> WtResult<SelectiveCommitReport> {
    commit_selected_changes_with_failpoint(
        worktree_root,
        selection,
        candidates,
        message,
        SelectiveCommitFailpoint::None,
    )
}
struct IndexLock {
    path: PathBuf,
    owned: bool,
}
impl Drop for IndexLock {
    fn drop(&mut self) {
        if self.owned {
            let _ = fs::remove_file(&self.path);
        }
    }
}
fn command(root: &Path, index: Option<&Path>, args: &[&str]) -> WtResult<Vec<u8>> {
    let env = index
        .map(|p| vec![("GIT_INDEX_FILE", p.as_os_str())])
        .unwrap_or_default();
    let mut full = vec!["--no-optional-locks", "--literal-pathspecs"];
    full.extend_from_slice(args);
    let out = crate::run_git(root, &full, &env, None)?;
    if out.success {
        Ok(out.stdout)
    } else {
        Err(WtError::Git {
            args: full.join(" "),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
            code: out.status_code,
        })
    }
}
fn text(raw: Vec<u8>) -> WtResult<String> {
    Ok(String::from_utf8(raw).map_err(invalid)?.trim().into())
}

/// Exercise a transaction boundary with an explicit injected failure.
/// ```
/// let _ = vibe_wt::git_client::commit_selected_changes_with_failpoint;
/// ```
#[doc(hidden)]
pub fn commit_selected_changes_with_failpoint(
    worktree_root: &Path,
    selection: &SelectionSet,
    candidates: &[String],
    message: &str,
    failpoint: SelectiveCommitFailpoint,
) -> WtResult<SelectiveCommitReport> {
    if message.trim().is_empty() {
        return Err(invalid("commit message must not be empty"));
    }
    if !selection.hunk_selections.is_empty() {
        return Err(invalid("hunk commits are reserved; select whole files"));
    }
    let selected = selection.resolve_selected_paths(candidates);
    if selected.is_empty() {
        return Err(invalid("no selected leaf paths"));
    }
    let repo = RepoContext::discover(worktree_root)?;
    let root = root(&repo)?;
    for path in &selected {
        relative(path)?;
        let p = safe_path(&root, path)?;
        match fs::symlink_metadata(&p) {
            Ok(m) if m.is_dir() => return Err(invalid("directory prefixes cannot be committed")),
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(WtError::io(p, e)),
            _ => (),
        }
    }
    let admin = crate::ops_remove::gates::resolve_worktree_git_dir(&repo, &root)?;
    let lock_path = admin.join("index.lock");
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&lock_path)
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                invalid("git index is locked (index.lock exists)")
            } else {
                WtError::io(&lock_path, e)
            }
        })?;
    let mut lock = IndexLock {
        path: lock_path.clone(),
        owned: true,
    };
    let old = super::optional_git(&repo, &root, &["rev-parse", "--verify", "HEAD"])?;
    // Missing working directories can still name whole tracked subtrees.
    for path in &selected {
        let listing = command(&root, None, &["ls-files", "-z", "--", path])?;
        if listing
            .split(|b| *b == 0)
            .filter(|b| !b.is_empty())
            .any(|p| p != path.as_bytes())
        {
            return Err(invalid("directory prefixes cannot be committed"));
        }
    }
    let index = admin.join("index");
    let existed = index.try_exists().map_err(|e| WtError::io(&index, e))?;
    let tmp = tempfile::tempdir().map_err(|e| WtError::io(&admin, e))?;
    let commit_index = tmp.path().join("commit.index");
    command(
        &root,
        Some(&commit_index),
        &["read-tree", old.as_deref().unwrap_or("--empty")],
    )?;
    let mut args = vec!["add", "-A", "--"];
    args.extend_from_slice(&selected);
    command(&root, Some(&commit_index), &args)?;
    let tree = text(command(&root, Some(&commit_index), &["write-tree"])?)?;
    let name =
        text(command(&root, None, &["config", "user.name"]).unwrap_or_else(|_| b"vwt".to_vec()))?;
    let email = text(
        command(&root, None, &["config", "user.email"])
            .unwrap_or_else(|_| b"vwt@localhost".to_vec()),
    )?;
    let name_config = format!("user.name={name}");
    let email_config = format!("user.email={email}");
    let mut args = vec![
        "-c",
        &name_config,
        "-c",
        &email_config,
        "commit-tree",
        &tree,
    ];
    if let Some(oid) = &old {
        args.extend(["-p", oid]);
    }
    args.extend(["-m", message]);
    let new = text(command(&root, Some(&commit_index), &args)?)?;
    let next = tmp.path().join("next_real.index");
    if existed {
        fs::copy(&index, &next).map_err(|e| WtError::io(&index, e))?;
    } else {
        command(&root, Some(&next), &["read-tree", "--empty"])?;
    }
    let mut args = vec!["ls-tree", "-r", "--name-only", "-z", &new, "--"];
    args.extend_from_slice(&selected);
    let listing = command(&root, None, &args)?;
    let present: BTreeSet<_> = listing
        .split(|b| *b == 0)
        .filter(|b| !b.is_empty())
        .map(|b| std::str::from_utf8(b).map_err(invalid))
        .collect::<WtResult<_>>()?;
    let (keep, delete): (Vec<_>, Vec<_>) =
        selected.iter().copied().partition(|p| present.contains(p));
    if !keep.is_empty() {
        let mut args = vec!["reset", "--mixed", &new, "--"];
        args.extend(keep);
        command(&root, Some(&next), &args)?;
    }
    if failpoint == SelectiveCommitFailpoint::AfterFirstTempIndexOp {
        return Err(invalid("injected offline index preparation failure"));
    }
    if !delete.is_empty() {
        let mut args = vec!["rm", "--cached", "--ignore-unmatch", "--"];
        args.extend(delete);
        command(&root, Some(&next), &args)?;
    }
    let bytes = fs::read(&next).map_err(|e| WtError::io(&next, e))?;
    file.write_all(&bytes)
        .and_then(|_| file.flush())
        .and_then(|_| file.sync_all())
        .map_err(|e| WtError::io(&lock_path, e))?;
    drop(file);
    let zero = "0".repeat(new.len());
    command(
        &root,
        None,
        &["update-ref", "HEAD", &new, old.as_deref().unwrap_or(&zero)],
    )?;
    let publication = if failpoint == SelectiveCommitFailpoint::BeforeAtomicIndexRename {
        Err(invalid("injected index publication failure"))
    } else {
        fs::rename(&lock_path, &index).map_err(|e| WtError::io(&index, e))
    };
    if let Err(e) = publication {
        let rollback = if let Some(old) = &old {
            command(&root, None, &["update-ref", "HEAD", old, &new])
        } else {
            command(&root, None, &["update-ref", "-d", "HEAD", &new])
        };
        return Err(invalid(if rollback.is_ok() {
            format!("{e}; HEAD and index restored to exact pre-call state")
        } else {
            format!(
                "{e}; HEAD could not be rolled back because it moved concurrently; old_oid={}, new_oid={new}",
                old.as_deref().unwrap_or(&zero)
            )
        }));
    }
    lock.owned = false;
    Ok(SelectiveCommitReport {
        commit_oid: new,
        committed_paths: selected.into_iter().map(str::to_owned).collect(),
    })
}
