//! Bounded, staged extraction of plain files and directories only.
#![deny(unsafe_code)]

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#installer-separation");

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{self, Cursor, Read};
use std::path::{Path, PathBuf};

use specmark::spec;

use crate::error::InstallerError;

mod links;
pub use links::LinkMode;

/// The archive container of an owned archive method.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[spec(documents = "spec://org.vibevm.core/vibevm/common/PROP-059#installer-separation")]
pub enum ArchiveFormat {
    Zip,
    TarGz,
}

/// Extraction notes. Links are always refused, so successful extraction has none.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[spec(documents = "spec://org.vibevm.core/vibevm/common/PROP-059#installer-separation")]
pub struct Extracted {
    pub notes: Vec<String>,
}

/// Extract `archive` into the existing empty directory `destination`, then keep only
/// `payload_root` (when declared) as the payload: the selected subtree is
/// what `destination` holds on success. All links are refused.
pub fn extract(
    archive: &Path,
    format: ArchiveFormat,
    payload_root: Option<&Path>,
    destination: &Path,
) -> Result<Extracted, InstallerError> {
    extract_with(
        archive,
        format,
        payload_root,
        destination,
        LinkMode::native(),
    )
}

/// [`extract`] with an explicit [`LinkMode`], so both modes are testable
/// on every platform.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#installer-separation")]
pub fn extract_with(
    archive: &Path,
    format: ArchiveFormat,
    payload_root: Option<&Path>,
    destination: &Path,
    mode: LinkMode,
) -> Result<Extracted, InstallerError> {
    let _ = mode; // Both compatibility modes refuse every link.
    extract_bounded(
        archive,
        format,
        payload_root,
        destination,
        Limits::default(),
    )
}

#[derive(Clone, Copy)]
struct Limits {
    input: u64,
    expanded: u64,
    member: u64,
    entries: usize,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            input: 256 * 1024 * 1024,
            expanded: 512 * 1024 * 1024,
            member: 64 * 1024 * 1024,
            entries: 100_000,
        }
    }
}

fn safe_ancestors(path: &Path) -> Result<(), InstallerError> {
    for ancestor in path.ancestors() {
        if ancestor.as_os_str().is_empty() {
            continue;
        }
        let meta = fs::symlink_metadata(ancestor)
            .map_err(|e| super::io("checking ancestor", ancestor, e))?;
        #[allow(unused_mut)]
        let mut unsafe_type = meta.file_type().is_symlink() || !meta.is_dir();
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            unsafe_type |= meta.file_attributes() & 0x400 != 0;
        }
        if unsafe_type {
            return Err(refuse("unsafe destination ancestor"));
        }
    }
    Ok(())
}

