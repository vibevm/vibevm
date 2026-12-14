//! Atomic snapshots of failed releases. Never hold the writer lock across a command.
#![deny(unsafe_code)]
use crate::error::{WtError, WtResult};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

/// The original context and command, bound to one revision of a failed release.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
/// ```
/// let _: Option<vibe_wt::hooks::unreleased::UnreleasedResourceRecord> = None;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct UnreleasedResourceRecord {
    pub id: String,
    #[serde(default)]
    pub revision_nonce: u64,
    pub name: String,
    pub repo_name: String,
    pub repo_root: PathBuf,
    pub worktree_path: PathBuf,
    pub branch: String,
    pub target_branch: Option<String>,
    pub slot: Option<u32>,
    pub port_offset: Option<u32>,
    pub raw_down_template: String,
    /// Absent only when rendering itself failed. Recovery requires fresh consent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rendered_down: Option<String>,
    pub failed_at_epoch_secs: u64,
    pub exit_code: Option<i32>,
    pub error_detail: String,
}
#[derive(Serialize, Deserialize)]
struct Ledger {
    schema: u32,
    entries: Vec<UnreleasedResourceRecord>,
}
fn read(dir: &Path) -> WtResult<Vec<UnreleasedResourceRecord>> {
    let path = dir.join("unreleased.json");
    let bytes = match fs::read(&path) {
        Ok(b) => b,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(WtError::io(path, e)),
    };
    let doc: Ledger = serde_json::from_slice(&bytes).map_err(|e| WtError::ConfigParse {
        path: path.clone(),
        message: e.to_string(),
    })?;
    if doc.schema != 1 {
        return Err(WtError::ConfigParse {
            path,
            message: "unknown unreleased resource schema".into(),
        });
    }
    Ok(doc.entries)
}
/// Read an atomic snapshot without provisioning the directory or lock.
/// ```
/// let _ = vibe_wt::hooks::unreleased::list_unreleased_readonly;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn list_unreleased_readonly(git_common_dir: &Path) -> WtResult<Vec<UnreleasedResourceRecord>> {
    crate::git::audit::without_preview_writes(|| read(&git_common_dir.join("vwt/resources")))
}
/// All positive slots are quarantined independently of their former paths.
/// ```
/// let _ = vibe_wt::hooks::unreleased::quarantined_slots;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn quarantined_slots(git_common_dir: &Path) -> WtResult<BTreeSet<u32>> {
    Ok(read(&git_common_dir.join("vwt/resources"))?
        .into_iter()
        .filter_map(|r| r.slot)
        .filter(|s| *s > 0)
        .collect())
}
fn update(
    common: &Path,
    change: impl FnOnce(&mut Vec<UnreleasedResourceRecord>) -> WtResult<bool>,
) -> WtResult<bool> {
    let dir = common.join("vwt/resources");
    fs::create_dir_all(&dir).map_err(|e| WtError::io(&dir, e))?;
    let path = dir.join("unreleased.json");
    let io = |e| WtError::io(&path, e);
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(dir.join("unreleased.lock"))
        .map_err(io)?;
    lock.lock().map_err(io)?;
    let mut entries = read(&dir)?;
    if !change(&mut entries)? {
        return Ok(false);
    }
    let mut tmp = tempfile::NamedTempFile::new_in(&dir).map_err(io)?;
    serde_json::to_writer(&mut tmp, &Ledger { schema: 1, entries }).map_err(|e| io(e.into()))?;
    tmp.as_file().sync_all().map_err(io)?;
    tmp.persist(&path).map_err(|e| io(e.error))?;
    Ok(true)
}
/// Replace by stable id, advancing even an otherwise identical replay.
/// ```
/// let _ = vibe_wt::hooks::unreleased::record_unreleased;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn record_unreleased(
    git_common_dir: &Path,
    mut entry: UnreleasedResourceRecord,
) -> WtResult<UnreleasedResourceRecord> {
    static LAST: AtomicU64 = AtomicU64::new(0);
    update(git_common_dir, |entries| {
        let max = entries.iter().map(|r| r.revision_nonce).max().unwrap_or(0);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos() as u64;
        let next = |last: u64| last.max(max).checked_add(1).map(|n| n.max(nanos));
        let previous = LAST
            .try_update(Ordering::Relaxed, Ordering::Relaxed, next)
            .map_err(|_| WtError::InvalidInput {
                field: "resource".into(),
                reason: "revision counter exhausted".into(),
            })?;
        entry.revision_nonce = nanos.max(previous.max(max) + 1);
        if let Some(old) = entries.iter_mut().find(|r| r.id == entry.id) {
            *old = entry.clone();
        } else {
            entries.push(entry.clone());
        }
        Ok(true)
    })?;
    Ok(entry)
}
/// Clear only the complete snapshot used to execute a successful retry.
/// ```
/// let _ = vibe_wt::hooks::unreleased::remove_unreleased_matching;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn remove_unreleased_matching(
    git_common_dir: &Path,
    expected: &UnreleasedResourceRecord,
) -> WtResult<bool> {
    update(git_common_dir, |entries| {
        let Some(index) = entries.iter().position(|r| r == expected) else {
            return Ok(false);
        };
        entries.remove(index);
        Ok(true)
    })
}
/// Exact ids precede unique names, then numeric slot selectors.
/// ```
/// let _ = vibe_wt::hooks::unreleased::resolve_unreleased_selector;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn resolve_unreleased_selector(
    git_common_dir: &Path,
    selector: &str,
) -> WtResult<UnreleasedResourceRecord> {
    let entries = list_unreleased_readonly(git_common_dir)?;
    let slot = selector
        .strip_prefix("slot:")
        .unwrap_or(selector)
        .parse::<u32>()
        .ok();
    for tier in 0..3 {
        let mut matches = entries.iter().filter(|r| match tier {
            0 => r.id == selector,
            1 => r.name == selector,
            _ => slot.is_some() && r.slot == slot,
        });
        if let Some(r) = matches.next() {
            if matches.next().is_none() {
                return Ok(r.clone());
            }
            break;
        }
    }
    Err(WtError::InvalidInput {
        field: "resource".into(),
        reason: format!(
            "missing or ambiguous resource {selector:?}; select an id from `vwt resources status`"
        ),
    })
}

