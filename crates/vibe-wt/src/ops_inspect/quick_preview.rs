//! Offline place properties and bounded Git history without persistent writes.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use crate::{
    CliConfigOverrides, RepoContext, ResolvedConfig, SlotAllocator, WtEnv, WtError, WtResult,
    family::{self, BranchHome, FamilyStore},
    git,
    ops_remove::gates,
};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// A recent commit's display identity and subject.
/// ```
/// let c = vibe_wt::QuickPreviewCommit { short_oid: "abc1234".into(), subject: "Fix".into() };
/// assert_eq!(c.subject, "Fix");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuickPreviewCommit {
    pub short_oid: String,
    pub subject: String,
}
/// A read-only snapshot for a properties card or quick preview.
/// `integrated` proves ancestry or no added changes relative to the target;
/// it does not authorize branch deletion.
/// ```
/// let _: Option<vibe_wt::PlaceQuickPreview> = None;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaceQuickPreview {
    pub place_id: Option<String>,
    pub place_label: String,
    pub worktree_path: PathBuf,
    pub branch: Option<String>,
    pub head_short_oid: Option<String>,
    pub is_primary: bool,
    pub is_detached: bool,
    pub is_locked: bool,
    pub slot: Option<u32>,
    pub dirty_count: usize,
    pub target_branch: Option<String>,
    pub ahead_of_target: usize,
    pub behind_of_target: usize,
    pub integrated: bool,
    pub recent_commits: Vec<QuickPreviewCommit>,
    pub diffstat_summary: Option<String>,
    pub active_lease_agent: Option<String>,
    pub sleeping: bool,
    pub resource_names: Vec<String>,
    pub shelf_count_for_place: usize,
}
/// Inspect locally, disabling hooks, filters, external diffs and text conversion.
/// Unknown filtered dirtiness returns an error instead of a misleading zero count.
/// ```
/// let _ = vibe_wt::inspect_place_quick_preview;
/// ```
pub fn inspect_place_quick_preview(
    cwd: &Path,
    env: &WtEnv,
    target: Option<&str>,
) -> WtResult<PlaceQuickPreview> {
    git::audit::without_preview_writes(|| {
        inspect(
            cwd,
            &WtEnv {
                offline: true,
                ..env.clone()
            },
            target,
        )
    })
}
fn invalid(reason: impl Into<String>) -> WtError {
    WtError::InvalidInput {
        field: "quick preview".into(),
        reason: reason.into(),
    }
}
fn inspect(cwd: &Path, env: &WtEnv, target: Option<&str>) -> WtResult<PlaceQuickPreview> {
    let repo = RepoContext::discover(cwd)?;
    let wt = crate::resolve_worktree_selector(&repo, cwd, target)?;
    let path = git::canonicalize_with_parents(&wt.path);
    let common = &repo.git_common_dir;
    let doc = family::overlay_live_inventory(&FamilyStore::new(common))?;
    let place = doc.places.values().find(|p| Path::new(&p.path) == path);
    let place_id = place.map(|p| p.id.clone());
    let primary = gates::is_main_worktree(&repo, &path);
    let locked = wt.is_locked
        || (!primary
            && gates::is_locked_on_disk(
                &gates::verify_ownership_backlink(&repo, &path)?.wt_admin_dir,
            ));
    let cfg = ResolvedConfig::load(&repo, Some(&path), env, &CliConfigOverrides::default())?;
    let slots = SlotAllocator::new(common, &repo.repo_name, cfg.port_stride)
        .list_unlocked()?
        .into_iter()
        .map(|r| (r.path, r.slot))
        .collect();
    if git::worktree_has_active_clean_filter(&path)? {
        return Err(invalid(
            "dirty count unknown: external Git filter configured",
        ));
    }
    let dirty_count = gates::dirty_files_porcelain_z(&repo, &path)?.len();
    let head = repo.git(
        &path,
        &["--no-optional-locks", "rev-parse", "--verify", "-q", "HEAD"],
    )?;
    let head_oid = match head.status_code {
        Some(0) => Some(head.stdout_trimmed()),
        Some(1) => None,
        _ => return Err(invalid("cannot inspect HEAD")),
    };
    let mut report = PlaceQuickPreview {
        place_label: place.map(|p| p.label.clone()).unwrap_or_else(|| {
            family::default_place_label(&path.to_string_lossy(), wt.branch.as_deref(), "unknown")
        }),
        shelf_count_for_place: doc
            .branches
            .values()
            .filter(|b| {
                b.shelf_id.is_some()
                    && match &b.home {
                        BranchHome::Active { place_id: id }
                        | BranchHome::Deferred { place_id: id } => place_id.as_ref() == Some(id),
                        _ => false,
                    }
            })
            .count(),
        place_id,
        slot: crate::resolve_effective_port_slot(&repo, &slots, &path),
        worktree_path: path.clone(),
        branch: wt.branch,
        head_short_oid: None,
        is_primary: primary,
        is_detached: wt.is_detached,
        is_locked: locked,
        dirty_count,
        target_branch: None,
        ahead_of_target: 0,
        behind_of_target: 0,
        integrated: false,
        recent_commits: vec![],
        diffstat_summary: None,
        active_lease_agent: crate::lease::inspect_worktree_lease_readonly(common, &path)?
            .filter(|(_, active)| *active)
            .map(|(r, _)| r.agent),
        sleeping: crate::ops_sleep::inspect_sleep_readonly(common, &path)?.is_some(),
        resource_names: cfg.resources.into_iter().map(|r| r.name).collect(),
    };
    let Some(head) = head_oid else {
        return Ok(report);
    };
    report.head_short_oid = Some(repo.git_checked(
        &path,
        &["--no-optional-locks", "rev-parse", "--short", &head],
    )?);
    report.recent_commits = repo
        .git_checked(
            &path,
            &[
                "--no-optional-locks",
                "log",
                "-n",
                "5",
                "--format=%h%x09%s",
                &head,
            ],
        )?
        .lines()
        .map(|line| {
            let (oid, subject) = line.split_once('\t').unwrap_or((line, ""));
            QuickPreviewCommit {
                short_oid: oid.into(),
                subject: subject.into(),
            }
        })
        .collect();
    if !primary {
        let default = repo.default_branch_with_offline(true)?.branch;
        let target = family::merge_target::omitted_in_doc(&repo, &doc, &path, &default, true)?;
        let (_, target_oid) = crate::resolve_effective_target(&repo, &target)?;
        let counts = repo.git_checked(
            &path,
            &[
                "--no-optional-locks",
                "rev-list",
                "--left-right",
                "--count",
                &format!("{target_oid}...{head}"),
            ],
        )?;
        let mut counts = counts.split_whitespace();
        let mut count = || {
            counts
                .next()
                .and_then(|n| n.parse().ok())
                .ok_or_else(|| invalid("invalid commit counts"))
        };
        report.behind_of_target = count()?;
        report.ahead_of_target = count()?;
        let range = format!("{target_oid}...{head}");
        let stat = repo.git_checked(
            &path,
            &[
                "--no-optional-locks",
                "diff",
                "--no-ext-diff",
                "--no-textconv",
                "--shortstat",
                &range,
                "--",
            ],
        )?;
        report.integrated = report.ahead_of_target == 0 || stat.is_empty();
        report.diffstat_summary = Some(stat.lines().collect::<Vec<_>>().join(" "));
        report.target_branch = Some(target);
    }
    Ok(report)
}
