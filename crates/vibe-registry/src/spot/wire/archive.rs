//! Deterministic package archive packing, canonical content hashing, and
//! fail-closed staged extraction (`PROP-087#WIRE-PACKAGE`).
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-087#WIRE-PACKAGE");

use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use flate2::read::MultiGzDecoder;
use flate2::{Compression, GzBuilder};
use sha2::{Digest, Sha256};
use tempfile::TempDir;
use vibe_core::manifest::Manifest;

use super::{
    MAX_ARCHIVE_ENTRIES, MAX_ARCHIVE_MEMBER_BYTES, MAX_EXPANDED_ARCHIVE_BYTES, SpotWireError,
};

/// Verified extracted package staged in an isolated private temp directory.
pub struct VerifiedPackageStage {
    _dir: TempDir,
    root: PathBuf,
    content_sha256: String,
    group: String,
    name: String,
    version: String,
}

impl VerifiedPackageStage {
    pub(crate) fn into_dir(self) -> TempDir {
        self._dir
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn content_sha256(&self) -> &str {
        &self.content_sha256
    }

    pub fn group(&self) -> &str {
        &self.group
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn version(&self) -> &str {
        &self.version
    }
}

/// Compute the canonical content SHA-256 of a package directory (sorted relative
/// paths, executable bit, and exact file bytes; ignores timestamps and tar metadata).
pub fn canonical_package_content_sha256(root: &Path) -> Result<String, SpotWireError> {
    let entries = collect_package_files(root)?;
    Ok(hash_entries(&entries))
}

/// Deterministically pack a package directory into a gzip-compressed tar archive
/// and return `(tar_gz_bytes, content_sha256)`.
pub fn pack_package_dir(root: &Path) -> Result<(Vec<u8>, String), SpotWireError> {
    pack(root, false)
}
pub(crate) fn pack_for_publication(root: &Path) -> Result<(Vec<u8>, String), SpotWireError> {
    pack(root, true)
}
fn pack(root: &Path, report: bool) -> Result<(Vec<u8>, String), SpotWireError> {
    let entries = collect_package_files(root)?;
    if !entries.contains_key("vibe.toml") {
        return Err(SpotWireError::UnsafeArchive(
            "package directory lacks vibe.toml".into(),
        ));
    }
    if report
        && crate::spot::progress::enabled()
        && let Some((bytes, _)) = entries.get("vibe.toml")
        && let Some(pkg) = std::str::from_utf8(bytes)
            .ok()
            .and_then(|s| Manifest::parse_str(s).ok())
            .and_then(|m| m.package)
    {
        use crate::spot::progress::*;
        emit(Phase::PackPackage(coordinate(
            pkg.group.as_str(),
            &pkg.name,
            &pkg.version.to_string(),
        )));
    }
    let content_sha = hash_entries(&entries);
    let gz = GzBuilder::new()
        .mtime(0)
        .operating_system(255)
        .write(Vec::new(), Compression::default());
    let mut tar = tar::Builder::new(gz);
    for (rel, (bytes, executable)) in &entries {
        let mut header = tar::Header::new_gnu();
        header.set_uid(0);
        header.set_gid(0);
        header.set_mtime(0);
        header.set_mode(if *executable { 0o755 } else { 0o644 });
        header.set_size(bytes.len() as u64);
        header.set_cksum();
        tar.append_data(&mut header, rel, bytes.as_slice())
            .map_err(|e| SpotWireError::UnsafeArchive(format!("tar build failed: {e}")))?;
    }
    let gz_writer = tar
        .into_inner()
        .map_err(|e| SpotWireError::UnsafeArchive(format!("tar finish failed: {e}")))?;
    let archive_bytes = gz_writer
        .finish()
        .map_err(|e| SpotWireError::UnsafeArchive(format!("gzip finish failed: {e}")))?;
    Ok((archive_bytes, content_sha))
}

/// Extract an already-authenticated package archive into private staging and verify:
/// 1. Size, member count, path traversal, special-file/link, and case/NFC collision limits.
/// 2. `vibe.toml` parses cleanly and matches `expected_group/expected_name/expected_version` (when supplied).
/// 3. Canonical `content_sha256` matches `expected_content_sha256` (when supplied).
///
/// On any refusal the private staging `TempDir` is dropped automatically.
pub fn extract_verified_package(
    archive_bytes: &[u8],
    expected_group: Option<&str>,
    expected_name: Option<&str>,
    expected_version: Option<&str>,
    expected_content_sha256: Option<&str>,
) -> Result<VerifiedPackageStage, SpotWireError> {
    // Bound the entire stream, including tar metadata and trailing gzip members.
    let count = std::io::copy(
        &mut MultiGzDecoder::new(archive_bytes).take(MAX_EXPANDED_ARCHIVE_BYTES + 1),
        &mut std::io::sink(),
    )?;
    if count > MAX_EXPANDED_ARCHIVE_BYTES {
        return Err(SpotWireError::LimitExceeded("expanded gzip exceeds budget"));
    }
    let stage = crate::vibepkg::private_stage()?;
    let root = stage.path().to_owned();

    let mut archive = tar::Archive::new(MultiGzDecoder::new(archive_bytes));
    let mut seen_paths: BTreeMap<String, (String, bool)> = BTreeMap::new();
    let mut files: BTreeMap<String, (Vec<u8>, bool)> = BTreeMap::new();
    let mut total_expanded: u64 = 0;
    let mut count: usize = 0;

    let raw_entries = archive
        .entries()
        .map_err(|e| SpotWireError::UnsafeArchive(format!("corrupt archive: {e}")))?;
    for entry_res in raw_entries {
        let mut entry =
            entry_res.map_err(|e| SpotWireError::UnsafeArchive(format!("corrupt member: {e}")))?;
        count = count.saturating_add(1);
        if count > MAX_ARCHIVE_ENTRIES {
            return Err(SpotWireError::LimitExceeded(
                "archive member count exceeded",
            ));
        }
        let kind = entry.header().entry_type();
        if !kind.is_file() && !kind.is_dir() {
            return Err(SpotWireError::UnsafeArchive(
                "symlinks, hardlinks, and special files are forbidden in Spot archives".into(),
            ));
        }
        let raw_path = entry.path_bytes();
        let path_str = std::str::from_utf8(&raw_path)
            .map_err(|_| SpotWireError::UnsafeArchive("non-UTF-8 archive path".into()))?;
        let trimmed = if kind.is_dir() {
            path_str.strip_suffix('/').unwrap_or(path_str)
        } else {
            path_str
        };
        if trimmed.is_empty() || trimmed == "." {
            if kind.is_dir() {
                continue;
            }
            return Err(SpotWireError::UnsafeArchive(
                "empty archive member path".into(),
            ));
        }
        if trimmed.starts_with('/') || trimmed.contains('\\') {
            return Err(SpotWireError::UnsafeArchive(
                "absolute or backslash path in Spot archive".into(),
            ));
        }
        let (parents, leaf) = vibe_safefs::split_relative(trimmed)
            .map_err(|e| SpotWireError::UnsafeArchive(e.to_string()))?;
        let normalized = if parents.is_empty() {
            leaf
        } else {
            format!("{}/{leaf}", parents.join("/"))
        };
        record_path_no_collision(&mut seen_paths, &normalized, kind.is_dir())?;
        if kind.is_dir() {
            continue;
        }
        let declared_size = entry.size();
        if declared_size > MAX_ARCHIVE_MEMBER_BYTES {
            return Err(SpotWireError::LimitExceeded("archive file exceeds 64 MiB"));
        }
        let mut buf = Vec::new();
        let mut limited = entry.by_ref().take(MAX_ARCHIVE_MEMBER_BYTES + 1);
        limited
            .read_to_end(&mut buf)
            .map_err(|e| SpotWireError::UnsafeArchive(format!("reading archive file: {e}")))?;
        if buf.len() as u64 > MAX_ARCHIVE_MEMBER_BYTES {
            return Err(SpotWireError::LimitExceeded(
                "expanded archive member exceeds 64 MiB",
            ));
        }
        total_expanded =
            total_expanded
                .checked_add(buf.len() as u64)
                .ok_or(SpotWireError::LimitExceeded(
                    "expanded archive size overflow",
                ))?;
        if total_expanded > MAX_EXPANDED_ARCHIVE_BYTES {
            return Err(SpotWireError::LimitExceeded(
                "expanded archive exceeds 512 MiB",
            ));
        }
        let mode = entry.header().mode().unwrap_or(0o644);
        let executable = mode & 0o111 != 0;
        let dest = root.join(&normalized);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&dest, &buf)?;
        #[cfg(unix)]
        if executable {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&dest, fs::Permissions::from_mode(0o755))?;
        }
        files.insert(normalized, (buf, executable));
    }

