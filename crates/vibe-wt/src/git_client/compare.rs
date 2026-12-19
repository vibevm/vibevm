#![deny(unsafe_code)]
//! Regular-file comparisons. Paths stay relative to the supplied roots, even
//! when a Git comparison is filtered to a subtree.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::{RevertReceipt, invalid, relative, revert_hunk_or_lines_reversible};
use crate::{WtEnv, WtError, WtResult, secret_filter::is_protected_secret_or_config_path};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File, Metadata, OpenOptions},
    io::{self, Read},
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};
mod revision;
pub use revision::{compare_dir_with_revision, read_revision_blob_bounded};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevisionBlob {
    pub bytes: Vec<u8>,
    pub truncated: bool,
    pub total_bytes: u64,
    pub is_binary: bool,
    pub is_protected_secret: bool,
}

fn bounded(
    rel: &str,
    size: u64,
    limit: usize,
    read: impl FnOnce() -> WtResult<Vec<u8>>,
) -> WtResult<RevisionBlob> {
    let truncated = size > limit as u64;
    let bytes = if truncated { Vec::new() } else { read()? };
    if !truncated && bytes.len() as u64 != size {
        return Err(invalid("file size changed during read; refresh comparison"));
    }
    Ok(RevisionBlob {
        is_binary: bytes[..bytes.len().min(8192)].contains(&0),
        is_protected_secret: is_protected_secret_or_config_path(Path::new(rel)),
        bytes,
        truncated,
        total_bytes: size,
    })
}

fn validate(rel: &str) -> WtResult<()> {
    relative(rel)?;
    if rel.contains(':') {
        return Err(invalid("unexpected drive or stream in path"));
    }
    Ok(())
}

fn linked(m: &Metadata) -> bool {
    #[cfg(windows)]
    if std::os::windows::fs::MetadataExt::file_attributes(m) & 0x400 != 0 {
        return true;
    }
    m.is_symlink()
}

// Pin each ancestor on Linux, including when creating missing directories.
struct Directory {
    path: PathBuf,
    #[cfg(target_os = "linux")]
    _handle: File,
}
impl Directory {
    fn open(path: &Path) -> io::Result<Self> {
        #[cfg(target_os = "linux")]
        {
            use std::os::{fd::AsRawFd, unix::fs::OpenOptionsExt};
            let file = OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NOFOLLOW | libc::O_DIRECTORY)
                .open(path)?;
            Ok(Self {
                path: format!("/proc/self/fd/{}", file.as_raw_fd()).into(),
                _handle: file,
            })
        }
        #[cfg(not(target_os = "linux"))]
        {
            let meta = fs::symlink_metadata(path)?;
            if linked(&meta) || !meta.is_dir() {
                return Err(io::Error::other("expected a real directory"));
            }
            Ok(Self { path: path.into() })
        }
    }
    fn parent(root: &Path, rel: &str, create: bool, skip_links: bool) -> WtResult<Option<Self>> {
        validate(rel)?;
        let mut dir = Self::open(root).map_err(|e| WtError::io(root, e))?;
        for part in Path::new(rel)
            .parent()
            .ok_or_else(|| invalid("missing parent"))?
        {
            let path = dir.path.join(part);
            dir = match Self::open(&path) {
                Ok(d) => d,
                Err(_)
                    if skip_links
                        && fs::symlink_metadata(&path).is_ok_and(|m| linked(&m) || !m.is_dir()) =>
                {
                    return Ok(None);
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound && create => {
                    fs::create_dir(&path).map_err(|e| WtError::io(&path, e))?;
                    Self::open(&path).map_err(|e| WtError::io(&path, e))?
                }
                Err(e)
                    if !create
                        && matches!(
                            e.kind(),
                            io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
                        ) =>
                {
                    if fs::symlink_metadata(&path).is_ok_and(|m| linked(&m)) {
                        return Err(invalid("symlinked parent"));
                    }
                    return Ok(None);
                }
                Err(e) => return Err(WtError::io(&path, e)),
            };
        }
        Ok(Some(dir))
    }
    fn leaf(&self, rel: &str) -> PathBuf {
        self.path.join(rel.rsplit('/').next().unwrap_or(rel))
    }
}

