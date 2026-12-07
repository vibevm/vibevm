//! Recursive directory-tree linking with symlink-escape protection and deferred permissions.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS");

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::platform::{self, CloneOutcome};
use crate::pool::{Submit, with_copy_pool};
use crate::progress::Counters;
use crate::{TreeCoverage, TreeRun, TreeSummary, is_symlink_or_junction};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::ops::{
    create_dir_junction, ensure_parent_dir, link_file_using, make_dir_owner_writable,
    prepare_destination, preserve_symlink, remove_existing_entry,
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
    implements = "spec://org.vibevm.core/vibevm/common/PROP-072#VIBEDEPS-HYGIENE-AND-CAS"
)]
pub fn link_tree(
    src: &Path,
    dst: &Path,
    opts: LinkOptions,
    cache: &CapabilityCache,
) -> Result<CopyStats, LinkError> {
    let run = TreeRun::default();
    execute(src, dst, opts, cache, &run, false).map(|summary| summary.known)
}

/// Materialize a whole subtree, optionally reporting progress. On macOS an
/// absent destination permits an opaque directory clone for `Auto`/`Reflink`
/// with mtime preservation and no per-entry vanished-file policy. Use
/// [`link_tree`] when exact file counts are required. The caller must control
/// the source and destination hierarchies for the duration of the operation.
///
/// ```
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// use vibe_reflink::{CapabilityCache, LinkMode, LinkOptions, TreeRun, link_tree_with};
/// let dir = tempfile::tempdir()?;
/// let src = dir.path().join("file");
/// std::fs::write(&src, b"copy me")?;
/// let result = link_tree_with(&src, &dir.path().join("copy"),
///     LinkOptions::with_link_mode(LinkMode::Copy), &CapabilityCache::new(), &TreeRun::default())?;
/// assert_eq!(result.known.bytes, 7);
/// # Ok(()) }
/// ```
pub fn link_tree_with(
    src: &Path,
    dst: &Path,
    opts: LinkOptions,
    cache: &CapabilityCache,
    run: &TreeRun<'_>,
) -> Result<TreeSummary, LinkError> {
    execute(src, dst, opts, cache, run, true)
}

fn execute(
    src: &Path,
    dst: &Path,
    opts: LinkOptions,
    cache: &CapabilityCache,
    run: &TreeRun<'_>,
    opaque_ok: bool,
) -> Result<TreeSummary, LinkError> {
    let counters = Counters::default();
    let tree = Tree {
        opts,
        cache,
        counters: &counters,
    };
    counters.observe(run.progress, || {
        let mut dirs = Vec::new();
        let cloned = with_copy_pool(run, opts, &counters, |submit, cancelled| {
            tree.materialize(src, dst, opaque_ok, submit, cancelled, &mut dirs)
        });
        // No worker can still be writing beneath a restored read-only parent.
        let restore = restore_deferred_dirs(dirs, opts.preserve_mtime);
        let cloned = cloned?;
        restore?;
        Ok(TreeSummary {
            known: counters.known(),
            cloned_trees: u64::from(cloned),
            coverage: if cloned {
                TreeCoverage::OpaqueSubtrees
            } else {
                TreeCoverage::Complete
            },
        })
    })
}

type Deferred = Vec<(PathBuf, fs::Permissions, Option<SystemTime>)>;
struct Tree<'a> {
    opts: LinkOptions,
    cache: &'a CapabilityCache,
    counters: &'a Counters,
}

