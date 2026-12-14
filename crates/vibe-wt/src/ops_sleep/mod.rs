//! Live, lease-serialized cache eviction and conservative recovery.
#![deny(unsafe_code)]
use crate::{
    WtEnv, WtError, WtResult,
    config::{CliConfigOverrides, ResolvedConfig},
    display::DisplayPolicy,
    git::{
        RepoContext, audit::without_preview_writes as preview, canonicalize_with_parents as canon,
    },
    hydrate::filter,
    lease,
    lifetime::{now, read_store, update_store},
    lock_guard,
    ops_remove::gates,
    ops_trash::{self, ActualEvictionOutcome, EvictedSymlinkRecord},
    resolve_worktree_selector,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet as Set},
    fs,
    path::{Path, PathBuf},
    time::Duration,
};
const WAIT: &str = "wait for the active agent to exit";
/// Outstanding recovery obligations for one sleeping checkout.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
/// ```
/// let _: Option<vibe_wt::ops_sleep::SleepRecord> = None;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct SleepRecord {
    pub worktree_path: PathBuf,
    pub branch: Option<String>,
    pub slept_at_epoch_secs: u64,
    pub reclaimed_bytes: u64,
    pub evicted_dirs: Vec<String>,
    pub evicted_symlinks: Vec<EvictedSymlinkRecord>,
}
/// Read all sleeping checkouts without creating state.
/// ```
/// let _ = vibe_wt::ops_sleep::read_sleep_records_readonly;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn read_sleep_records_readonly(common: &Path) -> WtResult<Vec<SleepRecord>> {
    read_store(common, "sleep")
}
/// Find a sleeping checkout without locking.
/// ```
/// let _ = vibe_wt::ops_sleep::inspect_sleep_readonly;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn inspect_sleep_readonly(common: &Path, path: &Path) -> WtResult<Option<SleepRecord>> {
    let p = canon(path);
    Ok(read_sleep_records_readonly(common)?
        .into_iter()
        .find(|r| r.worktree_path == p))
}
fn save(common: &Path, record: SleepRecord) -> WtResult<()> {
    update_store(common, "sleep", |rows: &mut Vec<SleepRecord>| {
        rows.retain(|r| r.worktree_path != record.worktree_path);
        rows.push(record);
        ((), true)
    })
}
/// Clear stale recovery state without initializing an absent store.
/// ```
/// let _ = vibe_wt::ops_sleep::clear_sleep_record;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn clear_sleep_record(common: &Path, path: &Path) -> WtResult<bool> {
    let file = common.join("vwt/sleep.json");
    if !file.try_exists().map_err(|e| WtError::io(&file, e))? {
        return Ok(false);
    }
    let p = canon(path);
    update_store(common, "sleep", |rows: &mut Vec<SleepRecord>| {
        let n = rows.len();
        rows.retain(|r| r.worktree_path != p);
        let changed = n != rows.len();
        (changed, changed)
    })
}
fn hydrated_rule_paths(
    repo: &RepoContext,
    root: &Path,
    cfg: &ResolvedConfig,
    trees: &[PathBuf],
) -> WtResult<Set<PathBuf>> {
    let includes = crate::hydrate::discover_worktreeinclude_entries(repo, root, trees)?;
    Ok(cfg
        .hydrate
        .iter()
        .map(|r| &r.path)
        .chain(&cfg.hydrate_cache_paths)
        .map(PathBuf::from)
        .chain(includes)
        .map(|p| p.components().collect())
        .collect())
}
fn estimate(root: &Path, dirs: Vec<PathBuf>) -> WtResult<u64> {
    #[cfg(unix)]
    let mut seen = Set::new();
    let mut total = 0u64;
    for dir in dirs {
        let p = root.join(dir);
        for entry in walkdir::WalkDir::new(&p).follow_root_links(false) {
            let entry = entry.map_err(|e| WtError::io(&p, e.into()))?;
            let m = fs::symlink_metadata(entry.path()).map_err(|e| WtError::io(entry.path(), e))?;
            if !m.is_file() || vibe_reflink::is_symlink_or_junction(&m) {
                continue;
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                if !seen.insert((m.dev(), m.ino())) {
                    continue;
                }
            }
            total = total.saturating_add(m.len());
        }
    }
    Ok(total)
}
/// Estimate confirmed directory bytes without refreshing Git's index.
/// ```
/// let _ = vibe_wt::ops_sleep::estimate_sleep_reclaimable_bytes_readonly;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn estimate_sleep_reclaimable_bytes_readonly(
    repo: &RepoContext,
    path: &Path,
    explicit: &[String],
) -> WtResult<u64> {
    preview(|| {
        let root = canon(path);
        if inspect_sleep_readonly(&repo.git_common_dir, &root)?.is_some()
            || crate::git::worktree_has_active_clean_filter(&root)?
        {
            return Ok(0);
        }
        let plan = ops_trash::inspect_worktree_before_trash(repo, &root, explicit)?;
        estimate(&root, plan.planned_evictable_dirs())
    })
}
/// Select a checkout and optionally preview only.
#[derive(Debug, Default, Clone)]
/// ```
/// let _: Option<vibe_wt::ops_sleep::SleepOptions> = None;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct SleepOptions {
    pub target: Option<String>,
    pub dry_run: bool,
}
/// Actual removals, or the planned removals for a preview.
#[derive(Debug, Default, Clone, Serialize)]
/// ```
/// let _: Option<vibe_wt::ops_sleep::SleepReport> = None;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct SleepReport {
    pub worktree_path: PathBuf,
    pub branch: Option<String>,
    pub dry_run: bool,
    pub already_sleeping: bool,
    #[serde(default)]
    pub skipped_not_idle: bool,
    pub evicted_dirs: Vec<String>,
    pub evicted_symlinks: Vec<EvictedSymlinkRecord>,
    pub reclaimed_bytes: u64,
    pub preserved_outside_git: Vec<String>,
    pub eviction_warning: Option<String>,
}
fn reconcile_sleep_eviction(
    existing: Option<&SleepRecord>,
    dirs: &Set<String>,
    links: &Set<String>,
    out: ActualEvictionOutcome,
    path: &Path,
    branch: Option<String>,
    time: u64,
) -> (Option<SleepRecord>, SleepReport) {
    let mut warnings: Vec<_> = out.eviction_warning.into_iter().collect();
    let skipped: Vec<_> = dirs
        .iter()
        .filter(|d| !out.evicted_dirs.contains(d))
        .chain(
            links
                .iter()
                .filter(|l| !out.evicted_symlinks.iter().any(|s| &s.rel_path == *l)),
        )
        .cloned()
        .collect();
    if !skipped.is_empty() {
        warnings.push(format!(
            "skipped {} cache path{} due to concurrent modification or removal failure: {}",
            skipped.len(),
            plural(skipped.len()),
            skipped.join(", ")
        ));
    }
    let report = SleepReport {
        worktree_path: path.into(),
        branch: branch.clone(),
        evicted_dirs: out.evicted_dirs,
        evicted_symlinks: out.evicted_symlinks,
        reclaimed_bytes: out.bytes,
        preserved_outside_git: out.preserved_outside_git,
        eviction_warning: (!warnings.is_empty()).then(|| warnings.join("; ")),
        ..Default::default()
    };
    if !skipped.is_empty() && report.evicted_dirs.is_empty() && report.evicted_symlinks.is_empty() {
        return (existing.cloned(), report);
    }
    let dirs: Set<_> = existing
        .into_iter()
        .flat_map(|r| &r.evicted_dirs)
        .chain(&report.evicted_dirs)
        .cloned()
        .collect();
    let links: BTreeMap<_, _> = existing
        .into_iter()
        .flat_map(|r| &r.evicted_symlinks)
        .chain(&report.evicted_symlinks)
        .map(|s| (s.rel_path.clone(), s.clone()))
        .collect();
    let record = SleepRecord {
        worktree_path: path.into(),
        branch,
        slept_at_epoch_secs: time,
        reclaimed_bytes: existing
            .map_or(0, |r| r.reclaimed_bytes)
            .saturating_add(out.bytes),
        evicted_dirs: dirs.into_iter().collect(),
        evicted_symlinks: links.into_values().collect(),
    };
    (Some(record), report)
}
#[test]
fn silent_skip_counts_partial_bytes_without_sleep() {
    let (next, report) = reconcile_sleep_eviction(
        None,
        &Set::from(["target".into()]),
        &Set::from(["shared_link".into()]),
        ActualEvictionOutcome {
            bytes: 4096,
            ..Default::default()
        },
        Path::new("wt"),
        None,
        1,
    );
    assert!(next.is_none());
    assert_eq!(report.reclaimed_bytes, 4096);
    assert!(report.eviction_warning.is_some());
}
fn gate(path: &Path, gate: &str, reason: impl Into<String>) -> WtError {
    WtError::SafetyGate {
        gate: gate.into(),
        path: path.into(),
        reason: reason.into(),
    }
}
fn check_busy(repo: &RepoContext, path: &Path) -> WtResult<()> {
    let admin = if gates::is_main_worktree(repo, path) {
        repo.git_common_dir.clone()
    } else {
        gates::verify_ownership_backlink(repo, path)?.wt_admin_dir
    };
    let r = lock_guard::inspect_scoped(&[(path, &admin)], Duration::ZERO, repo.lock_scope)?;
    if r.coverage != lock_guard::Coverage::CompleteForProbe
        || !r.holders.is_empty()
        || !r.hard_blockers.is_empty()
    {
        return Err(gate(
            path,
            "worktree-busy",
            "worktree has open file holders, an in-progress Git operation, or incomplete holder probe coverage",
        ));
    }
    for rel in [
        "target/.cargo-lock",
        "target/debug/.cargo-lock",
        "target/release/.cargo-lock",
    ] {
        let p = path.join(rel);
        match fs::symlink_metadata(&p) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(WtError::io(p, e)),
            Ok(m) if !m.is_file() || vibe_reflink::is_symlink_or_junction(&m) => {
                return Err(gate(path, "worktree-busy", "unsafe Cargo lock file"));
            }
            Ok(_) => {}
        }
        let f = fs::File::open(&p).map_err(|e| WtError::io(&p, e))?;
        f.try_lock_shared().map_err(|_| {
            gate(
                path,
                "worktree-busy",
                format!("running Cargo build holds `{}`", p.display()),
            )
        })?;
        let _ = f.unlock();
    }
    Ok(())
}
/// Evict only confirmed caches, preserving previous recovery obligations on retry.
/// ```
/// let _ = vibe_wt::ops_sleep::run_sleep;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn run_sleep(cwd: &Path, env: &WtEnv, opts: &SleepOptions) -> WtResult<SleepReport> {
    run_sleep_with_min_idle(cwd, env, opts, None)
}
pub(crate) use crate::ops_remove::prune_lifecycle::worktree_idle_age_secs;
pub(crate) fn run_sleep_with_min_idle(
    cwd: &Path,
    env: &WtEnv,
    opts: &SleepOptions,
    min_idle: Option<(u64, u64)>,
) -> WtResult<SleepReport> {
    let (repo, path, branch) = preview(|| {
        let repo = RepoContext::discover(cwd)?;
        let wt = resolve_worktree_selector(&repo, cwd, opts.target.as_deref())?;
        let path = canon(&wt.path);
        if crate::git::worktree_has_active_clean_filter(&path)? {
            return Err(gate(
                &path,
                "active-clean-filter",
                "worktree configures an active Git clean/process filter; refusing cache sleep without filter execution",
            ));
        }
        if opts.dry_run {
            lease::ensure_unleased_strict_readonly(&repo.git_common_dir, &path, WAIT)?;
        }
        Ok((repo, path, wt.branch))
    })?;
    let common = &repo.git_common_dir;
    let _lease = (!opts.dry_run)
        .then(|| lease::acquire_mutation_lease_guard(common, &path, WAIT))
        .transpose()?;
    if let Some((threshold, time)) = min_idle
        && worktree_idle_age_secs(&path, time).is_none_or(|a| a < threshold)
    {
        return Ok(SleepReport {
            worktree_path: path,
            branch,
            skipped_not_idle: true,
            ..Default::default()
        });
    }
    let (plan, existing) = preview(|| {
        check_busy(&repo, &path)?;
        let cfg = ResolvedConfig::load(&repo, Some(&path), env, &CliConfigOverrides::default())?;
        let trees: Vec<_> = repo.list_worktrees()?.into_iter().map(|w| w.path).collect();
        let mut plan =
            ops_trash::inspect_worktree_before_trash(&repo, &path, &cfg.hydrate_cache_paths)?;
        let rules = hydrated_rule_paths(&repo, &path, &cfg, &trees)?;
        plan.retain_links(|rel| rules.contains(Path::new(rel)));
        Ok((plan, inspect_sleep_readonly(common, &path)?))
    })?;
    let dirs: Set<_> = plan
        .planned_evictable_dirs()
        .into_iter()
        .map(|p| p.display().to_string())
        .collect();
    let links: Set<_> = plan
        .planned_evictable_symlinks()
        .into_iter()
        .map(|s| s.rel_path)
        .collect();
    let already_sleeping = existing.is_some() && dirs.is_empty() && links.is_empty();
    if opts.dry_run || already_sleeping {
        return Ok(SleepReport {
            reclaimed_bytes: estimate(&path, plan.planned_evictable_dirs())?,
            worktree_path: path,
            branch,
            dry_run: opts.dry_run,
            already_sleeping,
            skipped_not_idle: false,
            evicted_dirs: dirs.into_iter().collect(),
            evicted_symlinks: plan.planned_evictable_symlinks(),
            preserved_outside_git: plan.planned_preserved_outside_git(),
            eviction_warning: None,
        });
    }
    let out = ops_trash::evict_confirmed_caches_in_staged_dir(&path, &plan);
    let (next, report) =
        reconcile_sleep_eviction(existing.as_ref(), &dirs, &links, out, &path, branch, now());
    if next != existing
        && let Some(rec) = next
    {
        save(common, rec)?;
    }
    Ok(report)
}