    finish_stage(
        stage,
        root,
        files,
        expected_group,
        expected_name,
        expected_version,
        expected_content_sha256,
    )
}
fn finish_stage(
    stage: TempDir,
    root: PathBuf,
    files: BTreeMap<String, (Vec<u8>, bool)>,
    expected_group: Option<&str>,
    expected_name: Option<&str>,
    expected_version: Option<&str>,
    expected_content_sha256: Option<&str>,
) -> Result<VerifiedPackageStage, SpotWireError> {
    let manifest_bytes = files
        .get("vibe.toml")
        .map(|(b, _)| b.as_slice())
        .ok_or_else(|| {
            SpotWireError::UnsafeArchive("extracted Spot package lacks vibe.toml".into())
        })?;
    let manifest_str = std::str::from_utf8(manifest_bytes)
        .map_err(|_| SpotWireError::UnsafeArchive("non-UTF-8 vibe.toml".into()))?;
    let manifest = Manifest::parse_str(manifest_str)
        .map_err(|_| SpotWireError::UnsafeArchive("invalid vibe.toml".into()))?;
    let pkg = manifest.package.ok_or_else(|| {
        SpotWireError::UnsafeArchive("Spot package vibe.toml lacks [package]".into())
    })?;
    let actual_group = pkg.group.as_str().to_owned();
    let actual_name = pkg.name.clone();
    let actual_version = pkg.version.to_string();
    if let Some(g) = expected_group
        && actual_group != g
    {
        return Err(SpotWireError::CoordinateMismatch);
    }
    if let Some(n) = expected_name
        && actual_name != n
    {
        return Err(SpotWireError::CoordinateMismatch);
    }
    if let Some(v) = expected_version
        && actual_version != v
    {
        return Err(SpotWireError::CoordinateMismatch);
    }
    let content_sha256 = hash_entries(&files);
    if let Some(want_sha) = expected_content_sha256
        && content_sha256 != want_sha.to_ascii_lowercase()
    {
        return Err(SpotWireError::DigestMismatch(
            "extracted package content_sha256 disagrees with expected hash",
        ));
    }
    Ok(VerifiedPackageStage {
        _dir: stage,
        root,
        content_sha256,
        group: actual_group,
        name: actual_name,
        version: actual_version,
    })
}