fn regular(root: &Path, rel: &str, skip_links: bool) -> WtResult<Option<File>> {
    let Some(parent) = Directory::parent(root, rel, false, skip_links)? else {
        return Ok(None);
    };
    let path = parent.leaf(rel);
    match fs::symlink_metadata(&path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(WtError::io(&path, e)),
        Ok(m) if linked(&m) || !m.is_file() => {
            return if skip_links {
                Ok(None)
            } else {
                Err(invalid("expected a regular file, not a link or directory"))
            };
        }
        _ => (),
    }
    let mut opts = OpenOptions::new();
    opts.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        opts.custom_flags(windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let file = opts.open(&path).map_err(|e| WtError::io(&path, e))?;
    let m = file.metadata().map_err(|e| WtError::io(&path, e))?;
    if !m.is_file() || linked(&m) {
        return Err(invalid("not a regular file"));
    }
    Ok(Some(file))
}

pub fn read_worktree_file_bounded(
    root: &Path,
    rel_path: &str,
    max_bytes: usize,
) -> WtResult<Option<RevisionBlob>> {
    let Some(file) = regular(root, rel_path, false)? else {
        return Ok(None);
    };
    let size = file.metadata().map_err(|e| WtError::io(root, e))?.len();
    bounded(rel_path, size, max_bytes, || {
        let mut bytes = Vec::new();
        file.take(size.saturating_add(1))
            .read_to_end(&mut bytes)
            .map_err(|e| WtError::io(root, e))?;
        Ok(bytes)
    })
    .map(Some)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirEntryStatus {
    LeftOnly,
    RightOnly,
    Different,
    Equal,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirCompareMethod {
    Quick,
    SizeOnly,
    ThoroughSha256,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirDiffEntry {
    pub rel_path: String,
    pub status: DirEntryStatus,
    pub left_size: Option<u64>,
    pub right_size: Option<u64>,
    pub left_mtime_secs: Option<i64>,
    pub right_mtime_secs: Option<i64>,
    pub is_binary_hint: bool,
}
fn seconds(m: &Metadata) -> Option<i64> {
    Some(match m.modified().ok()?.duration_since(UNIX_EPOCH) {
        Ok(t) => t.as_secs() as i64,
        Err(e) => -(e.duration().as_secs() as i64) - i64::from(e.duration().subsec_nanos() != 0),
    })
}
fn entry(path: String, left: Option<u64>, right: Option<&Metadata>, equal: bool) -> DirDiffEntry {
    use DirEntryStatus::*;
    DirDiffEntry {
        status: match (left, right) {
            (None, _) => RightOnly,
            (_, None) => LeftOnly,
            _ if equal => Equal,
            _ => Different,
        },
        is_binary_hint: Path::new(&path)
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| {
                matches!(
                    e.to_ascii_lowercase().as_str(),
                    "png" | "jpg" | "jpeg" | "gif" | "pdf" | "bin" | "zip" | "exe" | "wasm"
                )
            }),
        rel_path: path,
        left_size: left,
        right_size: right.map(Metadata::len),
        left_mtime_secs: None,
        right_mtime_secs: right.and_then(seconds),
    }
}

type Sides = (Option<Metadata>, Option<Metadata>);
fn walk(
    dir: Directory,
    prefix: &str,
    left: bool,
    files: &mut BTreeMap<String, Sides>,
) -> WtResult<()> {
    let error = |e| WtError::io(&dir.path, e);
    for child in fs::read_dir(&dir.path).map_err(error)? {
        let child = child.map_err(error)?;
        let name = child
            .file_name()
            .into_string()
            .map_err(|_| invalid("non-UTF8 filename"))?;
        if name.eq_ignore_ascii_case(".git") {
            continue;
        }
        let meta = fs::symlink_metadata(child.path()).map_err(error)?;
        if linked(&meta) {
            continue;
        }
        let rel = format!("{prefix}{name}");
        if meta.is_dir() {
            walk(
                Directory::open(&child.path()).map_err(error)?,
                &format!("{rel}/"),
                left,
                files,
            )?;
        } else if meta.is_file() {
            let sides = files.entry(rel).or_default();
            if left {
                sides.0 = Some(meta)
            } else {
                sides.1 = Some(meta)
            }
        }
    }
    Ok(())
}
fn digest(root: &Path, path: &str) -> WtResult<[u8; 32]> {
    let mut file = regular(root, path, false)?.ok_or_else(|| invalid("file disappeared"))?;
    let mut hash = Sha256::new();
    io::copy(&mut file, &mut hash).map_err(|e| WtError::io(root, e))?;
    Ok(hash.finalize().into())
}
pub fn compare_dirs_recursive(
    left_root: &Path,
    right_root: &Path,
    method: DirCompareMethod,
) -> WtResult<Vec<DirDiffEntry>> {
    let mut files = BTreeMap::new();
    for (root, left) in [(left_root, true), (right_root, false)] {
        walk(
            Directory::open(root).map_err(|e| WtError::io(root, e))?,
            "",
            left,
            &mut files,
        )?;
    }
    files
        .into_iter()
        .map(|(path, (l, r))| {
            let equal = match (&l, &r) {
                (Some(a), Some(b)) if a.len() == b.len() => match method {
                    DirCompareMethod::SizeOnly => true,
                    DirCompareMethod::Quick => {
                        a.modified().is_ok_and(|t| Some(t) == b.modified().ok())
                    }
                    DirCompareMethod::ThoroughSha256 => {
                        digest(left_root, &path)? == digest(right_root, &path)?
                    }
                },
                _ => false,
            };
            let mut row = entry(path, l.as_ref().map(Metadata::len), r.as_ref(), equal);
            row.left_mtime_secs = l.as_ref().and_then(seconds);
            Ok(row)
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncDirection {
    LeftToRight,
    RightToLeft,
}
#[derive(Debug, Clone, Copy)]
pub enum SyncSource<'a> {
    Dir(&'a Path),
    Revision {
        worktree_root: &'a Path,
        rev: &'a str,
    },
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyncOutcome {
    Created,
    Overwritten(RevertReceipt),
}

/// Copy only; never infer a deletion from a missing side. Existing destinations
/// must fit both Local History capture and undo budgets.
pub fn sync_dir_diff_entry(
    left: SyncSource<'_>,
    right_dir: &Path,
    entry: &DirDiffEntry,
    direction: SyncDirection,
    env: &WtEnv,
) -> WtResult<SyncOutcome> {
    let (source, dest, src_size, dst_size) = match (left, direction) {
        (_, SyncDirection::LeftToRight) => (left, right_dir, entry.left_size, entry.right_size),
        (SyncSource::Dir(dir), SyncDirection::RightToLeft) => (
            SyncSource::Dir(right_dir),
            dir,
            entry.right_size,
            entry.left_size,
        ),
        _ => return Err(invalid("cannot write into a read-only Git revision")),
    };
    let rel = &entry.rel_path;
    let size = src_size.ok_or_else(|| invalid("no source file on selected side"))?;
    let limit = if dst_size.is_some() {
        let prefs = crate::config::load_user_prefs(env)?.history;
        if size > prefs.max_delete_binary_bytes
            || dst_size.is_some_and(|s| s > prefs.max_save_bytes)
        {
            return Err(invalid("copy exceeds Local History limits"));
        }
        prefs.max_save_bytes
    } else {
        0
    };
    let before =
        read_worktree_file_bounded(dest, rel, usize::try_from(limit).unwrap_or(usize::MAX))?;
    if before.as_ref().map(|b| b.total_bytes) != dst_size
        || before.as_ref().is_some_and(|b| b.truncated)
    {
        return Err(invalid("destination changed; refresh comparison"));
    }
    let copy = |out: &mut dyn io::Write| -> WtResult<()> {
        let copied = match source {
            SyncSource::Dir(root) => {
                let src = regular(root, rel, false)?.ok_or_else(|| invalid("source missing"))?;
                io::copy(&mut src.take(size.saturating_add(1)), out)
                    .map_err(|e| WtError::io(root, e))?
            }
            SyncSource::Revision { worktree_root, rev } => {
                revision::copy_blob(worktree_root, rev, rel, size, out)?
            }
        };
        if copied != size {
            return Err(invalid("source changed; refresh comparison"));
        }
        Ok(())
    };
    if let Some(old) = before {
        let mut bytes = Vec::new();
        copy(&mut bytes)?;
        return revert_hunk_or_lines_reversible(
            dest,
            env,
            rel,
            &old.bytes,
            &bytes,
            "Directory sync",
        )
        .map(SyncOutcome::Overwritten);
    }
    let dir = Directory::parent(dest, rel, true, false)?
        .ok_or_else(|| invalid("missing destination directory"))?;
    let mut tmp = tempfile::NamedTempFile::new_in(&dir.path).map_err(|e| WtError::io(dest, e))?;
    copy(&mut tmp)?;
    tmp.as_file().sync_all().map_err(|e| WtError::io(dest, e))?;
    tmp.persist_noclobber(dir.leaf(rel))
        .map_err(|e| WtError::io(dest, e.error))?;
    Ok(SyncOutcome::Created)
}
