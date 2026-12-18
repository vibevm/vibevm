//! Place disposition, reversible file carry, and sequential merge batches.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use crate::family::{BranchHome, FamilyStore, local_branch_ref};
use crate::ops_journal::{CarriedFileUndo, DeletedBranchUndo, MergeUndoExtra};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::Component,
};
use target_resolve::pre;
fn invalid(reason: impl Into<String>) -> WtError {
    WtError::InvalidInput {
        field: "carry".into(),
        reason: reason.into(),
    }
}
pub(crate) fn relative(path: &Path) -> WtResult<String> {
    if path.as_os_str().is_empty()
        || path.components().any(|c| {
            !matches!(c, Component::Normal(_)) || c.as_os_str().eq_ignore_ascii_case(".git")
        })
    {
        return Err(invalid(
            "carry path must be relative without .., absolute prefixes, or .git",
        ));
    }
    path.to_str()
        .map(str::to_owned)
        .ok_or_else(|| invalid("non-UTF8 carry path"))
}
fn checked_path(root: &Path, rel: &str, missing: bool) -> WtResult<PathBuf> {
    relative(Path::new(rel))?;
    crate::ops_trash::dir_identity_nofollow(root)?;
    let mut path = root.to_path_buf();
    let parts: Vec<_> = Path::new(rel).components().collect();
    for (i, part) in parts.iter().enumerate() {
        path.push(part.as_os_str());
        match fs::symlink_metadata(&path) {
            Ok(m)
                if vibe_reflink::is_symlink_or_junction(&m)
                    || (if i + 1 == parts.len() {
                        !m.is_file()
                    } else {
                        !m.is_dir()
                    }) =>
            {
                return Err(invalid(format!(
                    "not a regular no-follow carry path: {}",
                    path.display()
                )));
            }
            Ok(_) => (),
            Err(e) if missing && e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(WtError::io(&path, e)),
        }
    }
    Ok(path)
}
pub(crate) fn validate_paths(
    source: &Path,
    target: Option<&Path>,
    paths: &[PathBuf],
) -> WtResult<Vec<String>> {
    let mut result = BTreeSet::new();
    for path in paths {
        let rel = relative(path)?;
        checked_path(source, &rel, false)?;
        if let Some(t) = target {
            checked_path(t, &rel, true)?;
        }
        result.insert(rel);
    }
    Ok(result.into_iter().collect())
}
pub(crate) fn read_file(root: &Path, rel: &str) -> WtResult<Vec<u8>> {
    let path = checked_path(root, rel, false)?;
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let mut file = options.open(&path).map_err(|e| WtError::io(&path, e))?;
    let m = file.metadata().map_err(|e| WtError::io(&path, e))?;
    if !m.is_file() || vibe_reflink::is_symlink_or_junction(&m) {
        return Err(invalid("not a regular carry file"));
    }
    let mut bytes = vec![];
    file.read_to_end(&mut bytes)
        .map_err(|e| WtError::io(path, e))?;
    Ok(bytes)
}
pub(crate) fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn write_file(root: &Path, rel: &str, bytes: &[u8]) -> WtResult<()> {
    let path = checked_path(root, rel, true)?;
    let parent = path.parent().ok_or_else(|| invalid("missing parent"))?;
    fs::create_dir_all(parent).map_err(|e| WtError::io(parent, e))?;
    checked_path(root, rel, true)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent).map_err(|e| WtError::io(parent, e))?;
    temp.write_all(bytes).map_err(|e| WtError::io(&path, e))?;
    temp.as_file()
        .sync_all()
        .map_err(|e| WtError::io(&path, e))?;
    checked_path(root, rel, true)?;
    temp.persist(&path)
        .map_err(|e| WtError::io(path, e.error))?;
    Ok(())
}
fn capture_carry(repo: &RepoContext, target: &Path, paths: &[PathBuf], id: Option<&str>) {
    crate::local_history::hooks::before_paths_mutation(
        &repo.git_common_dir,
        target,
        &crate::WtEnv::from_process(),
        paths,
        id,
        crate::local_history::HistoryReason::BeforeMerge,
        Some("merge carry"),
    );
}
pub(crate) fn carry(
    repo: &RepoContext,
    source: &Path,
    target: Option<&Path>,
    paths: &[PathBuf],
    extra: &mut MergeUndoExtra,
) -> WtResult<Vec<String>> {
    if paths.is_empty() {
        return Ok(vec![]);
    }
    let target = target.ok_or_else(|| pre("carry requires a checked-out target worktree"))?;
    let names = validate_paths(source, Some(target), paths)?;
    let id = crate::ops_journal::next_op_id();
    let dir = backup_dir(repo, &id, true)?;
    capture_carry(repo, target, paths, Some(&id));
    extra.carry_backup_id = Some(id);
    for rel in &names {
        let copy = || -> WtResult<CarriedFileUndo> {
            let bytes = read_file(source, rel)?;
            let dest = checked_path(target, rel, true)?;
            let exists = fs::symlink_metadata(&dest).is_ok();
            if exists {
                write_file(&dir, rel, &read_file(target, rel)?)?;
            }
            write_file(target, rel, &bytes)?;
            Ok(CarriedFileUndo {
                rel_path: rel.clone(),
                existed_before: exists,
                backup_rel: exists.then(|| rel.clone()),
                target_after_sha256: digest(&bytes),
            })
        };
        match copy() {
            Ok(rec) => extra.carried_files.push(rec),
            Err(e) => {
                restore_carry(repo, target, extra, false)?;
                return Err(e);
            }
        }
    }
    Ok(names)
}
fn backup_dir(repo: &RepoContext, id: &str, create: bool) -> WtResult<PathBuf> {
    relative(Path::new(id))?;
    if Path::new(id).components().count() != 1 {
        return Err(invalid("invalid carry backup ID"));
    }
    let mut path = repo.git_common_dir.clone();
    crate::ops_trash::dir_identity_nofollow(&path)?;
    for part in ["vwt", "merge-carry", id] {
        path.push(part);
        if create {
            match fs::create_dir(&path) {
                Ok(()) => (),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
                Err(e) => return Err(WtError::io(&path, e)),
            }
        }
        crate::ops_trash::dir_identity_nofollow(&path)?;
    }
    Ok(path)
}
pub(crate) fn restore_carry(
    repo: &RepoContext,
    target: &Path,
    extra: &MergeUndoExtra,
    dry: bool,
) -> WtResult<()> {
    let backup = extra
        .carry_backup_id
        .as_ref()
        .map(|id| backup_dir(repo, id, false))
        .transpose()?;
    for file in &extra.carried_files {
        if digest(&read_file(target, &file.rel_path)?) != file.target_after_sha256 {
            return Err(pre(format!(
                "carried target file changed after merge: {}",
                file.rel_path
            )));
        }
        if file.existed_before {
            read_file(
                backup
                    .as_deref()
                    .ok_or_else(|| invalid("missing carry backup"))?,
                file.backup_rel
                    .as_deref()
                    .ok_or_else(|| invalid("missing backup path"))?,
            )?;
        }
    }
    if !dry {
        if !extra.carried_files.is_empty() {
            let paths: Vec<_> = extra
                .carried_files
                .iter()
                .map(|f| PathBuf::from(&f.rel_path))
                .collect();
            capture_carry(repo, target, &paths, extra.carry_backup_id.as_deref());
        }
        for file in extra.carried_files.iter().rev() {
            if file.existed_before {
                let bytes = read_file(
                    backup
                        .as_deref()
                        .ok_or_else(|| invalid("missing carry backup"))?,
                    file.backup_rel
                        .as_deref()
                        .ok_or_else(|| invalid("missing backup path"))?,
                )?;
                write_file(target, &file.rel_path, &bytes)?;
            } else {
                let path = checked_path(target, &file.rel_path, false)?;
                fs::remove_file(&path).map_err(|e| WtError::io(path, e))?;
            }
        }
    }
    Ok(())
}
pub(crate) fn partition(
    repo: &RepoContext,
    source: &Path,
    branch: &str,
    target: &str,
    new: &str,
) -> WtResult<(Vec<(String, String)>, Vec<String>)> {
    let doc = crate::family::overlay_live_inventory(&FamilyStore::new(&repo.git_common_dir))?;
    let place = doc
        .places
        .values()
        .find(|p| Path::new(&p.path) == source)
        .ok_or_else(|| pre("source place disappeared"))?;
    let (mut integrated, mut remaining) = (vec![], vec![]);
    for b in doc.branches.values().filter(|b| {
        b.full_ref != local_branch_ref(branch)
            && b.full_ref != local_branch_ref(target)
            && matches!(&b.home, BranchHome::Deferred { place_id } if place_id == &place.id)
    }) {
        let tip = resolve_ref_commit(repo, &b.full_ref)?
            .ok_or_else(|| pre("deferred branch disappeared"))?;
        if !deferred_branch::has_shelf(repo, &doc, &b.name)? && is_ancestor(repo, &tip, new)? {
            integrated.push((b.name.clone(), tip));
        } else {
            remaining.push(b.name.clone());
        }
    }
    Ok((integrated, remaining))
}
pub(crate) fn delete_branch(
    repo: &RepoContext,
    branch: &str,
    tip: &str,
) -> WtResult<DeletedBranchUndo> {
    if repo
        .list_worktrees()?
        .iter()
        .any(|w| w.branch.as_deref() == Some(branch))
    {
        return Err(pre("branch became checked out"));
    }
    let backup_ref = crate::ops_journal::backup_refs::create_unified_backup_ref_at_common(
        &repo.git_common_dir,
        branch,
        tip,
    )?;
    repo.git_checked(
        &repo.git_common_dir,
        &["update-ref", "-d", &local_branch_ref(branch), tip],
    )?;
    crate::family::record_deleted_branch(&FamilyStore::new(&repo.git_common_dir), branch)?;
    Ok(DeletedBranchUndo {
        branch: branch.into(),
        tip_oid: tip.into(),
        backup_ref,
    })
}
pub(crate) fn switch_retained(
    repo: &RepoContext,
    env: &WtEnv,
    source: &Path,
    branch: &str,
    next: &str,
    opts: &MergeOptions,
) -> WtResult<()> {
    if !repo
        .list_worktrees()?
        .iter()
        .any(|w| w.path == source && w.branch.as_deref() == Some(branch))
    {
        return Err(pre("source attachment changed before switch"));
    }
    crate::ops_switch::run_switch_in_place(
        source,
        env,
        &crate::InPlaceSwitchOptions {
            target: next.into(),
            in_place: None,
            create: false,
            base: None,
            execute: vec![],
            no_cd: true,
            yes: opts.yes,
            is_tty: opts.is_tty,
        },
    )?;
    Ok(())
}
#[derive(Debug, Clone)]
/// ```
/// use vibe_wt::ops_merge::MergeBatchItem;
/// ```
pub struct MergeBatchItem {
    pub worktree_path: Option<PathBuf>,
    pub branch: Option<String>,
    pub target: Option<String>,
    pub rebase: bool,
    pub squash: bool,
    pub keep: bool,
    pub carry_paths: Vec<PathBuf>,
}
#[derive(Debug)]
/// ```
/// use vibe_wt::ops_merge::MergeBatchItemResult;
/// ```
pub struct MergeBatchItemResult {
    pub label: String,
    pub outcome: Result<MergeReport, String>,
}
#[derive(Debug)]
/// ```
/// use vibe_wt::ops_merge::MergeBatchReport;
/// ```
pub struct MergeBatchReport {
    pub group_id: String,
    pub results: Vec<MergeBatchItemResult>,
}
/// ```
/// use vibe_wt::ops_merge::run_merge_batch;
/// ```
pub fn run_merge_batch(
    cwd: &Path,
    env: &WtEnv,
    items: &[MergeBatchItem],
) -> WtResult<MergeBatchReport> {
    let group_id = crate::ops_journal::next_op_id();
    let results = items
        .iter()
        .map(|i| {
            let path = i.worktree_path.as_deref().unwrap_or(cwd);
            let label = i
                .branch
                .clone()
                .unwrap_or_else(|| path.display().to_string());
            let outcome = if let Some(branch) = &i.branch {
                target_resolve::validate_branch_merge_cli_flags(
                    Some(branch),
                    i.rebase,
                    i.squash,
                    None,
                    &i.carry_paths,
                    false,
                )
                .and_then(|_| {
                    run_merge_branch(
                        cwd,
                        env,
                        &MergeBranchOptions {
                            source_branch: branch.clone(),
                            target: i.target.clone(),
                            keep_branch: i.keep,
                            group_id: Some(group_id.clone()),
                            ..Default::default()
                        },
                    )
                })
            } else {
                run_merge(
                    path,
                    env,
                    &MergeOptions {
                        target: i.target.clone(),
                        rebase: i.rebase,
                        squash: i.squash,
                        keep: i.keep,
                        carry_paths: i.carry_paths.clone(),
                        group_id: Some(group_id.clone()),
                        ..Default::default()
                    },
                )
            };
            MergeBatchItemResult {
                label,
                outcome: outcome.map_err(|e| e.to_string()),
            }
        })
        .collect();
    Ok(MergeBatchReport { group_id, results })
}
