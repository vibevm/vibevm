//! Recursive directory-tree linking with symlink-escape protection and deferred permissions.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW");

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use walkdir::WalkDir;

use crate::ops::{
    create_dir_junction, link_file, make_dir_owner_writable, prepare_destination, preserve_symlink,
    remove_existing_entry,
};
use crate::path_guard::{absolutize, ensure_path_within_root};
use crate::{CapabilityCache, CopyStats, LinkError, LinkMode, LinkOptions};

/// Recursively materialize a file or directory tree from `src` to `dst`.
///
/// - Uses `symlink_metadata()` everywhere and preserves internal symlinks verbatim.
/// - Enforces [`ensure_path_within_root`] on every destination entry.
/// - Tolerates vanished (`NotFound`) source entries when `opts.tolerate_vanished` is set.
/// - Restores Unix directory permissions in reverse depth order *after* populating read-only dirs.
/// - In [`LinkMode::Symlink`], links a directory directly via [`create_dir_junction`].
///
/// ```
/// use vibe_reflink::{CapabilityCache, LinkMode, LinkOptions, link_tree};
///
/// let dir = tempfile::tempdir().unwrap();
/// let src = dir.path().join("src");
/// std::fs::create_dir_all(src.join("nested")).unwrap();
/// std::fs::write(src.join("nested/a.txt"), b"alpha").unwrap();
///
/// let dst = dir.path().join("dst");
/// let cache = CapabilityCache::new();
/// let stats = link_tree(&src, &dst, LinkOptions::with_link_mode(LinkMode::Copy), &cache).unwrap();
/// assert_eq!(stats.files, 1);
/// assert_eq!(std::fs::read(dst.join("nested/a.txt")).unwrap(), b"alpha");
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW"
)]
pub fn link_tree(
    src: &Path,
    dst: &Path,
    opts: LinkOptions,
    cache: &CapabilityCache,
) -> Result<CopyStats, LinkError> {
    let root_meta = match fs::symlink_metadata(src) {
        Ok(meta) => meta,
        Err(err) if err.kind() == io::ErrorKind::NotFound && opts.tolerate_vanished => {
            return Ok(CopyStats {
                skipped: 1,
                ..CopyStats::default()
            });
        }
        Err(err) => return Err(LinkError::io(src, err)),
    };

    if !root_meta.is_dir() {
        return link_file(src, dst, opts, cache);
    }

    if opts.mode == LinkMode::Symlink {
        prepare_destination(dst, opts.force_overwrite)?;
        let abs_src = absolutize(src)?;
        create_dir_junction(dst, &abs_src)?;
        return Ok(CopyStats {
            symlinked_entries: 1,
            ..CopyStats::default()
        });
    }

    prepare_destination_root_dir(dst, opts.force_overwrite)?;

    let mut stats = CopyStats::default();
    let mut deferred_dirs: Vec<(PathBuf, fs::Permissions, Option<SystemTime>)> = Vec::new();
    deferred_dirs.push((
        dst.to_path_buf(),
        root_meta.permissions(),
        root_meta.modified().ok(),
    ));

    for entry_res in WalkDir::new(src).follow_links(false) {
        let entry = match entry_res {
            Ok(entry) => entry,
            Err(err) => {
                if opts.tolerate_vanished
                    && err
                        .io_error()
                        .is_some_and(|io_err| io_err.kind() == io::ErrorKind::NotFound)
                {
                    stats.skipped = stats.skipped.saturating_add(1);
                    continue;
                }
                let err_path = err.path().unwrap_or(src).to_path_buf();
                let io_err = err
                    .into_io_error()
                    .unwrap_or_else(|| io::Error::other("directory walk failed"));
                return Err(LinkError::io(err_path, io_err));
            }
        };

        let entry_path = entry.path();
        let rel = match entry_path.strip_prefix(src) {
            Ok(rel) => rel,
            Err(_) => continue,
        };
        if rel.as_os_str().is_empty() {
            continue;
        }

        let target_dst = dst.join(rel);
        ensure_path_within_root(dst, &target_dst)?;

        let meta = match fs::symlink_metadata(entry_path) {
            Ok(meta) => meta,
            Err(err) if err.kind() == io::ErrorKind::NotFound && opts.tolerate_vanished => {
                stats.skipped = stats.skipped.saturating_add(1);
                continue;
            }
            Err(err) => return Err(LinkError::io(entry_path, err)),
        };

        if meta.file_type().is_symlink() {
            let sub = preserve_symlink(entry_path, &target_dst, opts)?;
            stats.merge(sub);
        } else if meta.is_dir() {
            ensure_writable_dir(&target_dst, opts.force_overwrite)?;
            deferred_dirs.push((target_dst, meta.permissions(), meta.modified().ok()));
        } else {
            let sub = link_file(entry_path, &target_dst, opts, cache)?;
            stats.merge(sub);
        }
    }

    restore_deferred_dirs(deferred_dirs, opts.preserve_mtime)?;
    Ok(stats)
}

fn prepare_destination_root_dir(dst: &Path, force_overwrite: bool) -> Result<(), LinkError> {
    match fs::symlink_metadata(dst) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_dir() {
                if !force_overwrite {
                    return Err(LinkError::DestinationExists {
                        path: dst.to_path_buf(),
                    });
                }
                remove_existing_entry(dst, &meta)?;
                fs::create_dir_all(dst).map_err(|err| LinkError::io(dst, err))?;
            } else {
                make_dir_owner_writable(dst, &meta)?;
            }
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            fs::create_dir_all(dst).map_err(|err| LinkError::io(dst, err))?;
        }
        Err(err) => return Err(LinkError::io(dst, err)),
    }
    Ok(())
}

fn ensure_writable_dir(dir: &Path, force_overwrite: bool) -> Result<(), LinkError> {
    match fs::symlink_metadata(dir) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_dir() {
                if !force_overwrite {
                    return Err(LinkError::DestinationExists {
                        path: dir.to_path_buf(),
                    });
                }
                remove_existing_entry(dir, &meta)?;
                fs::create_dir(dir).map_err(|err| LinkError::io(dir, err))?;
            } else {
                make_dir_owner_writable(dir, &meta)?;
            }
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            fs::create_dir_all(dir).map_err(|err| LinkError::io(dir, err))?;
        }
        Err(err) => return Err(LinkError::io(dir, err)),
    }
    Ok(())
}

fn restore_deferred_dirs(
    deferred: Vec<(PathBuf, fs::Permissions, Option<SystemTime>)>,
    preserve_mtime: bool,
) -> Result<(), LinkError> {
    for (dir_path, perms, mtime) in deferred.into_iter().rev() {
        if preserve_mtime
            && let Some(ts) = mtime
            && let Ok(handle) = File::open(&dir_path)
        {
            let _ = handle.set_modified(ts);
        }
        fs::set_permissions(&dir_path, perms).map_err(|err| LinkError::io(&dir_path, err))?;
    }
    Ok(())
}
