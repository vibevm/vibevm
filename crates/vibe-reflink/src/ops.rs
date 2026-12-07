//! Single-file linking and cross-OS directory junction operations.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW");

use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::Path;

use walkdir::WalkDir;

use crate::path_guard::absolutize;
use crate::platform::{self, CloneOutcome};
use crate::{CapabilityCache, CopyStats, LinkError, LinkMode, LinkOptions, volume_id};

/// Create a cross-OS directory link at `link` pointing to `target`.
///
/// On Unix this creates a POSIX symlink; on Windows this creates an
/// unprivileged NTFS directory junction (`FSCTL_SET_REPARSE_POINT`).
/// `target` must be an absolute path (and a local non-UNC path on Windows).
///
/// ```
/// use vibe_reflink::create_dir_junction;
///
/// let dir = tempfile::tempdir().unwrap();
/// let target = dir.path().join("target");
/// std::fs::create_dir_all(&target).unwrap();
/// std::fs::write(target.join("hello.txt"), b"hi").unwrap();
///
/// let link = dir.path().join("link");
/// create_dir_junction(&link, &target).unwrap();
/// assert_eq!(std::fs::read(link.join("hello.txt")).unwrap(), b"hi");
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW"
)]
pub fn create_dir_junction(link: &Path, target: &Path) -> Result<(), LinkError> {
    validate_junction_target(target)?;

    match fs::symlink_metadata(link) {
        Ok(_) => {
            return Err(LinkError::DestinationExists {
                path: link.to_path_buf(),
            });
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => {}
        Err(err) => return Err(LinkError::io(link, err)),
    }

    ensure_parent_dir(link)?;
    platform::create_dir_junction_os(link, target).map_err(|err| LinkError::io(link, err))
}

/// Materialize a single file (or symlink) from `src` to `dst` using `opts`.
///
/// Uses `symlink_metadata` (never `exists()`), preserves symlinks verbatim,
/// consults and updates `cache` for CoW reflink capability probing, and
/// honours `opts.tolerate_vanished` when `src` disappears mid-operation.
///
/// ```
/// use vibe_reflink::{CapabilityCache, LinkMode, LinkOptions, link_file};
///
/// let dir = tempfile::tempdir().unwrap();
/// let src = dir.path().join("src.txt");
/// let dst = dir.path().join("dst.txt");
/// std::fs::write(&src, b"payload").unwrap();
///
/// let cache = CapabilityCache::new();
/// let stats = link_file(&src, &dst, LinkOptions::with_link_mode(LinkMode::Copy), &cache).unwrap();
/// assert_eq!(stats.files, 1);
/// assert_eq!(stats.copied_files, 1);
/// assert_eq!(std::fs::read(&dst).unwrap(), b"payload");
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-INSTALLED-READ-LAW"
)]
pub fn link_file(
    src: &Path,
    dst: &Path,
    opts: LinkOptions,
    cache: &CapabilityCache,
) -> Result<CopyStats, LinkError> {
    let src_meta = match fs::symlink_metadata(src) {
        Ok(meta) => meta,
        Err(err) if err.kind() == io::ErrorKind::NotFound && opts.tolerate_vanished => {
            return Ok(CopyStats {
                skipped: 1,
                ..CopyStats::default()
            });
        }
        Err(err) => return Err(LinkError::io(src, err)),
    };

    if src_meta.file_type().is_symlink() {
        return preserve_symlink(src, dst, opts);
    }
    if src_meta.is_dir() {
        return Err(LinkError::InvalidTarget {
            path: src.to_path_buf(),
            reason: "source is a directory; use link_tree instead".to_owned(),
        });
    }

    prepare_destination(dst, opts.force_overwrite)?;
    ensure_parent_dir(dst)?;

    let bytes = src_meta.len();
    match opts.mode {
        LinkMode::Symlink => {
            let abs_src = absolutize(src)?;
            platform::create_symlink_os(dst, &abs_src, false)
                .map_err(|err| LinkError::io(dst, err))?;
            Ok(CopyStats {
                symlinked_entries: 1,
                ..CopyStats::default()
            })
        }
        LinkMode::Copy => copy_regular_file(
            src,
            dst,
            &src_meta,
            opts.preserve_mtime,
            opts.tolerate_vanished,
        ),
        LinkMode::Hardlink => hardlink_regular_file(
            src,
            dst,
            bytes,
            opts.readonly_hardlink_source,
            opts.tolerate_vanished,
        ),
        LinkMode::Reflink => reflink_strict(src, dst, &src_meta, opts, cache),
        LinkMode::Auto => reflink_or_copy(src, dst, &src_meta, opts, cache),
    }
}