pub(super) fn failure(
    ctx: &super::HookContext,
    s: &crate::config::ResourceSpec,
    rendered_down: Option<String>,
    error: WtError,
) -> UnreleasedResourceRecord {
    static IDS: AtomicU64 = AtomicU64::new(0);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let nonce =
        (u128::from(std::process::id()) << 64) | u128::from(IDS.fetch_add(1, Ordering::Relaxed));
    let slot = ctx.slot.map_or_else(|| "none".into(), |n| n.to_string());
    let name = s.name.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
    let error_detail = match &error {
        WtError::HookFailed {
            phase,
            command,
            code,
        } => format!(
            "{phase} hook `{command}` failed ({})",
            crate::display::format_exit_code(*code)
        ),
        other => crate::display::sanitize_legacy_exit_text(&other.to_string()),
    };
    UnreleasedResourceRecord {
        id: format!("res-{slot}-{name}-{}-{nonce}", now.as_nanos()),
        revision_nonce: 0,
        name: s.name.clone(),
        repo_name: ctx.repo.clone(),
        repo_root: ctx.repo_root.clone(),
        worktree_path: ctx.worktree_path.clone(),
        branch: ctx.branch.clone(),
        target_branch: ctx.target_branch.clone(),
        slot: ctx.slot,
        port_offset: ctx.port_offset,
        raw_down_template: s.down.clone(),
        rendered_down,
        failed_at_epoch_secs: now.as_secs(),
        exit_code: match &error {
            WtError::HookFailed { code, .. } => *code,
            _ => None,
        },
        error_detail,
    }
}