fn record_path_no_collision(
    seen: &mut BTreeMap<String, (String, bool)>,
    normalized: &str,
    is_dir: bool,
) -> Result<(), SpotWireError> {
    let mut prefix = String::new();
    for segment in normalized.split('/') {
        if !prefix.is_empty() {
            prefix.push('/');
        }
        prefix.push_str(segment);
        let seg_is_dir = prefix != normalized || is_dir;
        let id = vibe_safefs::path_identity_key(&prefix);
        if let Some((old, old_is_dir)) = seen.get(&id) {
            if *old != prefix || !*old_is_dir || !seg_is_dir {
                return Err(SpotWireError::UnsafeArchive(
                    "duplicate or case-conflicting archive path".into(),
                ));
            }
        } else {
            seen.insert(id, (prefix.clone(), seg_is_dir));
        }
    }
    Ok(())
}

pub(super) fn collect_package_files(
    root: &Path,
) -> Result<BTreeMap<String, (Vec<u8>, bool)>, SpotWireError> {
    let mut out = BTreeMap::new();
    let mut total: u64 = 0;
    for entry in walkdir::WalkDir::new(root).follow_links(false) {
        let entry = entry.map_err(|e| SpotWireError::UnsafeArchive(e.to_string()))?;
        let path = entry.path();
        if path == root {
            continue;
        }
        let ft = entry.file_type();
        if ft.is_symlink() {
            return Err(SpotWireError::UnsafeArchive(
                "symlinks are forbidden in Spot packages".into(),
            ));
        }
        let rel_path = path
            .strip_prefix(root)
            .map_err(|_| SpotWireError::UnsafeArchive("path outside package root".into()))?;
        let rel = rel_path
            .to_str()
            .ok_or_else(|| SpotWireError::UnsafeArchive("non-UTF-8 path".into()))?
            .replace('\\', "/");
        vibe_safefs::split_relative(&rel)
            .map_err(|e| SpotWireError::UnsafeArchive(e.to_string()))?;
        if ft.is_dir() {
            continue;
        }
        if !ft.is_file() {
            return Err(SpotWireError::UnsafeArchive(
                "non-regular file in package".into(),
            ));
        }
        let bytes = fs::read(path)?;
        if bytes.len() as u64 > MAX_ARCHIVE_MEMBER_BYTES {
            return Err(SpotWireError::LimitExceeded("package file exceeds 64 MiB"));
        }
        total = total
            .checked_add(bytes.len() as u64)
            .ok_or(SpotWireError::LimitExceeded("package size overflow"))?;
        if total > MAX_EXPANDED_ARCHIVE_BYTES || out.len() >= MAX_ARCHIVE_ENTRIES {
            return Err(SpotWireError::LimitExceeded(
                "package archive budget exceeded",
            ));
        }
        let executable = is_executable(path);
        out.insert(rel, (bytes, executable));
    }
    Ok(out)
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path)
        .map(|m| m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

#[cfg(not(unix))]
fn is_executable(_path: &Path) -> bool {
    false
}

pub(super) fn hash_entries(entries: &BTreeMap<String, (Vec<u8>, bool)>) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"vibe-spot-content-v1\0");
    for (rel, (bytes, exec)) in entries {
        hasher.update((rel.len() as u64).to_be_bytes());
        hasher.update(rel.as_bytes());
        hasher.update([u8::from(*exec)]);
        hasher.update((bytes.len() as u64).to_be_bytes());
        hasher.update(bytes);
    }
    format!("{:x}", hasher.finalize())
}