pub(crate) fn preserve_symlink(
    src: &Path,
    dst: &Path,
    opts: LinkOptions,
) -> Result<CopyStats, LinkError> {
    let raw_target = match fs::read_link(src) {
        Ok(target) => target,
        Err(err) if err.kind() == io::ErrorKind::NotFound && opts.tolerate_vanished => {
            return Ok(CopyStats {
                skipped: 1,
                ..CopyStats::default()
            });
        }
        Err(err) => return Err(LinkError::io(src, err)),
    };

    prepare_destination(dst, opts.force_overwrite)?;
    ensure_parent_dir(dst)?;
    let target_is_dir = fs::metadata(src).map(|m| m.is_dir()).unwrap_or(false);
    platform::create_symlink_os(dst, &raw_target, target_is_dir)
        .map_err(|err| LinkError::io(dst, err))?;

    Ok(CopyStats {
        symlinked_entries: 1,
        ..CopyStats::default()
    })
}

pub(crate) fn prepare_destination(dst: &Path, force_overwrite: bool) -> Result<(), LinkError> {
    let meta = match fs::symlink_metadata(dst) {
        Ok(meta) => meta,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(LinkError::io(dst, err)),
    };

    if !force_overwrite {
        return Err(LinkError::DestinationExists {
            path: dst.to_path_buf(),
        });
    }

    remove_existing_entry(dst, &meta)
}

pub(crate) fn remove_existing_entry(path: &Path, meta: &fs::Metadata) -> Result<(), LinkError> {
    if meta.file_type().is_symlink() {
        let res = if cfg!(windows) {
            fs::remove_dir(path).or_else(|_| fs::remove_file(path))
        } else {
            fs::remove_file(path).or_else(|_| fs::remove_dir(path))
        };
        return res.map_err(|err| LinkError::io(path, err));
    }
    if meta.is_dir() {
        make_tree_writable(path);
        return fs::remove_dir_all(path).map_err(|err| LinkError::io(path, err));
    }
    let mut perms = meta.permissions();
    if perms.readonly() {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            perms.set_mode(perms.mode() | 0o200);
        }
        #[cfg(not(unix))]
        {
            perms.set_readonly(false);
        }
        let _ = fs::set_permissions(path, perms);
    }
    fs::remove_file(path).map_err(|err| LinkError::io(path, err))
}

pub(crate) fn make_dir_owner_writable(dir: &Path, meta: &fs::Metadata) -> Result<(), LinkError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = meta.permissions().mode();
        if (mode & 0o700) != 0o700 {
            let writable = fs::Permissions::from_mode(mode | 0o700);
            fs::set_permissions(dir, writable).map_err(|err| LinkError::io(dir, err))?;
        }
    }
    #[cfg(not(unix))]
    {
        let mut perms = meta.permissions();
        if perms.readonly() {
            perms.set_readonly(false);
            fs::set_permissions(dir, perms).map_err(|err| LinkError::io(dir, err))?;
        }
    }
    Ok(())
}

