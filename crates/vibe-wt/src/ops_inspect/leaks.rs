//! Diagnose abandoned worktree state without repairing it.
#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
);
use super::{detect_build_owner_readonly, quote_arg_str};
use crate::{
    RepoContext, ResolvedConfig, WtEnv, WtError, WtResult, git::canonicalize_with_parents as canon,
    lease,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{self, ErrorKind},
    path::{Component, Path, PathBuf},
};
use vibe_reflink::is_symlink_or_junction as linked;

/// Stable diagnostic categories.
/// ```
/// let _ = vibe_wt::ops_inspect::LeakClass::DeadAgentLease;
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub enum LeakClass {
    OrphanedGitAdmin,
    OrphanedBackgroundHook,
    DeadAgentLease,
    DanglingHydrationSymlink,
    SharedBuildTarget,
    OrphanedSlot,
    ExpiredBackupRef,
    UnreleasedResource,
}
/// A possible leak and a command for the user, never executed by doctor.
/// ```
/// let _:Option<vibe_wt::ops_inspect::LeakFinding>=None;
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct LeakFinding {
    pub class: LeakClass,
    pub subject: String,
    pub detail: String,
    pub remedy: String,
}

fn children(dir: PathBuf, dirs: bool) -> WtResult<Vec<PathBuf>> {
    let mut paths = Vec::new();
    match fs::read_dir(&dir) {
        Ok(entries) => {
            for item in entries {
                let p = item.map_err(|e| WtError::io(&dir, e))?.path();
                if fs::symlink_metadata(&p)
                    .is_ok_and(|m| !linked(&m) && if dirs { m.is_dir() } else { m.is_file() })
                {
                    paths.push(p)
                }
            }
        }
        Err(e) if e.kind() == ErrorKind::NotFound => (),
        Err(e) => return Err(WtError::io(&dir, e)),
    }
    paths.sort();
    Ok(paths)
}
fn optional(p: &Path) -> WtResult<Option<Vec<u8>>> {
    match fs::symlink_metadata(p) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(WtError::io(p, e)),
        Ok(m) if m.is_file() && !linked(&m) => fs::read(p).map(Some).map_err(|e| WtError::io(p, e)),
        _ => Err(WtError::ConfigParse {
            path: p.into(),
            message: "expected a regular file".into(),
        }),
    }
}
fn json<T: serde::de::DeserializeOwned>(p: &Path) -> WtResult<Option<T>> {
    optional(p)?
        .map(|b| {
            serde_json::from_slice(&b).map_err(|e| WtError::ConfigParse {
                path: p.into(),
                message: e.to_string(),
            })
        })
        .transpose()
}
#[derive(Deserialize)]
struct Ledger<T> {
    schema: u32,
    entries: Vec<T>,
}
pub(super) fn ledger<T: serde::de::DeserializeOwned>(path: PathBuf) -> WtResult<Vec<T>> {
    match json::<Ledger<T>>(&path)? {
        None => Ok(Vec::new()),
        Some(l) if l.schema == 1 => Ok(l.entries),
        _ => Err(WtError::ConfigParse {
            path,
            message: "expected schema 1".into(),
        }),
    }
}
#[derive(Deserialize)]
struct Resource {
    id: String,
    name: String,
    slot: Option<u32>,
}
#[derive(Deserialize)]
struct Hook {
    run_id: Option<String>,
    state: String,
    worktree: PathBuf,
}
fn has_safe_hydration_prefixes_with(
    root: &Path,
    canonical: &Path,
    rel: &Path,
    nested: &[PathBuf],
    probe: &mut impl FnMut(&Path) -> io::Result<fs::Metadata>,
) -> bool {
    let comps: Vec<_> = rel.components().collect();
    if comps.is_empty()||rel.is_absolute()||rel.to_string_lossy().contains(['*','?','['])||!comps.iter().all(|c|matches!(c,Component::Normal(s) if !crate::hydrate::BUILTIN_EXCLUDES.iter().any(|e|s==e)))||nested.iter().any(|n|canonical.join(rel).starts_with(n)){return false}
    let mut prefix = PathBuf::new();
    for c in &comps[..comps.len() - 1] {
        prefix.push(c);
        if !probe(&root.join(&prefix)).is_ok_and(|m| m.is_dir() && !linked(&m)) {
            return false;
        }
    }
    true
}
fn absent(p: &Path) -> bool {
    fs::metadata(p).is_err_and(|e| e.kind() == ErrorKind::NotFound)
}
fn quote(p: &Path) -> String {
    quote_arg_str(&p.to_string_lossy())
}
/// Read all eight evidence sources under the preview Git policy.
/// ```
/// let _ = vibe_wt::ops_inspect::detect_leaks_readonly;
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn detect_leaks_readonly(
    repo: &RepoContext,
    env: &WtEnv,
    _cfg: &ResolvedConfig,
    undo_history_secs: u64,
) -> WtResult<Vec<LeakFinding>> {
    use LeakClass::*;
    crate::git::audit::without_preview_writes(|| {
        let common = &repo.git_common_dir;
        let base = common.join("vwt");
        let mut out = Vec::new();
        let mut add = |class, subject, detail, remedy| {
            out.push(LeakFinding {
                class,
                subject,
                detail,
                remedy,
            })
        };
        for dir in children(common.join("worktrees"), true)? {
            if fs::symlink_metadata(dir.join("locked"))
                .is_err_and(|e| e.kind() == ErrorKind::NotFound)
                && let Some(raw) = optional(&dir.join("gitdir"))?
                && let Ok(raw) = std::str::from_utf8(&raw)
            {
                let git = dir.join(raw.trim_end());
                if git.ends_with(".git") && git.parent().is_some_and(absent) {
                    add(
                        OrphanedGitAdmin,
                        dir.display().to_string(),
                        format!("missing {}", git.display()),
                        "git worktree prune".into(),
                    )
                }
            }
        }
        for dir in children(base.join("hooks/runs"), true)? {
            if let Some(h) = json::<Hook>(&dir.join("status.json"))?
                && h.state == "running"
                && absent(&h.worktree)
            {
                let id = h.run_id.unwrap_or_else(|| {
                    dir.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned()
                });
                add(
                    OrphanedBackgroundHook,
                    id.clone(),
                    format!("missing {}", h.worktree.display()),
                    format!("vwt hooks cancel {}", quote_arg_str(&id)),
                )
            }
        }
        for p in children(base.join("leases"), false)? {
            if p.extension().is_some_and(|s| s == "json")
                && let Some(rec) = json::<lease::AgentLeaseRecord>(&p)?
                && let Some((_, false)) =
                    lease::inspect_worktree_lease_readonly(common, &rec.worktree_path)?
            {
                add(
                    DeadAgentLease,
                    rec.worktree_path.display().to_string(),
                    "lease is unlocked".into(),
                    "vwt prune".into(),
                )
            }
        }
        let mut live: Vec<_> = repo
            .list_worktrees()?
            .into_iter()
            .filter(|w| w.path.is_dir())
            .map(|w| canon(&w.path))
            .collect();
        live.sort();
        live.dedup();
        let mut groups = BTreeMap::<PathBuf, Vec<_>>::new();
        for root in &live {
            let nested: Vec<_> = live
                .iter()
                .filter(|n| *n != root && n.starts_with(root))
                .cloned()
                .collect();
            let cfg = ResolvedConfig::load(repo, Some(root), env, &Default::default())?;
            let mut paths: BTreeSet<PathBuf> = cfg
                .hydrate
                .iter()
                .map(|r| PathBuf::from(&r.path))
                .chain(cfg.hydrate_cache_paths.iter().map(PathBuf::from))
                .collect();
            paths.extend(crate::hydrate::discover_worktreeinclude_entries(
                repo, root, &live,
            )?);
            for rel in paths {
                if !has_safe_hydration_prefixes_with(root, root, &rel, &nested, &mut |p| {
                    fs::symlink_metadata(p)
                }) {
                    continue;
                }
                let p = root.join(rel);
                if fs::symlink_metadata(&p).is_ok_and(|m| linked(&m)) && absent(&p) {
                    add(
                        DanglingHydrationSymlink,
                        p.display().to_string(),
                        "missing hydration destination".into(),
                        format!("vwt -C {} init --force", quote(root)),
                    )
                }
            }
            let owner = detect_build_owner_readonly(root, env);
            if owner.is_external
                && let Some(p) = owner.target_path
            {
                groups
                    .entry(p)
                    .or_default()
                    .push((root, owner.source_config_path));
            }
        }
        for (target, refs) in groups {
            if refs.len() < 2 {
                continue;
            }
            let remedy = if env.mbx_root.is_some() {
                "unset MBX_ROOT MBX_TARGET_DIR".into()
            } else if env.cargo_target_dir.is_some() {
                "unset CARGO_TARGET_DIR CARGO_BUILD_TARGET_DIR".into()
            } else if let Some(p) = refs.iter().find_map(|(_, p)| p.as_deref()) {
                format!("cat -- {}", quote(p))
            } else {
                format!("readlink -- {}", quote(&refs[0].0.join("target")))
            };
            add(
                SharedBuildTarget,
                target.display().to_string(),
                format!("shared by {} worktrees", refs.len()),
                remedy,
            )
        }
        let path = base.join("state.toml");
        if let Some(raw) = optional(&path)? {
            let state: crate::slots::SlotState = toml::from_str(&String::from_utf8_lossy(&raw))
                .map_err(|e| WtError::ConfigParse {
                    path,
                    message: e.to_string(),
                })?;
            for rec in state.allocations {
                if rec.slot > 0
                    && !live.contains(&canon(&rec.path))
                    && absent(&rec.path)
                    && !lease::inspect_worktree_lock_state_readonly(common, &rec.path)?.0
                {
                    add(
                        OrphanedSlot,
                        rec.slot.to_string(),
                        format!("missing {}", rec.path.display()),
                        "vwt prune".into(),
                    )
                }
            }
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let count = crate::ops_journal::backup_refs::list_all_backup_refs(repo)?
            .iter()
            .filter(|r| {
                r.created_at_epoch_secs
                    .is_some_and(|ts| now.saturating_sub(ts) >= undo_history_secs)
            })
            .count();
        if count > 0 {
            add(
                ExpiredBackupRef,
                "backup refs".into(),
                format!("{count} expired backup refs"),
                "vwt prune".into(),
            )
        }
        for r in ledger::<Resource>(base.join("resources/unreleased.json"))? {
            add(
                UnreleasedResource,
                r.name,
                format!(
                    "quarantined slot {}",
                    r.slot.map_or_else(|| "none".into(), |s| s.to_string())
                ),
                format!("vwt resources down {}", quote_arg_str(&r.id)),
            )
        }
        Ok(out)
    })
}
#[cfg(all(test, unix))]
#[test]
fn never_probe_beyond_linked_parent() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    let link = root.join("linked_parent");
    std::os::unix::fs::symlink(root, &link).unwrap();
    let mut trace = Vec::new();
    assert!(!has_safe_hydration_prefixes_with(
        root,
        root,
        Path::new("linked_parent/inner/broken"),
        &[],
        &mut |p| {
            trace.push(p.to_owned());
            fs::symlink_metadata(p)
        }
    ));
    assert_eq!(trace, [link]);
}
