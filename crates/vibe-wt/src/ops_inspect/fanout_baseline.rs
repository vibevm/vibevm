//! Post-hydration file evidence and guarded unchanged-worktree removal.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use crate::ops_remove::{self, gates, unmerged};
use crate::{
    CliConfigOverrides, RepoContext, ResolvedConfig, WtEnv, WtError, WtResult,
    canonicalize_with_parents as canon,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

/// File evidence; timestamps are diagnostic, not semantic changes.
/// ```
/// let _ = vibe_wt::ops_inspect::BaselineFileEntry::Symlink { target: "elsewhere".into() };
/// ```
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum BaselineFileEntry {
    Regular {
        size: u64,
        mtime_secs: i64,
        mtime_nanos: u32,
        executable: bool,
        sha256: String,
    },
    Symlink {
        target: String,
    },
}
/// Frozen identity, index and non-cache working bytes after hydration.
/// ```
/// let _ = std::mem::size_of::<vibe_wt::ops_inspect::AgentLaunchBaseline>();
/// ```
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct AgentLaunchBaseline {
    pub schema: u32,
    pub run_id: String,
    pub owned_by_run: bool,
    pub worktree_path: PathBuf,
    pub branch: String,
    pub head_oid: String,
    pub index_sha256: String,
    pub files: BTreeMap<String, BaselineFileEntry>,
}
/// Every removal precondition must still match the launch evidence.
/// ```
/// assert_eq!(vibe_wt::ops_inspect::UnchangedVerdict::Unchanged, vibe_wt::ops_inspect::UnchangedVerdict::Unchanged);
/// ```
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum UnchangedVerdict {
    Unchanged,
    Changed { reason: String },
}
fn invalid(reason: impl ToString) -> WtError {
    WtError::InvalidInput {
        field: "agent baseline".into(),
        reason: reason.to_string(),
    }
}
fn bytes(repo: &RepoContext, root: &Path, args: &[&str]) -> WtResult<Vec<u8>> {
    let out = repo.git(root, args)?;
    if !out.success {
        return Err(WtError::Git {
            args: args.join(" "),
            stderr: String::from_utf8_lossy(&out.stderr).into(),
            code: out.status_code,
        });
    }
    Ok(out.stdout)
}
fn index(repo: &RepoContext, root: &Path) -> WtResult<String> {
    Ok(format!(
        "{:x}",
        Sha256::digest(bytes(
            repo,
            root,
            &["--no-optional-locks", "ls-files", "--stage", "-z"]
        )?)
    ))
}
fn files(
    repo: &RepoContext,
    root: &Path,
    cfg: &ResolvedConfig,
    tracked: &BTreeSet<String>,
) -> WtResult<BTreeMap<String, BaselineFileEntry>> {
    use crate::ops_trash::{
        STRICT_DEP_CACHE_DIRS, has_valid_cachedir_tag,
        is_protected_secret_or_config_path as protected,
    };
    let mut result = BTreeMap::new();
    let mut pending = vec![(PathBuf::new(), false)];
    while let Some((dir, cache)) = pending.pop() {
        let abs = root.join(&dir);
        for ent in fs::read_dir(&abs).map_err(|e| WtError::io(&abs, e))? {
            let ent = ent.map_err(|e| WtError::io(&abs, e))?;
            let rel = dir.join(ent.file_name());
            if rel == Path::new(".git") {
                continue;
            }
            let key = rel
                .to_str()
                .ok_or_else(|| invalid("non-UTF8 baseline path"))?
                .replace('\\', "/");
            let path = root.join(&rel);
            let meta = fs::symlink_metadata(&path).map_err(|e| WtError::io(&path, e))?;
            if meta.is_dir() && !meta.file_type().is_symlink() {
                let evidence = has_valid_cachedir_tag(&path)
                    || STRICT_DEP_CACHE_DIRS.contains(&key.as_str())
                    || cfg.hydrate_cache_paths.iter().any(|p| rel.starts_with(p));
                let confirmed = !tracked.contains(&key)
                    && !protected(&rel)
                    && evidence
                    && repo
                        .git(
                            root,
                            &[
                                "--no-optional-locks",
                                "check-ignore",
                                "--quiet",
                                "--no-index",
                                "--",
                                &format!("{key}/"),
                            ],
                        )?
                        .status_code
                        == Some(0);
                pending.push((rel, cache || confirmed));
                continue;
            }
            if cache && !tracked.contains(&key) && !protected(&rel) {
                continue;
            }
            let entry = if meta.file_type().is_symlink() {
                let target = fs::read_link(&path).map_err(|e| WtError::io(&path, e))?;
                BaselineFileEntry::Symlink {
                    target: target
                        .to_str()
                        .ok_or_else(|| invalid("non-UTF8 symlink"))?
                        .into(),
                }
            } else if meta.is_file() {
                let mut options = fs::OpenOptions::new();
                options.read(true);
                #[cfg(unix)]
                {
                    use std::os::unix::fs::OpenOptionsExt;
                    options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
                }
                let mut file = options.open(&path).map_err(|e| WtError::io(&path, e))?;
                let m = file.metadata().map_err(|e| WtError::io(&path, e))?;
                if !m.is_file() {
                    return Err(invalid("baseline file changed kind"));
                }
                let mut hash = Sha256::new();
                std::io::copy(&mut file, &mut hash).map_err(|e| WtError::io(&path, e))?;
                let time = m
                    .modified()
                    .map_err(|e| WtError::io(&path, e))?
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default();
                #[cfg(unix)]
                let executable = {
                    use std::os::unix::fs::PermissionsExt;
                    m.permissions().mode() & 0o111 != 0
                };
                #[cfg(not(unix))]
                let executable = false;
                BaselineFileEntry::Regular {
                    size: m.len(),
                    mtime_secs: time.as_secs() as i64,
                    mtime_nanos: time.subsec_nanos(),
                    executable,
                    sha256: format!("{:x}", hash.finalize()),
                }
            } else {
                return Err(invalid("special baseline file"));
            };
            result.insert(key, entry);
        }
    }
    Ok(result)
}
/// Capture after hydration, including ignored non-cache files and protected cache descendants.
/// ```
/// let _ = vibe_wt::ops_inspect::capture_agent_launch_baseline;
/// ```
pub fn capture_agent_launch_baseline(
    repo: &RepoContext,
    env: &WtEnv,
    run_id: &str,
    owned_by_run: bool,
    worktree_path: &Path,
    branch: &str,
) -> WtResult<AgentLaunchBaseline> {
    let root = canon(worktree_path);
    let cfg = ResolvedConfig::load(repo, Some(&root), env, &CliConfigOverrides::default())?;
    let raw = bytes(repo, &root, &["--no-optional-locks", "ls-files", "-z"])?;
    let tracked = std::str::from_utf8(&raw)
        .map_err(invalid)?
        .split_terminator('\0')
        .map(str::to_owned)
        .collect();
    Ok(AgentLaunchBaseline {
        schema: 1,
        run_id: run_id.into(),
        owned_by_run,
        branch: branch.into(),
        head_oid: repo.git_checked(
            &root,
            &["--no-optional-locks", "rev-parse", "--verify", "HEAD"],
        )?,
        index_sha256: index(repo, &root)?,
        files: files(repo, &root, &cfg, &tracked)?,
        worktree_path: root,
    })
}
fn semantic(a: &BaselineFileEntry, b: &BaselineFileEntry) -> bool {
    match (a, b) {
        (
            BaselineFileEntry::Regular {
                size: a,
                executable: b,
                sha256: c,
                ..
            },
            BaselineFileEntry::Regular {
                size: x,
                executable: y,
                sha256: z,
                ..
            },
        ) => (a, b, c) == (x, y, z),
        (BaselineFileEntry::Symlink { target: a }, BaselineFileEntry::Symlink { target: b }) => {
            a == b
        }
        _ => false,
    }
}
/// Prove run ownership, branch/index/files, shelves, descendants and borrowers together.
/// ```
/// let _ = vibe_wt::ops_inspect::evaluate_unchanged_for_autoclean;
/// ```
pub fn evaluate_unchanged_for_autoclean(
    repo: &RepoContext,
    env: &WtEnv,
    baseline: &AgentLaunchBaseline,
    child_place_id: Option<&str>,
) -> WtResult<UnchangedVerdict> {
    let changed = |reason: &str| {
        Ok(UnchangedVerdict::Changed {
            reason: reason.into(),
        })
    };
    let root = &baseline.worktree_path;
    if !baseline.owned_by_run || gates::is_main_worktree(repo, root) {
        return changed("not a run-owned linked worktree");
    }
    if !repo.list_worktrees()?.iter().any(|w| {
        !w.is_prunable
            && !w.is_detached
            && &w.path == root
            && w.branch.as_ref() == Some(&baseline.branch)
            && w.head.as_ref() == Some(&baseline.head_oid)
    }) {
        return changed("checkout identity or HEAD changed");
    }
    if crate::branch_oid(repo, &baseline.branch)? != baseline.head_oid
        || gates::git_operation_in_progress(&gates::resolve_worktree_git_dir(repo, root)?).is_some()
    {
        return changed("branch or Git operation changed");
    }
    let doc = crate::family::FamilyStore::new(&repo.git_common_dir).read()?;
    if doc.branches.get(&crate::family::local_branch_ref(&baseline.branch)).is_some_and(|b| b.shelf_id.is_some())
        || doc.branches.values().any(|b| matches!(&b.home, crate::family::BranchHome::Deferred { place_id } if Some(place_id.as_str()) == child_place_id))
        || crate::shelf::ShelfStore::new(&repo.git_common_dir).list_shelves()?.iter().any(|m| m.branch == baseline.branch || m.place_id.as_deref() == child_place_id) { return changed("attached shelf exists"); }
    if child_place_id.is_some_and(|cid| {
        doc.places
            .values()
            .any(|p| p.parent_place.as_deref() == Some(cid))
            || doc
                .nodes
                .values()
                .any(|n| n.parent_id.as_deref() == Some(cid))
    }) {
        return changed("living child places");
    }
    let cfg = ResolvedConfig::load(repo, Some(root), env, &CliConfigOverrides::default())?;
    let configured = unmerged::collect_configured_hydrate_paths(&cfg);
    if !crate::borrow_guard::find_incoming_symlink_borrowers(
        repo,
        std::slice::from_ref(root),
        &configured,
    )?
    .is_empty()
    {
        return changed("incoming symlink borrowers");
    }
    if index(repo, root)? != baseline.index_sha256 {
        return changed("index changed");
    }
    let current = capture_agent_launch_baseline(
        repo,
        env,
        &baseline.run_id,
        baseline.owned_by_run,
        root,
        &baseline.branch,
    )?;
    if current.files.len() != baseline.files.len()
        || baseline
            .files
            .iter()
            .any(|(p, e)| current.files.get(p).is_none_or(|v| !semantic(e, v)))
    {
        return changed("non-cache files changed");
    }
    Ok(UnchangedVerdict::Unchanged)
}
/// Cleanup classification based on physical, Git and family evidence.
/// ```
/// let _ = vibe_wt::ops_inspect::AutocleanRemoveOutcome::PartialRemoval { detail: "inspect state".into() };
/// ```
#[derive(Debug)]
pub enum AutocleanRemoveOutcome {
    Removed(Box<ops_remove::RemoveReport>),
    RemovedWithPostError { detail: String },
    RetainedChanged { reason: String },
    RetainedPreStageError { detail: String },
    PartialRemoval { detail: String },
}
fn branch_ref_proven_absent(repo: &RepoContext, branch: &str) -> bool {
    matches!(repo.git(&repo.git_common_dir, &["--no-optional-locks", "--git-dir", &repo.git_common_dir.to_string_lossy(), "show-ref", "--verify", "--quiet", &format!("refs/heads/{branch}")]), Ok(out) if out.status_code == Some(1))
}
/// Borrow the continuous session guard through cleanup and reconciliation.
/// ```
/// let _ = vibe_wt::ops_inspect::run_remove_unchanged_autoclean;
/// ```
pub fn run_remove_unchanged_autoclean(
    repo: &RepoContext,
    env: &WtEnv,
    held_guard: &crate::lease::MutationLeaseGuard,
    baseline: &AgentLaunchBaseline,
    child_place_id: Option<&str>,
    yes: bool,
    on_removed: Option<&ops_remove::OnRemoved>,
) -> WtResult<AutocleanRemoveOutcome> {
    use AutocleanRemoveOutcome::*;
    let _ = held_guard;
    if let UnchangedVerdict::Changed { reason } =
        evaluate_unchanged_for_autoclean(repo, env, baseline, child_place_id)?
    {
        return Ok(RetainedChanged { reason });
    }
    let root = &baseline.worktree_path;
    let result = (|| {
        let cfg = ResolvedConfig::load(repo, Some(root), env, &CliConfigOverrides::default())?;
        let approved = crate::HookPlan::collect(
            repo,
            Some(root),
            env,
            &CliConfigOverrides::default(),
            &[crate::HookPhase::PreRemove, crate::HookPhase::PostRemove],
        )?
        .approve(&unmerged::load_approvals(env)?, yes, false)?;
        let target = ops_remove::resolve_remove_target(
            repo,
            root,
            Some(&format!("path:{}", root.display())),
        )?;
        let ctx = unmerged::PreStageAutocleanCheck {
            canon_wt: root.clone(),
            repo: repo.clone(),
            env: env.clone(),
            baseline: baseline.clone(),
            child_place_id: child_place_id.map(str::to_owned),
        };
        unmerged::with_pre_stage_autoclean(ctx, || {
            crate::family::remove_exec::run(
                repo,
                root,
                env,
                &cfg,
                &target,
                &ops_remove::RemoveOptions {
                    target: Some(format!("path:{}", root.display())),
                    force_delete: true,
                    no_cd: true,
                    yes,
                    ..Default::default()
                },
                &approved,
                None,
                root,
                on_removed,
            )
        })
    })();
    match result {
        Ok(report)
            if !root.exists()
                && report.branch_deleted
                && branch_ref_proven_absent(repo, &baseline.branch) =>
        {
            Ok(Removed(Box::new(report)))
        }
        Ok(_) if !root.exists() => Ok(PartialRemoval {
            detail: format!(
                "place moved to trash, but branch `refs/heads/{}` remained present",
                baseline.branch
            ),
        }),
        Ok(_) => Ok(RetainedPreStageError {
            detail: "removal returned without staging worktree".into(),
        }),
        Err(WtError::SafetyGate { gate, reason, .. })
            if gate == "autoclean-changed-at-commit-boundary" =>
        {
            Ok(RetainedChanged { reason })
        }
        Err(err) => {
            let detail = crate::display::strip_spec_uris(&err.to_string());
            let absent = branch_ref_proven_absent(repo, &baseline.branch);
            let wts = repo.list_worktrees();
            let live = wts
                .as_ref()
                .map(|w| w.iter().any(|w| canon(&w.path) == *root && !w.is_prunable))
                .unwrap_or(false);
            let any = wts
                .as_ref()
                .map(|w| w.iter().any(|w| canon(&w.path) == *root))
                .unwrap_or(true);
            match crate::family::FamilyStore::new(&repo.git_common_dir).read() {
                Ok(doc) => {
                    let place = doc
                        .places
                        .values()
                        .any(|p| canon(Path::new(&p.path)) == *root)
                        || child_place_id.is_some_and(|id| doc.places.contains_key(id));
                    let pending = doc.pending.values().any(|p| {
                        canon(Path::new(&p.expected_path)) == *root
                            || child_place_id.is_some_and(|id| p.node_id == id)
                    });
                    if !root.exists() && !any && absent && !place && !pending {
                        Ok(RemovedWithPostError { detail })
                    } else if root.is_dir() && live && !pending {
                        Ok(RetainedPreStageError { detail })
                    } else {
                        Ok(PartialRemoval {
                            detail: if !root.exists() && !absent {
                                format!(
                                    "place moved to trash, but branch `refs/heads/{}` survived ({detail})",
                                    baseline.branch
                                )
                            } else {
                                detail
                            },
                        })
                    }
                }
                Err(e) => {
                    let detail = format!(
                        "{detail}; family read check failed: {}",
                        crate::display::strip_spec_uris(&e.to_string())
                    );
                    Ok(if root.is_dir() && live {
                        RetainedPreStageError { detail }
                    } else {
                        PartialRemoval { detail }
                    })
                }
            }
        }
    }
}
