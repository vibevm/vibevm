//! Independent filesystem, index and preservation expectations for release checks.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::invalid;
use crate::{RepoContext, WtError, WtResult};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

/// A no-follow filesystem observation.
/// ```
/// use vibe_wt::family::WorktreeEntryKind;
/// assert_eq!(WorktreeEntryKind::Directory, WorktreeEntryKind::Directory);
/// ```
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum WorktreeEntryKind {
    RegularFile { executable: bool, bytes: Vec<u8> },
    Directory,
    Symlink { target: PathBuf },
}
/// Filesystem bytes and kinds, independent of Git status.
/// ```
/// assert!(vibe_wt::family::WorktreeTreeOracle::default().entries.is_empty());
/// ```
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct WorktreeTreeOracle {
    pub entries: BTreeMap<String, WorktreeEntryKind>,
}
/// Capture everything except the root Git administrative entry.
/// ```
/// let d = tempfile::tempdir()?;
/// assert!(vibe_wt::family::capture_worktree_oracle(d.path())?.entries.is_empty());
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn capture_worktree_oracle(worktree_root: &Path) -> WtResult<WorktreeTreeOracle> {
    let mut oracle = WorktreeTreeOracle::default();
    walk(worktree_root, "", &mut oracle)?;
    Ok(oracle)
}
fn walk(root: &Path, prefix: &str, oracle: &mut WorktreeTreeOracle) -> WtResult<()> {
    let mut entries = fs::read_dir(root)
        .map_err(|e| WtError::io(root, e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| WtError::io(root, e))?;
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| invalid("non-UTF8 oracle path"))?;
        if prefix.is_empty() && name == ".git" {
            continue;
        }
        let key = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}/{name}")
        };
        let path = entry.path();
        let meta = fs::symlink_metadata(&path).map_err(|e| WtError::io(&path, e))?;
        let kind = if vibe_reflink::is_symlink_or_junction(&meta) {
            WorktreeEntryKind::Symlink {
                target: fs::read_link(&path).map_err(|e| WtError::io(&path, e))?,
            }
        } else if meta.is_dir() {
            walk(&path, &key, oracle)?;
            WorktreeEntryKind::Directory
        } else if meta.is_file() {
            #[cfg(unix)]
            let executable = {
                use std::os::unix::fs::PermissionsExt;
                meta.permissions().mode() & 0o111 != 0
            };
            #[cfg(not(unix))]
            let executable = false;
            WorktreeEntryKind::RegularFile {
                executable,
                bytes: fs::read(&path).map_err(|e| WtError::io(&path, e))?,
            }
        } else {
            return Err(invalid(format!("special oracle entry {}", path.display())));
        };
        oracle.entries.insert(key, kind);
    }
    Ok(())
}
/// One Git index stage, including its independent blob bytes.
/// ```
/// let _: Option<vibe_wt::family::IndexStageEntry> = None;
/// ```
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IndexStageEntry {
    pub mode: String,
    pub stage: u8,
    pub oid: String,
    pub bytes: Option<Vec<u8>>,
}
/// A read-only index snapshot, including unresolved merge stages.
/// ```
/// assert!(vibe_wt::family::WorktreeIndexOracle::default().entries.is_empty());
/// ```
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct WorktreeIndexOracle {
    pub entries: BTreeMap<(String, u8), IndexStageEntry>,
}
pub(super) fn git_bytes(root: &Path, args: &[&str]) -> WtResult<Vec<u8>> {
    let out = crate::git::run_git(root, args, &[], None)?;
    if !out.success {
        return Err(WtError::Git {
            args: args.join(" "),
            stderr: String::from_utf8_lossy(&out.stderr).into(),
            code: out.status_code,
        });
    }
    Ok(out.stdout)
}
/// Read index stages without refreshing or writing an index or tree object.
/// ```no_run
/// let r = vibe_wt::RepoContext::discover(std::path::Path::new("/repo"))?;
/// let _ = vibe_wt::family::capture_index_oracle(&r, std::path::Path::new("/repo"))?;
/// # Ok::<(), vibe_wt::WtError>(())
/// ```
pub fn capture_index_oracle(
    repo: &RepoContext,
    worktree_root: &Path,
) -> WtResult<WorktreeIndexOracle> {
    crate::git::audit::without_preview_writes(|| {
        let raw = git_bytes(
            worktree_root,
            &["--no-optional-locks", "ls-files", "--stage", "-z"],
        )?;
        let mut oracle = WorktreeIndexOracle::default();
        for record in raw.split(|b| *b == 0).filter(|r| !r.is_empty()) {
            let text = std::str::from_utf8(record).map_err(|e| invalid(e.to_string()))?;
            let (header, path) = text
                .split_once('\t')
                .ok_or_else(|| invalid("malformed index record"))?;
            let parts: Vec<_> = header.split(' ').collect();
            if parts.len() != 3 {
                return Err(invalid("malformed index header"));
            }
            let stage: u8 = parts[2]
                .parse()
                .map_err(|_| invalid("invalid index stage"))?;
            if stage > 3 {
                return Err(invalid("invalid index stage"));
            }
            let bytes = if matches!(parts[0], "100644" | "100755" | "120000") {
                Some(git_bytes(
                    &repo.git_common_dir,
                    &[
                        "--no-optional-locks",
                        "--git-dir=.",
                        "cat-file",
                        "blob",
                        parts[1],
                    ],
                )?)
            } else {
                None
            };
            oracle.entries.insert(
                (path.into(), stage),
                IndexStageEntry {
                    mode: parts[0].into(),
                    oid: parts[1].into(),
                    stage,
                    bytes,
                },
            );
        }
        Ok(oracle)
    })
}
/// Expected private entry kind and payload.
/// ```
/// let _ = vibe_wt::family::ExpectedShelfEntry::Deleted;
/// ```
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ExpectedShelfEntry {
    RegularFile { executable: bool, bytes: Vec<u8> },
    Symlink { target: String },
    Deleted,
}
/// Three independently expected shelf layers.
/// ```
/// let _: Option<vibe_wt::family::ExpectedShelfState> = None;
/// ```
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExpectedShelfState {
    pub branch_full_ref: String,
    pub shelf_id: String,
    pub expected_staged: Vec<(String, ExpectedShelfEntry)>,
    pub expected_working: Vec<(String, ExpectedShelfEntry)>,
    pub expected_untracked: Vec<(String, ExpectedShelfEntry)>,
}
/// Controlled resource evidence; observing it never runs the resource commands.
/// ```
/// let _: Option<vibe_wt::family::ExpectedResourceObservation> = None;
/// ```
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExpectedResourceObservation {
    pub name: String,
    pub state_file: PathBuf,
    pub expected_state_bytes: Vec<u8>,
    pub events_log_file: PathBuf,
    pub expected_events_bytes: Vec<u8>,
}
/// Optional constraints on a physical place, independent of its branch.
/// ```
/// assert!(vibe_wt::family::ExpectedPlaceState::default().expected_lease.is_none());
/// ```
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ExpectedPlaceState {
    pub place_id: String,
    pub expected_slot: Option<u32>,
    pub expected_lease: Option<Option<crate::lease::AgentLeaseRecord>>,
    pub require_sleeping: Option<bool>,
    pub expected_lifetime: Option<Option<crate::lifetime::WorktreeLifetimeRecord>>,
    pub expected_resources: Vec<ExpectedResourceObservation>,
    pub must_exist_ignored_paths: Vec<String>,
    pub expected_index: Option<WorktreeIndexOracle>,
    pub expected_oracle: Option<WorktreeTreeOracle>,
}
/// Explicit release expectations; absent constraints are not inferred.
/// ```
/// assert!(!vibe_wt::family::SevenInvariantExpectations::default().allow_pending_family_ops);
/// ```
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SevenInvariantExpectations {
    pub must_reach_oids: Vec<String>,
    pub forbidden_git_object_substrings: Vec<Vec<u8>>,
    pub expected_shelves: Vec<ExpectedShelfState>,
    pub expected_places: Vec<ExpectedPlaceState>,
    pub allowed_leak_classes: Vec<crate::ops_inspect::LeakClass>,
    pub allow_pending_family_ops: bool,
}
/// Counts from one successful complete verification.
/// ```
/// let _: Option<vibe_wt::family::SevenInvariantReport> = None;
/// ```
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SevenInvariantReport {
    pub checked_commits: usize,
    pub scanned_git_objects: usize,
    pub verified_shelves: usize,
    pub verified_places: usize,
    pub verified_branches: usize,
    pub verified_slots: usize,
    pub verified_indexes: usize,
    pub verified_oracles: usize,
}

