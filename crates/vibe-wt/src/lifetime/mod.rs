//! Per-checkout lifecycle policy and atomic repository-local records.
#![deny(unsafe_code)]
pub mod cleanup;
mod eval;
pub mod retention;
use crate::{
    WtError, WtResult,
    git::{audit::without_preview_writes, canonicalize_with_parents as canon},
};
pub use cleanup::evaluate_cleanup_plan;
pub(crate) use eval::evaluate_loaded_worktree_lifetime;
pub use eval::{
    LifetimeEvalStatus, evaluate_worktree_lifetime, evaluate_worktree_lifetime_with_forge,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    fmt, fs, io,
    path::{Path, PathBuf},
    time::SystemTime,
};

/// The event that makes a checkout eligible for review, not automatic deletion.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
/// ```
/// let _: Option<vibe_wt::lifetime::LifetimePolicy> = None;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub enum LifetimePolicy {
    Merged,
    AgentExit,
    PrClosed {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        number: Option<u32>,
    },
    DurationSecs(u64),
    Manual,
}
impl LifetimePolicy {
    /// Parse an unbound policy, accepting only positive durations.
    /// ```
    /// let _ = vibe_wt::lifetime::LifetimePolicy::parse;
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
    )]
    pub fn parse(raw: &str) -> WtResult<Self> {
        let s = raw.trim();
        match s {
            "merged" => Ok(Self::Merged),
            "agent-exit" => Ok(Self::AgentExit),
            "pr-closed" => Ok(Self::PrClosed { number: None }),
            "manual" => Ok(Self::Manual),
            _ => {
                if !s.is_empty()
                    && let Ok(n) = crate::ops_remove::parse_duration_secs(s)
                    && n > 0
                {
                    return Ok(Self::DurationSecs(n));
                }
                Err(WtError::InvalidInput {
                    field: "until".into(),
                    reason: format!(
                        "invalid lifetime `{raw}`; expected `merged`, `agent-exit`, `pr-closed`, `<duration>` (e.g. `7d`, `12h`), or `manual`"
                    ),
                })
            }
        }
    }
    /// Bind a verified number only to an unbound review policy.
    /// ```
    /// let _ = vibe_wt::lifetime::LifetimePolicy::with_review_number;
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
    )]
    pub fn with_review_number(self, review_number: Option<u32>) -> Self {
        match self {
            Self::PrClosed { number: None } => Self::PrClosed {
                number: review_number.filter(|&n| n > 0),
            },
            other => other,
        }
    }
}
fn format_compact_duration(s: u64) -> String {
    for (unit, suffix) in [(604800, "w"), (86400, "d"), (3600, "h"), (60, "m")] {
        if s > 0 && s.is_multiple_of(unit) {
            return format!("{}{suffix}", s / unit);
        }
    }
    format!("{s}s")
}
impl fmt::Display for LifetimePolicy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Merged => f.write_str("merged"),
            Self::Manual => f.write_str("manual"),
            Self::AgentExit => f.write_str("agent-exit"),
            Self::PrClosed { number: None } => f.write_str("pr-closed"),
            Self::PrClosed { number: Some(n) } => write!(f, "pr-closed (#{n})"),
            Self::DurationSecs(n) => f.write_str(&format_compact_duration(*n)),
        }
    }
}

/// Recorded by the creating workflow, never inferred from a branch or path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WorktreeOrigin {
    AutomationRun,
    BotWorkspace,
    OrchestrationWorker,
}

/// Timestamps belong to this creation, not the history of the path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
/// ```
/// let _: Option<vibe_wt::lifetime::WorktreeLifetimeRecord> = None;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct WorktreeLifetimeRecord {
    pub worktree_path: PathBuf,
    pub policy: LifetimePolicy,
    pub created_at_epoch_secs: u64,
    pub updated_at_epoch_secs: u64,
    #[serde(default)]
    pub agent_choice_recorded: bool,
}
#[derive(Clone, Serialize, Deserialize)]
struct StoredLifetime {
    #[serde(flatten)]
    record: WorktreeLifetimeRecord,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    origin: Option<WorktreeOrigin>,
}
pub(crate) fn cleanup_origin(common: &Path, path: &Path) -> WtResult<Option<WorktreeOrigin>> {
    let p = canon(path);
    Ok(read_store::<StoredLifetime>(common, "lifetimes")?
        .into_iter()
        .find(|r| r.record.worktree_path == p)
        .and_then(|r| r.origin))
}
#[derive(Serialize, Deserialize)]
struct Store<T> {
    schema: u32,
    entries: Vec<T>,
}
pub(crate) fn now() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[cfg(test)]
static STORE_READS: std::sync::LazyLock<
    std::sync::Mutex<std::collections::BTreeMap<(PathBuf, String), usize>>,
