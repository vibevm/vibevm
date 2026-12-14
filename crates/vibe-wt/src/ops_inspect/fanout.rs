//! Per-parent launch history; each running row is bound to one lease incarnation.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use crate::{WtError, WtResult, canonicalize_with_parents, ops_promote::journal};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
};

/// Durable launch outcome.
/// ```
/// assert_ne!(vibe_wt::ops_inspect::AgentFanoutState::Running, vibe_wt::ops_inspect::AgentFanoutState::Interrupted);
/// ```
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AgentFanoutState {
    Running,
    Changed,
    UnchangedRemoved,
    Interrupted,
}
/// A run stores only the digest of its lease capability.
/// ```
/// let _ = std::mem::size_of::<vibe_wt::ops_inspect::AgentFanoutRecord>();
/// ```
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct AgentFanoutRecord {
    pub run_id: String,
    pub agent: String,
    pub parent_worktree_path: PathBuf,
    pub child_worktree_path: PathBuf,
    pub child_branch: String,
    pub child_place_id: Option<String>,
    pub owned_by_run: bool,
    pub launcher_pid: u32,
    pub lease_proof_sha256: String,
    pub state: AgentFanoutState,
    pub started_at_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished_at_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}
/// Counts and individual retained launch outcomes.
/// ```
/// assert_eq!(vibe_wt::ops_inspect::AgentFanoutSummary::default().running, 0);
/// ```
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct AgentFanoutSummary {
    pub running: usize,
    pub changed: usize,
    pub unchanged_removed: usize,
    pub interrupted: usize,
    pub runs: Vec<AgentFanoutRecord>,
}
/// Match a published lease without persisting its capability.
/// ```
/// assert_eq!(vibe_wt::ops_inspect::hash_lease_owner_proof("proof").len(), 64);
/// ```
pub fn hash_lease_owner_proof(proof: &str) -> String {
    format!("{:x}", Sha256::digest(proof.as_bytes()))
}
fn invalid(reason: impl ToString) -> WtError {
    WtError::InvalidInput {
        field: "agent fan-out".into(),
        reason: reason.to_string(),
    }
}
fn path(common: &Path, parent: &Path) -> PathBuf {
    let parent = canonicalize_with_parents(parent);
    let hash = format!(
        "{:x}",
        Sha256::digest(parent.as_os_str().as_encoded_bytes())
    );
    common
        .join("vwt/fanout")
        .join(format!("{}.json", &hash[..16]))
}
fn plain(path: &Path, dir: bool) -> WtResult<bool> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(WtError::io(path, e)),
        Ok(m) if m.file_type().is_symlink() || if dir { !m.is_dir() } else { !m.is_file() } => {
            Err(invalid("invalid fan-out ledger path"))
        }
        Ok(_) => Ok(true),
    }
}
fn load(common: &Path, file: &Path) -> WtResult<Vec<AgentFanoutRecord>> {
    if !plain(&common.join("vwt"), true)?
        || !plain(&common.join("vwt/fanout"), true)?
        || !plain(file, false)?
    {
        return Ok(vec![]);
    }
    let bytes = fs::read(file).map_err(|e| WtError::io(file, e))?;
    serde_json::from_slice(&bytes).map_err(invalid)
}
fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
fn reclassify(common: &Path, rows: &mut [AgentFanoutRecord]) -> WtResult<()> {
    for row in rows
        .iter_mut()
        .filter(|r| r.state == AgentFanoutState::Running)
    {
        let live = crate::lease::inspect_worktree_lease_readonly(common, &row.child_worktree_path)?;
        if !matches!(live, Some((ref rec, true)) if !row.lease_proof_sha256.is_empty() && rec.owner_proof_sha256.as_deref() == Some(row.lease_proof_sha256.as_str()))
        {
            row.state = AgentFanoutState::Interrupted;
            row.finished_at_ms = Some(now());
            row.detail = Some("launcher terminated without exit handler".into());
        }
    }
    Ok(())
}
fn update(
    common: &Path,
    parent: &Path,
    edit: impl FnOnce(&mut Vec<AgentFanoutRecord>) -> WtResult<()>,
) -> WtResult<()> {
    journal::dir(&common.join("vwt"))?;
    journal::dir(&common.join("vwt/fanout"))?;
    let file = path(common, parent);
    let lock = file.with_extension("lock");
    plain(&lock, false)?;
    let _guard = journal::lock(&lock)?;
    let mut rows = load(common, &file)?;
    reclassify(common, &mut rows)?;
    edit(&mut rows)?;
    if rows.len() > 256 {
        rows.drain(..rows.len() - 256);
    }
    journal::save(&file, &serde_json::to_vec(&rows).map_err(invalid)?)
}
/// Publish a launch under its parent ledger lock.
/// ```
/// let _ = vibe_wt::ops_inspect::record_agent_fanout_start;
/// ```
pub fn record_agent_fanout_start(common_dir: &Path, mut record: AgentFanoutRecord) -> WtResult<()> {
    record.parent_worktree_path = canonicalize_with_parents(&record.parent_worktree_path);
    let parent = record.parent_worktree_path.clone();
    update(common_dir, &parent, |rows| {
        if rows.iter().any(|r| r.run_id == record.run_id) {
            return Err(invalid("duplicate run ID"));
        }
        rows.push(record);
        Ok(())
    })
}
/// Publish terminal state before releasing the owning session guard.
/// ```
/// let _ = vibe_wt::ops_inspect::finish_agent_fanout_run;
/// ```
pub fn finish_agent_fanout_run(
    common_dir: &Path,
    parent_worktree: &Path,
    run_id: &str,
    state: AgentFanoutState,
    detail: Option<String>,
) -> WtResult<()> {
    if state == AgentFanoutState::Running {
        return Err(invalid("terminal state required"));
    }
    update(common_dir, parent_worktree, |rows| {
        let row = rows
            .iter_mut()
            .find(|r| r.run_id == run_id)
            .ok_or_else(|| invalid("unknown run ID"))?;
        row.state = state;
        row.detail = detail;
        row.finished_at_ms = Some(now());
        Ok(())
    })
}
/// Inspect liveness without repairing or creating the ledger.
/// ```
/// let d = tempfile::tempdir()?;
/// assert!(vibe_wt::ops_inspect::read_parent_fanout_summary_readonly(d.path(), d.path())?.is_none());
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn read_parent_fanout_summary_readonly(
    common_dir: &Path,
    parent_worktree: &Path,
) -> WtResult<Option<AgentFanoutSummary>> {
    crate::git::audit::without_preview_writes(|| {
        let mut runs = load(common_dir, &path(common_dir, parent_worktree))?;
        if runs.is_empty() {
            return Ok(None);
        }
        reclassify(common_dir, &mut runs)?;
        let mut result = AgentFanoutSummary::default();
        for row in &runs {
            match row.state {
                AgentFanoutState::Running => result.running += 1,
                AgentFanoutState::Changed => result.changed += 1,
                AgentFanoutState::UnchangedRemoved => result.unchanged_removed += 1,
                AgentFanoutState::Interrupted => result.interrupted += 1,
            }
        }
        result.runs = runs;
        Ok(Some(result))
    })
}