impl Tree<'_> {
    fn maybe_present<T>(&self, path: &Path, result: io::Result<T>) -> Result<Option<T>, LinkError> {
        match result {
            Ok(value) => Ok(Some(value)),
            Err(e) if self.opts.tolerate_vanished && e.kind() == io::ErrorKind::NotFound => {
                self.counters.commit(CopyStats {
                    skipped: 1,
                    ..CopyStats::default()
                });
                Ok(None)
            }
            Err(e) => Err(LinkError::io(path, e)),
        }
    }

    fn file(&self, src: &Path, dst: &Path, submit: &mut Submit<'_>) -> Result<(), LinkError> {
        self.counters.discover();
        let stats = link_file_using(src, dst, self.opts, self.cache, |src, dst, _| {
            submit(src, dst)?;
            Ok(CopyStats::default()) // Worker accounts for the commit.
        })?;
        self.counters.commit(stats);
        Ok(())
    }

    fn materialize(
        &self,
        src: &Path,
        dst: &Path,
        opaque_ok: bool,
        submit: &mut Submit<'_>,
        cancelled: &AtomicBool,
        dirs: &mut Deferred,
    ) -> Result<bool, LinkError> {
        let Some(meta) = self.maybe_present(src, fs::symlink_metadata(src))? else {
            return Ok(false);
        };
        if is_symlink_or_junction(&meta) {
            self.counters.commit(preserve_symlink(src, dst, self.opts)?);
            return Ok(false);
        }
        if !meta.is_dir() {
            self.file(src, dst, submit)?;
            return Ok(false);
        }
        if self.opts.mode == LinkMode::Symlink {
            prepare_destination(dst, self.opts.force_overwrite)?;
            create_dir_junction(dst, &absolutize(src)?)?;
            self.counters.commit(CopyStats {
                symlinked_entries: 1,
                ..CopyStats::default()
            });
            return Ok(false);
        }
        crate::path_guard::check_disjoint(src, dst)?;
        if opaque_ok && try_whole_tree(src, dst, self.opts)? {
            return Ok(true);
        }
        prepare_destination_root_dir(dst, self.opts.force_overwrite)?;
        dirs.push((dst.to_owned(), meta.permissions(), meta.modified().ok()));
        // Queue directories only after inspecting no-follow metadata. Unlike a
        // file-type-driven iterator this never opens an opaque reparse directory.
        let mut pending = vec![PathBuf::new()];
        let dst = absolutize(dst)?;
        while let Some(rel) = pending.pop() {
            let parent = src.join(&rel);
            let Some(entries) = self.maybe_present(&parent, fs::read_dir(&parent))? else {
                continue;
            };
            for entry in entries {
                if cancelled.load(Ordering::Acquire) {
                    return Ok(false);
                }
                let Some(entry) = self.maybe_present(&parent, entry)? else {
                    continue;
                };
                let child = entry.path();
                let rel = rel.join(entry.file_name());
                let target = dst.join(&rel);
                ensure_path_within_root(&dst, &target)?;
                let Some(meta) = self.maybe_present(&child, fs::symlink_metadata(&child))? else {
                    continue;
                };
                if is_symlink_or_junction(&meta) {
                    self.counters
                        .commit(preserve_symlink(&child, &target, self.opts)?);
                } else if meta.is_dir() {
                    ensure_writable_dir(&target, self.opts.force_overwrite)?;
                    dirs.push((target, meta.permissions(), meta.modified().ok()));
                    pending.push(rel);
                } else {
                    self.file(&child, &target, submit)?;
                }
            }
        }
        Ok(false)
    }
}

fn try_whole_tree(src: &Path, dst: &Path, opts: LinkOptions) -> Result<bool, LinkError> {
    if !cfg!(target_os = "macos")
        || !matches!(opts.mode, LinkMode::Auto | LinkMode::Reflink)
        || !opts.preserve_mtime
        || opts.tolerate_vanished
    {
        return Ok(false);
    }
    match fs::symlink_metadata(dst) {
        Ok(_) => return Ok(false),
        Err(e) if e.kind() == io::ErrorKind::NotFound => (),
        Err(e) => return Err(LinkError::io(dst, e)),
    }
    ensure_parent_dir(dst)?;
    match platform::try_clone_dir(src, dst) {
        CloneOutcome::Cloned => Ok(true),
        CloneOutcome::Unsupported(_) => Ok(false),
        CloneOutcome::Error(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            // Only merge a real directory; do not unlink a racing publisher.
            match fs::symlink_metadata(dst) {
                Ok(m) if !is_symlink_or_junction(&m) && m.is_dir() => Ok(false),
                Ok(_) => Err(LinkError::DestinationExists {
                    path: dst.to_owned(),
                }),
                Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(false),
                Err(err) => Err(LinkError::io(dst, err)),
            }
        }
        CloneOutcome::Error(e) => Err(LinkError::io(dst, e)),
    }
}

fn prepare_destination_root_dir(dst: &Path, force_overwrite: bool) -> Result<(), LinkError> {
    match fs::symlink_metadata(dst) {
        Ok(meta) => {
            if is_symlink_or_junction(&meta) || !meta.is_dir() {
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
            if is_symlink_or_junction(&meta) || !meta.is_dir() {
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