/// Successful wake result; existing entries are not counted as hydrated.
#[derive(Debug, Clone, Serialize)]
/// ```
/// let _: Option<vibe_wt::ops_sleep::WakeReport> = None;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct WakeReport {
    pub worktree_path: PathBuf,
    pub branch: Option<String>,
    pub was_sleeping: bool,
    pub donor_path: Option<PathBuf>,
    pub hydrated_entries: Vec<String>,
}
fn donor(
    repo: &RepoContext,
    path: &Path,
    trees: &[crate::git::WorktreeInfo],
) -> WtResult<Option<PathBuf>> {
    let live: Set<_> = trees.iter().map(|w| canon(&w.path)).collect();
    let default = repo.default_branch_with_offline(true)?.branch;
    let doc = crate::family::overlay_live_inventory(&crate::family::FamilyStore::new(
        &repo.git_common_dir,
    ))?;
    let parent = doc
        .nodes
        .values()
        .find(|n| canon(Path::new(&n.path)) == path)
        .and_then(|n| n.parent_id.as_deref())
        .and_then(|id| doc.nodes.get(id))
        .map(|n| canon(Path::new(&n.path)))
        .filter(|p| live.contains(p));
    Ok(parent
        .into_iter()
        .chain(
            trees
                .iter()
                .filter(|w| w.branch.as_deref() == Some(default.as_str()))
                .map(|w| canon(&w.path)),
        )
        .chain(
            trees
                .iter()
                .filter(|w| gates::is_main_worktree(repo, &w.path))
                .map(|w| canon(&w.path)),
        )
        .find(|p| p != path && p.is_dir()))
}
/// Restore from a living parent, default or primary checkout without overwriting.
/// ```
/// let _ = vibe_wt::ops_sleep::run_wake;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn run_wake(cwd: &Path, env: &WtEnv, target: Option<&str>) -> WtResult<WakeReport> {
    let repo = RepoContext::discover(cwd)?;
    let wt = resolve_worktree_selector(&repo, cwd, target)?;
    let mut report = WakeReport {
        worktree_path: canon(&wt.path),
        branch: wt.branch,
        was_sleeping: false,
        donor_path: None,
        hydrated_entries: vec![],
    };
    let path = &report.worktree_path;
    let common = &repo.git_common_dir;
    let _lease = lease::acquire_mutation_lease_guard(common, path, WAIT)?;
    let Some(mut rec) = inspect_sleep_readonly(common, path)? else {
        return Ok(report);
    };
    report.was_sleeping = true;
    let cfg = ResolvedConfig::load(&repo, Some(path), env, &CliConfigOverrides::default())?;
    let trees = repo.list_worktrees()?;
    let Some(src) = donor(&repo, path, &trees)? else {
        if rec.evicted_dirs.is_empty() && rec.evicted_symlinks.is_empty() {
            clear_sleep_record(common, path)?;
            return Ok(report);
        }
        return Err(gate(
            path,
            "wake-no-donor",
            "no living parent or primary worktree available to re-hydrate evicted caches",
        ));
    };
    let live: Vec<_> = trees.into_iter().map(|w| w.path).collect();
    let nested = filter::wake_nested(&src, path, &live);
    let required = rec
        .evicted_dirs
        .iter()
        .chain(rec.evicted_symlinks.iter().map(|s| &s.rel_path))
        .map(PathBuf::from)
        .collect();
    let eligible = filter::wake_candidates(&src, path, &nested, &cfg, required)?;
    report.hydrated_entries = filter::materialize_wake_cache_candidates(
        &src,
        path,
        &eligible,
        &cfg,
        &live,
        &vibe_reflink::CapabilityCache::new(),
    )?;
    let mut unresolved = vec![];
    for (s, dir) in rec
        .evicted_dirs
        .iter()
        .map(|s| (s, true))
        .chain(rec.evicted_symlinks.iter().map(|s| (&s.rel_path, false)))
    {
        let rel = Path::new(s);
        filter::validate_wake_rel_path(&src, path, rel, &nested)?;
        let mode = crate::hydrate::resolve_rule_mode(rel, &cfg.hydrate, cfg.default_link_mode);
        if !filter::is_usable_restored_cache_entry(path, rel, dir, mode)? {
            unresolved.push(s.clone());
        }
    }
    if !unresolved.is_empty() {
        rec.evicted_dirs.retain(|s| unresolved.contains(s));
        rec.evicted_symlinks
            .retain(|s| unresolved.contains(&s.rel_path));
        save(common, rec)?;
        return Err(gate(
            path,
            "wake-incomplete",
            format!(
                "could not restore usable cache path{} from donor {}: {}",
                plural(unresolved.len()),
                src.display(),
                unresolved.join(", ")
            ),
        ));
    }
    clear_sleep_record(common, path)?;
    report.donor_path = Some(src);
    Ok(report)
}
pub(crate) fn auto_wake_on_switch_if_sleeping(
    repo: &RepoContext,
    env: &WtEnv,
    path: &Path,
    display: DisplayPolicy,
) -> WtResult<Option<WakeReport>> {
    if inspect_sleep_readonly(&repo.git_common_dir, path)?.is_none() {
        return Ok(None);
    }
    let show = !matches!(display, DisplayPolicy::Quiet | DisplayPolicy::Json);
    match run_wake(path, env, Some("@")) {
        Ok(rep) => {
            if show && rep.was_sleeping {
                eprintln!(
                    "Woke sleeping worktree {} (re-hydrated {} cache path{}; branch changes rebuild on next compile).",
                    path.display(),
                    rep.hydrated_entries.len(),
                    plural(rep.hydrated_entries.len())
                )
            }
            Ok(Some(rep))
        }
        Err(e) => {
            if show {
                eprintln!(
                    "vwt warning: could not auto-wake sleeping worktree {}: {}",
                    path.display(),
                    crate::display::format_user_error(&e)
                )
            }
            Ok(None)
        }
    }
}
fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}