fn validate_junction_target(target: &Path) -> Result<(), LinkError> {
    if !target.is_absolute() {
        return Err(LinkError::InvalidTarget {
            path: target.to_path_buf(),
            reason: "directory junction target must be an absolute path".to_owned(),
        });
    }
    if cfg!(windows) {
        let text = target.to_string_lossy();
        if (text.starts_with(r"\\") && !text.starts_with(r"\\?\"))
            || text.starts_with(r"\\?\UNC\")
            || text.starts_with("//")
        {
            return Err(LinkError::InvalidTarget {
                path: target.to_path_buf(),
                reason: "Windows directory junctions require a local non-UNC path".to_owned(),
            });
        }
    }
    Ok(())
}

fn reflink_strict(
    src: &Path,
    dst: &Path,
    src_meta: &fs::Metadata,
    opts: LinkOptions,
    cache: &CapabilityCache,
) -> Result<CopyStats, LinkError> {
    let src_vol = volume_id(src)?;
    let dst_vol = volume_id(dst)?;

    if cache.get(src_vol, dst_vol) == Some(false) {
        return Err(LinkError::ReflinkUnsupported {
            src: src.to_path_buf(),
            dst: dst.to_path_buf(),
            reason: "cached volume capability probe reported CoW reflink unsupported".to_owned(),
        });
    }
    if src_vol != dst_vol {
        cache.record(src_vol, dst_vol, false);
        return Err(LinkError::ReflinkUnsupported {
            src: src.to_path_buf(),
            dst: dst.to_path_buf(),
            reason: "source and destination reside on different volumes (cross-device)".to_owned(),
        });
    }

    match platform::reflink_file(src, dst, src_meta, opts.preserve_mtime) {
        CloneOutcome::Cloned => {
            cache.record(src_vol, dst_vol, true);
            Ok(CopyStats {
                files: 1,
                bytes: src_meta.len(),
                reflinked_files: 1,
                ..CopyStats::default()
            })
        }
        CloneOutcome::Unsupported(reason) => {
            cache.record(src_vol, dst_vol, false);
            Err(LinkError::ReflinkUnsupported {
                src: src.to_path_buf(),
                dst: dst.to_path_buf(),
                reason,
            })
        }
        CloneOutcome::Error(err) => {
            if err.kind() == io::ErrorKind::NotFound && opts.tolerate_vanished {
                return Ok(CopyStats {
                    skipped: 1,
                    ..CopyStats::default()
                });
            }
            Err(LinkError::io(dst, err))
        }
    }
}

fn reflink_or_copy(
    src: &Path,
    dst: &Path,
    src_meta: &fs::Metadata,
    opts: LinkOptions,
    cache: &CapabilityCache,
) -> Result<CopyStats, LinkError> {
    let src_vol = volume_id(src)?;
    let dst_vol = volume_id(dst)?;

    if src_vol != dst_vol {
        cache.record(src_vol, dst_vol, false);
        return copy_regular_file(
            src,
            dst,
            src_meta,
            opts.preserve_mtime,
            opts.tolerate_vanished,
        );
    }

    if cache.get(src_vol, dst_vol) == Some(false) {
        return copy_regular_file(
            src,
            dst,
            src_meta,
            opts.preserve_mtime,
            opts.tolerate_vanished,
        );
    }

    match platform::reflink_file(src, dst, src_meta, opts.preserve_mtime) {
        CloneOutcome::Cloned => {
            cache.record(src_vol, dst_vol, true);
            Ok(CopyStats {
                files: 1,
                bytes: src_meta.len(),
                reflinked_files: 1,
                ..CopyStats::default()
            })
        }
        CloneOutcome::Unsupported(_) => {
            cache.record(src_vol, dst_vol, false);
            copy_regular_file(
                src,
                dst,
                src_meta,
                opts.preserve_mtime,
                opts.tolerate_vanished,
            )
        }
        CloneOutcome::Error(err) => {
            if err.kind() == io::ErrorKind::NotFound && opts.tolerate_vanished {
                return Ok(CopyStats {
                    skipped: 1,
                    ..CopyStats::default()
                });
            }
            Err(LinkError::io(dst, err))
        }
    }
}

fn copy_regular_file(
    src: &Path,
    dst: &Path,
    src_meta: &fs::Metadata,
    preserve_mtime: bool,
    tolerate_vanished: bool,
) -> Result<CopyStats, LinkError> {
    let mut src_file = match File::open(src) {
        Ok(file) => file,
        Err(err) if err.kind() == io::ErrorKind::NotFound && tolerate_vanished => {
            return Ok(CopyStats {
                skipped: 1,
                ..CopyStats::default()
            });
        }
        Err(err) => return Err(LinkError::io(src, err)),
    };

    let mut dst_file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dst)
        .map_err(|err| LinkError::io(dst, err))?;

    let copied_bytes = match io::copy(&mut src_file, &mut dst_file) {
        Ok(n) => n,
        Err(err) => {
            drop(dst_file);
            let _ = fs::remove_file(dst);
            return Err(LinkError::io(dst, err));
        }
    };

    if let Err(err) = platform::apply_file_metadata(&dst_file, src_meta, preserve_mtime) {
        drop(dst_file);
        let _ = fs::remove_file(dst);
        return Err(LinkError::io(dst, err));
    }

    Ok(CopyStats {
        files: 1,
        bytes: copied_bytes,
        copied_files: 1,
        ..CopyStats::default()
    })
}

fn hardlink_regular_file(
    src: &Path,
    dst: &Path,
    bytes: u64,
    readonly_hardlink_source: bool,
    tolerate_vanished: bool,
) -> Result<CopyStats, LinkError> {
    if readonly_hardlink_source {
        let mut perms = fs::symlink_metadata(src)
            .map_err(|err| LinkError::io(src, err))?
            .permissions();
        if !perms.readonly() {
            perms.set_readonly(true);
            fs::set_permissions(src, perms).map_err(|err| LinkError::io(src, err))?;
        }
    }

    match fs::hard_link(src, dst) {
        Ok(()) => Ok(CopyStats {
            files: 1,
            bytes,
            hardlinked_files: 1,
            ..CopyStats::default()
        }),
        Err(err) if err.kind() == io::ErrorKind::NotFound && tolerate_vanished => Ok(CopyStats {
            skipped: 1,
            ..CopyStats::default()
        }),
        Err(err) if platform::is_cross_device_error(&err) => Err(LinkError::CrossVolume {
            src: src.to_path_buf(),
            dst: dst.to_path_buf(),
        }),
        Err(err) => Err(LinkError::io(dst, err)),
    }
}

fn make_tree_writable(root: &Path) {
    for entry in WalkDir::new(root).follow_links(false).into_iter().flatten() {
        if let Ok(meta) = fs::symlink_metadata(entry.path())
            && !meta.file_type().is_symlink()
        {
            let _ = make_dir_owner_writable(entry.path(), &meta);
        }
    }
}

fn ensure_parent_dir(path: &Path) -> Result<(), LinkError> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|err| LinkError::io(parent, err))?;
    }
    Ok(())
}
