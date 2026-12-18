specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::{SubtreeOpFailpoint as F, accumulate::precondition as err};
use crate::{RepoContext, WtError, WtResult, ops_journal::PendingSubtreeSymlinkRecord};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Component, Path, PathBuf},
};
use vibe_reflink::{CapabilityCache, LinkMode, LinkOptions};

pub(super) fn metadata(p: &Path) -> WtResult<Option<fs::Metadata>> {
    match fs::symlink_metadata(p) {
        Ok(m) => Ok(Some(m)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(WtError::io(p, e)),
    }
}
pub(super) fn ancestors(p: &Path) -> WtResult<()> {
    for ancestor in p.ancestors() {
        if let Some(m) = metadata(ancestor)? {
            if !m.is_dir() || vibe_reflink::is_symlink_or_junction(&m) {
                return Err(err(format!("unsafe ancestor {}", ancestor.display())));
            }
        } else {
            return Err(err(format!("missing ancestor {}", ancestor.display())));
        }
    }
    Ok(())
}
fn relative(p: &Path) -> WtResult<()> {
    if p.as_os_str().is_empty() || p.components().any(|c| !matches!(c, Component::Normal(_))) {
        return Err(err("unsafe relative snapshot path"));
    }
    Ok(())
}
fn contained(root: &Path, rel: &Path) -> WtResult<PathBuf> {
    relative(rel)?;
    ancestors(root)?;
    let dst = root.join(rel);
    ancestors(dst.parent().ok_or_else(|| err("missing parent"))?)?;
    Ok(dst)
}
pub(super) fn remove(p: &Path) -> WtResult<()> {
    if let Some(m) = metadata(p)? {
        if m.is_dir() && !vibe_reflink::is_symlink_or_junction(&m) {
            fs::remove_dir_all(p).map_err(|e| WtError::io(p, e))?;
        } else if m.is_dir() {
            fs::remove_dir(p).map_err(|e| WtError::io(p, e))?;
        } else {
            fs::remove_file(p).map_err(|e| WtError::io(p, e))?;
        }
    }
    Ok(())
}
fn link(raw: &Path, dst: &Path, directory: bool) -> WtResult<()> {
    #[cfg(unix)]
    let result = {
        let _ = directory;
        std::os::unix::fs::symlink(raw, dst)
    };
    #[cfg(windows)]
    let result = if directory {
        std::os::windows::fs::symlink_dir(raw, dst)
    } else {
        std::os::windows::fs::symlink_file(raw, dst)
    };
    result.map_err(|e| WtError::io(dst, e))
}
fn entries(p: &Path) -> WtResult<Vec<PathBuf>> {
    let mut result = fs::read_dir(p)
        .map_err(|e| WtError::io(p, e))?
        .map(|e| e.map(|e| e.path()).map_err(|e| WtError::io(p, e)))
        .collect::<WtResult<Vec<_>>>()?;
    result.sort();
    Ok(result)
}
pub(crate) fn compute_owned_digest_nofollow(path: &Path) -> WtResult<String> {
    fn hash(p: &Path, h: &mut Sha256) -> WtResult<()> {
        let m = fs::symlink_metadata(p).map_err(|e| WtError::io(p, e))?;
        if vibe_reflink::is_symlink_or_junction(&m) {
            h.update(b"link\0");
            h.update(
                fs::read_link(p)
                    .map_err(|e| WtError::io(p, e))?
                    .as_os_str()
                    .as_encoded_bytes(),
            );
        } else if m.is_file() {
            h.update(b"file\0");
            h.update(Sha256::digest(fs::read(p).map_err(|e| WtError::io(p, e))?));
        } else if m.is_dir() {
            h.update(b"dir\0");
            for child in entries(p)? {
                let name = child
                    .file_name()
                    .ok_or_else(|| err("incomplete subtree operation state"))?
                    .as_encoded_bytes();
                h.update((name.len() as u64).to_le_bytes());
                h.update(name);
                hash(&child, h)?;
            }
            h.update(b"end\0");
        } else {
            return Err(err("unsupported owned object"));
        }
        Ok(())
    }
    let m = fs::symlink_metadata(path).map_err(|e| WtError::io(path, e))?;
    if m.is_file() && !vibe_reflink::is_symlink_or_junction(&m) {
        return Ok(format!(
            "file:{:x}",
            Sha256::digest(fs::read(path).map_err(|e| WtError::io(path, e))?)
        ));
    }
    if !m.is_dir() || vibe_reflink::is_symlink_or_junction(&m) {
        return Err(err("owned root replaced"));
    }
    let mut h = Sha256::new();
    hash(path, &mut h)?;
    Ok(format!("dir:{:x}", h.finalize()))
}
fn capture_path(root: &Path, rel: &Path) {
    if let Ok(repo) = crate::RepoContext::discover(root) {
        crate::local_history::hooks::before_paths_mutation(
            &repo.git_common_dir,
            root,
            &crate::WtEnv::from_process(),
            &[rel.to_owned()],
            None,
            crate::local_history::HistoryReason::BeforeMerge,
            Some("subtree symlink"),
        );
    }
}
pub(crate) fn materialize_parent_symlinks(
    wt_root: &Path,
    resolve_origin_root: Option<&Path>,
    old_parent_roots: &[PathBuf],
    dry_run: bool,
    fp: F,
    ledger: &mut Vec<PendingSubtreeSymlinkRecord>,
    mut on_persist: impl FnMut(&[PendingSubtreeSymlinkRecord]) -> WtResult<()>,
) -> WtResult<Vec<PathBuf>> {
    fn walk(p: &Path, into: &mut Vec<PathBuf>) -> WtResult<()> {
        for child in entries(p)? {
            if child.file_name().is_some_and(|s| s == ".git") {
                continue;
            }
            let m = fs::symlink_metadata(&child).map_err(|e| WtError::io(&child, e))?;
            if vibe_reflink::is_symlink_or_junction(&m) {
                into.push(child);
            } else if m.is_dir() {
                walk(&child, into)?;
            }
        }
        Ok(())
    }
    ancestors(wt_root)?;
    let roots = old_parent_roots
        .iter()
        .map(|p| fs::canonicalize(p).map_err(|e| WtError::io(p, e)))
        .collect::<WtResult<Vec<_>>>()?;
    let mut links = vec![];
    walk(wt_root, &mut links)?;
    let mut plans = vec![];
    for p in links {
        let rel = p
            .strip_prefix(wt_root)
            .map_err(|e| err(e.to_string()))?
            .to_path_buf();
        let raw = fs::read_link(&p).map_err(|e| WtError::io(&p, e))?;
        let origin = resolve_origin_root.unwrap_or(wt_root).join(&rel);
        let resolved = fs::canonicalize(
            origin
                .parent()
                .ok_or_else(|| err("incomplete subtree operation state"))?
                .join(&raw),
        )
        .map_err(|e| err(format!("dangling symlink {}: {e}", p.display())))?;
        if roots.iter().any(|root| resolved.starts_with(root)) {
            plans.push((rel, raw, resolved));
        }
    }
    let mut result = vec![];
    for (rel, raw, source) in plans {
        result.push(rel.clone());
        if dry_run {
            continue;
        }
        let dst = contained(wt_root, &rel)?;
        let stage = dst
            .parent()
            .ok_or_else(|| err("incomplete subtree operation state"))?
            .join(format!(
                ".vwt-subtree-stage-{}",
                crate::ops_journal::next_op_id()
            ));
        let directory = fs::metadata(&source)
            .map_err(|e| WtError::io(&source, e))?
            .is_dir();
        if metadata(&stage)?.is_some() {
            return Err(err("staging path already exists"));
        }
        let opts = LinkOptions::with_link_mode(LinkMode::Auto);
        let cache = CapabilityCache::new();
        let copy = if directory {
            vibe_reflink::link_tree(&source, &stage, opts, &cache)
        } else {
            vibe_reflink::link_file(&source, &stage, opts, &cache)
        };
        if let Err(e) = copy {
            remove(&stage)?;
            return Err(err(e.to_string()));
        }
        let digest = match compute_owned_digest_nofollow(&stage) {
            Ok(digest) => digest,
            Err(e) => {
                remove(&stage)?;
                return Err(e);
            }
        };
        capture_path(wt_root, &rel);
        ledger.push(PendingSubtreeSymlinkRecord {
            wt_root: wt_root.into(),
            rel_path: rel,
            original_raw_target: raw,
            was_dir_link: directory,
            staged_path: Some(stage.clone()),
            installed_digest: digest,
            rollback_done: false,
        });
        if let Err(e) = on_persist(ledger) {
            remove(&stage)?;
            return Err(e);
        }
        remove(&dst)?;
        if matches!(
            fp,
            F::AfterSymlinkUnlinkBeforeRename | F::CrashAfterSymlinkUnlinkBeforeRenameLeaveOnDisk
        ) {
            return Err(err(format!("injected {fp:?}")));
        }
        fs::rename(&stage, &dst).map_err(|e| WtError::io(&dst, e))?;
        ledger
            .last_mut()
            .ok_or_else(|| err("incomplete subtree operation state"))?
            .staged_path = None;
        on_persist(ledger)?;
        if fp == F::AfterFirstSymlinkReplaced && ledger.len() == 1 {
            return Err(err("injected link replacement failure"));
        }
    }
    Ok(result)
}
pub(crate) fn rollback_materialized_symlink_record(
    s: &PendingSubtreeSymlinkRecord,
) -> WtResult<()> {
    let dst = contained(&s.wt_root, &s.rel_path)?;
    if let Some(stage) = &s.staged_path {
        if stage.parent() != dst.parent() || stage == &dst {
            return Err(err("unsafe recorded stage"));
        }
        if metadata(stage)?.is_some() && compute_owned_digest_nofollow(stage)? != s.installed_digest
        {
            return Err(err("stage content ownership changed"));
        }
    }
    // Validate both objects before deleting either one.
    let existing = metadata(&dst)?;
    if let Some(m) = &existing {
        if vibe_reflink::is_symlink_or_junction(m) {
            if fs::read_link(&dst).map_err(|e| WtError::io(&dst, e))? != s.original_raw_target {
                return Err(err("original symlink target changed"));
            }
        } else if compute_owned_digest_nofollow(&dst)? != s.installed_digest {
            return Err(err("materialized content ownership changed"));
        }
    }
    if let Some(stage) = &s.staged_path {
        remove(stage)?;
    }
    if existing.is_some_and(|m| vibe_reflink::is_symlink_or_junction(&m)) {
        return Ok(());
    }
    capture_path(&s.wt_root, &s.rel_path);
    remove(&dst)?;
    link(&s.original_raw_target, &dst, s.was_dir_link)
}
pub(crate) fn copy_uncommitted_snapshot(
    repo: &RepoContext,
    src_wt: &Path,
    dst_wt: &Path,
) -> WtResult<Vec<PathBuf>> {
    let out = repo.git(
        src_wt,
        &[
            "--no-optional-locks",
            "status",
            "--porcelain=v1",
            "-z",
            "-uall",
        ],
    )?;
    if !out.success {
        return Err(err("snapshot status failed"));
    }
    let raw = std::str::from_utf8(&out.stdout).map_err(|e| err(e.to_string()))?;
    let mut rows = raw.split('\0').filter(|s| !s.is_empty());
    let mut paths = std::collections::BTreeSet::new();
    while let Some(row) = rows.next() {
        if row.len() < 4 {
            return Err(err("invalid porcelain record"));
        }
        paths.insert(PathBuf::from(&row[3..]));
        if row.as_bytes()[..2].iter().any(|c| matches!(c, b'R' | b'C')) {
            paths.insert(PathBuf::from(
                rows.next().ok_or_else(|| err("missing rename source"))?,
            ));
        }
    }
    for rel in &paths {
        relative(rel)?;
        let source = src_wt.join(rel);
        let dst = dst_wt.join(rel);
        // Create missing ancestors one at a time; never traverse a destination link.
        let mut parent = dst_wt.to_path_buf();
        ancestors(&parent)?;
        for part in rel
            .parent()
            .ok_or_else(|| err("incomplete subtree operation state"))?
            .components()
        {
            parent.push(part);
            if metadata(&parent)?.is_none() {
                fs::create_dir(&parent).map_err(|e| WtError::io(&parent, e))?;
            }
            ancestors(&parent)?;
        }
        ancestors(
            source
                .parent()
                .ok_or_else(|| err("incomplete subtree operation state"))?,
        )?;
        match metadata(&source)? {
            None => remove(&dst)?,
            Some(m) if vibe_reflink::is_symlink_or_junction(&m) => {
                remove(&dst)?;
                link(
                    &fs::read_link(&source).map_err(|e| WtError::io(&source, e))?,
                    &dst,
                    source.is_dir(),
                )?;
            }
            Some(m) if m.is_file() => {
                remove(&dst)?;
                vibe_reflink::link_file(
                    &source,
                    &dst,
                    LinkOptions::with_link_mode(LinkMode::Auto).with_force_overwrite(true),
                    &CapabilityCache::new(),
                )
                .map_err(|e| err(e.to_string()))?;
            }
            _ => return Err(err("unsupported snapshot entry")),
        }
    }
    Ok(paths.into_iter().collect())
}