fn extract_bounded(
    archive: &Path,
    format: ArchiveFormat,
    payload_root: Option<&Path>,
    destination: &Path,
    limits: Limits,
) -> Result<Extracted, InstallerError> {
    let base = payload_root
        .map(|p| {
            p.to_str()
                .ok_or_else(|| refuse("payload_root is not UTF-8"))
                .and_then(portable_path)
        })
        .transpose()?;
    let parent = destination
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    safe_ancestors(parent)?;
    let anchor = vibe_safefs::Project::open(parent).map_err(|e| refuse(&e.to_string()))?;
    let identity = anchor.root_identity().map_err(|e| refuse(&e.to_string()))?;
    let destination_identity = || {
        safe_ancestors(destination)?;
        let target = vibe_safefs::Project::open(destination).map_err(|e| refuse(&e.to_string()))?;
        if fs::read_dir(destination)
            .map_err(|e| super::io("reading", destination, e))?
            .next()
            .is_some()
        {
            return Err(refuse("destination must be empty"));
        }
        target.root_identity().map_err(|e| refuse(&e.to_string()))
    };
    let original = destination_identity()?;
    let mut bytes = Vec::new();
    File::open(archive)
        .map_err(|e| super::io("opening", archive, e))?
        .take(limits.input + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| super::io("reading", archive, e))?;
    if bytes.len() as u64 > limits.input {
        return Err(refuse("archive input exceeds budget"));
    }
    if format == ArchiveFormat::TarGz {
        let count = io::copy(
            &mut flate2::read::MultiGzDecoder::new(bytes.as_slice()).take(limits.expanded + 1),
            &mut io::sink(),
        )
        .map_err(|e| refuse(&format!("invalid gzip: {e}")))?;
        if count > limits.expanded {
            return Err(refuse("expanded gzip exceeds budget"));
        }
    }
    let stage = tempfile::Builder::new()
        .prefix(".payload-")
        .tempdir_in(parent)
        .map_err(|e| super::io("staging", parent, e))?;
    let unpacked = stage.path().join("tree");
    fs::create_dir(&unpacked).map_err(|e| super::io("creating", &unpacked, e))?;
    let stage_fs = vibe_safefs::Project::open(&unpacked).map_err(|e| refuse(&e.to_string()))?;
    let files = unpack(&bytes, format, &stage_fs, limits)?;
    if files == 0 {
        return Err(refuse("the archive contains no files"));
    }
    let selected = base.map_or_else(|| unpacked.clone(), |base| unpacked.join(base));
    vibe_safefs::ensure_no_follow_walk(stage.path(), &selected, false)
        .map_err(|e| refuse(&e.to_string()))?;
    if !selected.is_dir() {
        return Err(refuse(
            "the declared payload_root is not a directory of the archive",
        ));
    }
    safe_ancestors(parent)?;
    let visible = vibe_safefs::Project::open(parent).map_err(|e| refuse(&e.to_string()))?;
    if visible
        .root_identity()
        .map_err(|e| refuse(&e.to_string()))?
        != identity
    {
        return Err(refuse("destination parent changed during extraction"));
    }
    if destination_identity()? != original {
        return Err(refuse("destination changed during extraction"));
    }
    #[cfg(windows)]
    fs::remove_dir(destination).map_err(|e| super::io("replacing", destination, e))?;
    fs::rename(&selected, destination).map_err(|e| super::io("placing payload", destination, e))?;
    Ok(Extracted::default())
}

fn unpack(
    bytes: &[u8],
    format: ArchiveFormat,
    root: &vibe_safefs::Project,
    limits: Limits,
) -> Result<usize, InstallerError> {
    let mut names = Names::default();
    let mut files = 0;
    let mut remaining = limits.expanded;
    match format {
        ArchiveFormat::Zip => {
            let mut zip = zip::ZipArchive::new(Cursor::new(bytes))
                .map_err(|e| refuse(&format!("unreadable zip: {e}")))?;
            if zip.len() > limits.entries {
                return Err(refuse("archive entry count exceeds budget"));
            }
            for index in 0..zip.len() {
                let mut entry = zip
                    .by_index(index)
                    .map_err(|e| refuse(&format!("unreadable zip entry: {e}")))?;
                let name = std::str::from_utf8(entry.name_raw())
                    .map_err(|_| refuse("zip path is not UTF-8"))?
                    .to_owned();
                let dir = entry.is_dir();
                let mode = entry.unix_mode();
                let kind = mode.unwrap_or(0) & 0o170000;
                if kind != 0 && kind != if dir { 0o040000 } else { 0o100000 } {
                    return Err(refuse(&format!(
                        "link or special entry `{name}` is forbidden"
                    )));
                }
                let path = names.check(&name, dir)?;
                if dir {
                    if entry.size() != 0
                        || entry
                            .read(&mut [0u8; 1])
                            .map_err(|e| refuse(&e.to_string()))?
                            != 0
                    {
                        return Err(refuse("nonempty ZIP directory"));
                    }
                    create_directory(root, &path)?;
                    continue;
                }
                let size = entry.size();
                write_file(
                    &mut entry,
                    root,
                    &path,
                    size,
                    mode,
                    limits.member.min(remaining),
                )?;
                remaining -= size;
                files += 1;
            }
        }
        ArchiveFormat::TarGz => {
            let mut tar = tar::Archive::new(flate2::read::MultiGzDecoder::new(bytes));
            for (index, entry) in tar
                .entries()
                .map_err(|e| refuse(&format!("unreadable tar: {e}")))?
                .enumerate()
            {
                if index >= limits.entries {
                    return Err(refuse("archive entry count exceeds budget"));
                }
                let mut entry = entry.map_err(|e| refuse(&format!("unreadable tar entry: {e}")))?;
                let name = std::str::from_utf8(&entry.path_bytes())
                    .map_err(|_| refuse("tar path is not UTF-8"))?
                    .to_owned();
                let kind = entry.header().entry_type();
                // Compatibility: yielded PAX metadata is bounded by the full gzip preflight.
                if matches!(
                    kind,
                    tar::EntryType::XGlobalHeader | tar::EntryType::XHeader
                ) {
                    continue;
                }
                if !kind.is_file() && !kind.is_dir() {
                    return Err(refuse(&format!(
                        "link `{name}` or special entry is forbidden"
                    )));
                }
                let path = names.check(&name, kind.is_dir())?;
                if kind.is_dir() {
                    create_directory(root, &path)?;
                    continue;
                }
                let size = entry.size();
                let mode = entry.header().mode().ok();
                write_file(
                    &mut entry,
                    root,
                    &path,
                    size,
                    mode,
                    limits.member.min(remaining),
                )?;
                remaining -= size;
                files += 1;
            }
        }
    }
    Ok(files)
}