use super::{PlaceRecord, seven_invariants_check::tag};
pub(super) fn dangling(root: &Path, top: bool, id: &str) -> WtResult<()> {
    let mut entries = fs::read_dir(root)
        .map_err(|e| tag(3, e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| tag(3, e))?;
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        if top && entry.file_name() == ".git" {
            continue;
        }
        let p = entry.path();
        let m = fs::symlink_metadata(&p).map_err(|e| tag(3, e))?;
        if vibe_reflink::is_symlink_or_junction(&m) {
            match fs::metadata(&p) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    return Err(tag(
                        3,
                        format!("dangling symlink in place {id}: {}", p.display()),
                    ));
                }
                Err(e) => return Err(tag(3, e)),
                _ => (),
            }
        } else if m.is_dir() {
            dangling(&p, false, id)?;
        }
    }
    Ok(())
}
pub(super) fn resources(
    repo: &crate::RepoContext,
    env: &crate::WtEnv,
    p: &PlaceRecord,
    ep: &ExpectedPlaceState,
) -> WtResult<()> {
    if ep.expected_resources.is_empty() {
        return Ok(());
    }
    let cfg = crate::ResolvedConfig::load(repo, Some(Path::new(&p.path)), env, &Default::default())
        .map_err(|e| tag(5, e))?;
    for r in &ep.expected_resources {
        if !cfg.resources.iter().any(|a| a.name == r.name) {
            return Err(tag(
                5,
                format!("declared resource `{}` missing in place {}", r.name, p.id),
            ));
        }
        for (file, bytes, label) in [
            (&r.state_file, &r.expected_state_bytes, "state"),
            (
                &r.events_log_file,
                &r.expected_events_bytes,
                "invocation log",
            ),
        ] {
            let failure = || {
                tag(
                    5,
                    format!(
                        "resource {label} mismatch for `{}` in place {}",
                        r.name, p.id
                    ),
                )
            };
            let m = fs::symlink_metadata(file).map_err(|_| failure())?;
            if !m.is_file()
                || vibe_reflink::is_symlink_or_junction(&m)
                || fs::read(file).map_err(|_| failure())? != *bytes
            {
                return Err(failure());
            }
        }
    }
    Ok(())
}