/// Admit regular files and directories from a ZIP to private staging only.
pub fn extract_verified_zip_package(bytes: &[u8]) -> Result<VerifiedPackageStage, SpotWireError> {
    use std::io::Cursor;
    let invalid = || SpotWireError::UnsafeArchive("invalid or unsupported ZIP archive".into());
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| invalid())?;
    if zip.len() > MAX_ARCHIVE_ENTRIES {
        return Err(SpotWireError::LimitExceeded(
            "archive member count exceeded",
        ));
    }
    let stage = crate::vibepkg::private_stage()?;
    let root = stage.path().to_owned();
    let mut files = BTreeMap::new();
    let mut seen = BTreeMap::new();
    let mut remaining = MAX_EXPANDED_ARCHIVE_BYTES;
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index).map_err(|_| invalid())?;
        let mode = entry.unix_mode().unwrap_or(0);
        let kind = mode & 0o170000;
        let dir = entry.is_dir();
        if kind != 0 && kind != if dir { 0o040000 } else { 0o100000 } {
            return Err(SpotWireError::UnsafeArchive(
                "ZIP links and special entries are forbidden".into(),
            ));
        }
        let raw = std::str::from_utf8(entry.name_raw()).map_err(|_| invalid())?;
        let path = if dir {
            raw.strip_suffix('/').ok_or_else(invalid)?
        } else {
            raw
        };
        if path.starts_with('/') || path.contains('\\') {
            return Err(invalid());
        }
        let (parents, name) = vibe_safefs::split_relative(path).map_err(|_| invalid())?;
        let normalized = if parents.is_empty() {
            name
        } else {
            format!("{}/{name}", parents.join("/"))
        };
        record_path_no_collision(&mut seen, &normalized, dir)?;
        if dir {
            if entry.size() != 0 {
                return Err(invalid());
            }
            continue;
        }
        let limit = remaining.min(MAX_ARCHIVE_MEMBER_BYTES);
        let declared = entry.size();
        if declared > limit {
            return Err(SpotWireError::LimitExceeded(
                "expanded ZIP size exceeds budget",
            ));
        }
        let mut data = Vec::new();
        entry
            .by_ref()
            .take(limit + 1)
            .read_to_end(&mut data)
            .map_err(|_| invalid())?;
        if data.len() as u64 != declared {
            return Err(invalid());
        }
        remaining -= declared;
        let dest = root.join(&normalized);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&dest, &data)?;
        let executable = mode & 0o111 != 0;
        #[cfg(unix)]
        if executable {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(dest, fs::Permissions::from_mode(0o755))?;
        }
        files.insert(normalized, (data, executable));
    }
    finish_stage(stage, root, files, None, None, None, None)
}