> = std::sync::LazyLock::new(|| std::sync::Mutex::new(std::collections::BTreeMap::new()));

#[cfg(test)]
pub(crate) fn store_reads_for(common: &Path, name: &str) -> usize {
    let key = (canon(common), name.to_owned());
    STORE_READS
        .lock()
        .ok()
        .and_then(|g| g.get(&key).copied())
        .unwrap_or(0)
}

// Both lifecycle stores publish whole snapshots. Readers never need the writer lock.
pub(crate) fn read_store<T: DeserializeOwned>(common: &Path, name: &str) -> WtResult<Vec<T>> {
    without_preview_writes(|| {
        #[cfg(test)]
        if let Ok(mut g) = STORE_READS.lock() {
            *g.entry((canon(common), name.to_owned())).or_insert(0) += 1;
        }
        let file = common.join("vwt").join(format!("{name}.json"));
        let bytes = match fs::read(&file) {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
            Err(e) => return Err(WtError::io(file, e)),
        };
        let store: Store<T> =
            serde_json::from_slice(&bytes).map_err(|e| WtError::io(&file, e.into()))?;
        if store.schema != 1 {
            return Err(WtError::InvalidInput {
                field: name.into(),
                reason: format!("unsupported schema {}", store.schema),
            });
        }
        Ok(store.entries)
    })
}
pub(crate) fn update_store<T: Serialize + DeserializeOwned, R>(
    common: &Path,
    name: &str,
    edit: impl FnOnce(&mut Vec<T>) -> (R, bool),
) -> WtResult<R> {
    let dir = common.join("vwt");
    fs::create_dir_all(&dir).map_err(|e| WtError::io(&dir, e))?;
    let lock_path = dir.join(format!("{name}.lock"));
    let lock = fs::File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(&lock_path)
        .map_err(|e| WtError::io(&lock_path, e))?;
    lock.lock().map_err(|e| WtError::io(lock_path, e))?;
    let mut entries = read_store(common, name)?;
    let (result, changed) = edit(&mut entries);
    if changed {
        let path = dir.join(format!("{name}.json"));
        let mut tmp = tempfile::NamedTempFile::new_in(&dir).map_err(|e| WtError::io(&dir, e))?;
        serde_json::to_writer(&mut tmp, &Store { schema: 1, entries })
            .map_err(|e| WtError::io(&path, e.into()))?;
        tmp.as_file()
            .sync_all()
            .map_err(|e| WtError::io(&path, e))?;
        tmp.persist(&path).map_err(|e| WtError::io(path, e.error))?;
    }
    Ok(result)
}

/// Read the published lifetime snapshot without initializing state.
/// ```
/// let _ = vibe_wt::lifetime::read_lifetimes_readonly;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn read_lifetimes_readonly(common: &Path) -> WtResult<Vec<WorktreeLifetimeRecord>> {
    read_store(common, "lifetimes")
}
/// Look up the current canonical checkout.
/// ```
/// let _ = vibe_wt::lifetime::get_worktree_lifetime_readonly;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn get_worktree_lifetime_readonly(
    common: &Path,
    path: &Path,
) -> WtResult<Option<WorktreeLifetimeRecord>> {
    let p = canon(path);
    Ok(read_lifetimes_readonly(common)?
        .into_iter()
        .find(|r| r.worktree_path == p))
}