/// Duplicate and case-conflict detection across all entries.
#[derive(Default)]
struct Names {
    declared: BTreeSet<String>,
    prefixes: BTreeMap<String, (String, bool)>,
}
impl Names {
    fn check(&mut self, name: &str, directory: bool) -> Result<PathBuf, InstallerError> {
        let trimmed = if directory {
            name.strip_suffix('/').unwrap_or(name)
        } else {
            name
        };
        let path = portable_path(trimmed)?;
        if !self
            .declared
            .insert(vibe_safefs::path_identity_key(trimmed))
        {
            return Err(refuse("duplicate archive member"));
        }
        let mut prefix = String::new();
        for component in trimmed.split('/') {
            if !prefix.is_empty() {
                prefix.push('/');
            }
            prefix.push_str(component);
            let dir = prefix != trimmed || directory;
            let key = vibe_safefs::path_identity_key(&prefix);
            if let Some((old, old_dir)) = self.prefixes.get(&key) {
                if old != &prefix || !old_dir || !dir {
                    return Err(refuse(&format!(
                        "`{name}` is duplicated, aliased or has conflicting types"
                    )));
                }
            } else {
                self.prefixes.insert(key, (prefix.clone(), dir));
            }
        }
        Ok(path)
    }
}

/// Validate raw relative segments before the host can normalize them.
pub fn portable_path(value: &str) -> Result<PathBuf, InstallerError> {
    vibe_safefs::split_relative(value).map_err(|e| refuse(&e.to_string()))?;
    Ok(PathBuf::from(value))
}

fn create_directory(root: &vibe_safefs::Project, relative: &Path) -> Result<(), InstallerError> {
    let relative = relative.to_str().ok_or_else(|| refuse("non-UTF-8 path"))?;
    root.dir(&relative.split('/').collect::<Vec<_>>(), true)
        .map_err(|e| refuse(&e.to_string()))?;
    Ok(())
}

fn write_file(
    input: &mut impl Read,
    root: &vibe_safefs::Project,
    relative: &Path,
    size: u64,
    mode: Option<u32>,
    limit: u64,
) -> Result<(), InstallerError> {
    if size > limit {
        return Err(refuse("archive member exceeds byte budget"));
    }
    let mut bytes = Vec::new();
    input
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| refuse(&format!("reading member: {e}")))?;
    if bytes.len() as u64 != size {
        return Err(refuse("archive member does not match its declared size"));
    }
    let relative = relative.to_str().ok_or_else(|| refuse("non-UTF-8 path"))?;
    if root
        .read_file(relative)
        .map_err(|e| refuse(&e.to_string()))?
        .is_some()
    {
        return Err(refuse("archive destination already occupied"));
    }
    // Safefs creates its file stage exclusively, walks parents no-follow, and
    // applies permissions on the held file before publication in our private tree.
    root.write_atomic_with_mode(relative, &bytes, mode.map(|m| m & 0o777))
        .map_err(|e| refuse(&e.to_string()))?;
    Ok(())
}

fn refuse(reason: &str) -> InstallerError {
    InstallerError::Archive {
        reason: reason.into(),
    }
}

#[cfg(test)]
mod tests;