#[derive(Clone, Copy)]
enum WriteMode {
    Update,
    Create(Option<WorktreeOrigin>),
    IfAbsent,
}
fn write(
    common: &Path,
    path: &Path,
    policy: LifetimePolicy,
    time: u64,
    mode: WriteMode,
) -> WtResult<WorktreeLifetimeRecord> {
    let p = canon(path);
    update_store(common, "lifetimes", |rows: &mut Vec<StoredLifetime>| {
        let mut rec = StoredLifetime {
            record: WorktreeLifetimeRecord {
                worktree_path: p,
                policy,
                created_at_epoch_secs: time,
                updated_at_epoch_secs: time,
                agent_choice_recorded: false,
            },
            origin: match mode {
                WriteMode::Create(origin) => origin,
                _ => None,
            },
        };
        if let Some(old) = rows
            .iter_mut()
            .find(|r| r.record.worktree_path == rec.record.worktree_path)
        {
            match mode {
                WriteMode::IfAbsent => return (old.record.clone(), false),
                WriteMode::Create(_) => {}
                WriteMode::Update => {
                    rec.origin = old.origin;
                    rec.record.created_at_epoch_secs = old.record.created_at_epoch_secs;
                    rec.record.agent_choice_recorded = old.record.agent_choice_recorded
                        && rec.record.policy != LifetimePolicy::AgentExit;
                }
            }
            *old = rec.clone();
        } else {
            rows.push(rec.clone());
        }
        (rec.record, true)
    })
}
/// Change policy without extending the original lifetime.
/// ```
/// let _ = vibe_wt::lifetime::set_worktree_lifetime;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn set_worktree_lifetime(
    common: &Path,
    path: &Path,
    policy: LifetimePolicy,
    time: u64,
) -> WtResult<WorktreeLifetimeRecord> {
    write(common, path, policy, time, WriteMode::Update)
}
/// Replace stale data at a newly created checkout.
/// ```
/// let _ = vibe_wt::lifetime::record_default_on_create;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn record_default_on_create(
    common: &Path,
    path: &Path,
    number: Option<u32>,
) -> WtResult<WorktreeLifetimeRecord> {
    let policy = if number.is_some() {
        LifetimePolicy::PrClosed { number: None }.with_review_number(number)
    } else {
        LifetimePolicy::Merged
    };
    write(common, path, policy, now(), WriteMode::Create(None))
}
/// Initialize an adopted checkout without replacing a policy.
/// ```
/// let _ = vibe_wt::lifetime::ensure_manual_if_absent;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn ensure_manual_if_absent(common: &Path, path: &Path) -> WtResult<WorktreeLifetimeRecord> {
    write(
        common,
        path,
        LifetimePolicy::Manual,
        now(),
        WriteMode::IfAbsent,
    )
}
/// Preserve a checkout retained by an explicit agent exit decision.
/// ```
/// let _ = vibe_wt::lifetime::mark_agent_exit_choice_recorded;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn mark_agent_exit_choice_recorded(common: &Path, path: &Path) -> WtResult<()> {
    let p = canon(path);
    update_store(common, "lifetimes", |rows: &mut Vec<StoredLifetime>| {
        if let Some(r) = rows.iter_mut().find(|r| r.record.worktree_path == p) {
            r.record.agent_choice_recorded = true;
            ((), true)
        } else {
            ((), false)
        }
    })
}
/// Forget a deleted checkout.
/// ```
/// let _ = vibe_wt::lifetime::remove_worktree_lifetime;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn remove_worktree_lifetime(common: &Path, path: &Path) -> WtResult<bool> {
    let p = canon(path);
    update_store(common, "lifetimes", |rows: &mut Vec<StoredLifetime>| {
        let n = rows.len();
        rows.retain(|r| r.record.worktree_path != p);
        let changed = n != rows.len();
        (changed, changed)
    })
}

/// Unix time used by the policy evaluator.
/// ```
/// let _ = vibe_wt::lifetime::now_epoch_secs();
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn now_epoch_secs() -> u64 {
    now()
}
/// Start a fresh policy rather than inheriting the last occupant's choice.
/// ```
/// let _ = vibe_wt::lifetime::record_policy_on_create;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn record_policy_on_create(
    common: &Path,
    path: &Path,
    env: &crate::WtEnv,
    explicit_until: Option<&str>,
    review_number: Option<u32>,
) -> WtResult<WorktreeLifetimeRecord> {
    record_policy_with_origin(common, path, env, explicit_until, review_number, None)
}
/// Start a fresh lifetime with an explicit cleanup origin.
pub fn record_policy_with_origin(
    common: &Path,
    path: &Path,
    env: &crate::WtEnv,
    explicit_until: Option<&str>,
    review_number: Option<u32>,
    origin: Option<WorktreeOrigin>,
) -> WtResult<WorktreeLifetimeRecord> {
    let policy = match explicit_until {
        Some(s) => LifetimePolicy::parse(s)?,
        None if review_number.is_some() => LifetimePolicy::PrClosed {
            number: review_number,
        },
        None => LifetimePolicy::parse(&crate::config::load_user_prefs(env)?.lifetime_default)?,
    };
    write(
        common,
        path,
        policy.with_review_number(review_number),
        now(),
        WriteMode::Create(origin),
    )
}
