//! Portable package archives. Archive identity hashes the transport bytes; tree
//! identity is independent of the container and includes executable bits.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-097#VIBEPKG-PORTABLE-ARCHIVE");

use crate::{
    RegistryError,
    spot::{share_link::FetchedMessagePackage, wire},
};
use serde::Serialize;
use std::{
    io,
    path::{Path, PathBuf},
};
use tempfile::{NamedTempFile, TempDir};
use vibe_core::{Group, PackageKind, manifest::Manifest, spot::SpotAccessFile};
use vibe_safefs::Project;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PackedVibepkg {
    pub group: Group,
    pub name: String,
    pub version: semver::Version,
    pub kind: PackageKind,
    pub output_path: PathBuf,
    pub archive_sha256: String,
    pub tree_sha256: String,
    pub secret_bearing: bool,
}

pub struct VerifiedArchiveStage {
    pub stage_dir: TempDir,
    pub manifest: Manifest,
    pub archive_sha256: String,
    pub tree_sha256: String,
    pub origin_locator: String,
}

pub(crate) fn invalid(reason: &'static str) -> RegistryError {
    RegistryError::MalformedMeta {
        path: "vibepkg".into(),
        reason: reason.into(),
    }
}

pub(crate) fn private_stage() -> io::Result<TempDir> {
    let mut builder = tempfile::Builder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(std::fs::Permissions::from_mode(0o700));
    }
    builder.prefix("vibe-pkg-").tempdir()
}

pub(crate) fn access(root: &Path, file: &str) -> Result<SpotAccessFile, RegistryError> {
    let fail = || invalid("invalid package-relative Spot access document");
    vibe_safefs::ensure_safe_component(file).map_err(|_| fail())?;
    let abs = std::path::absolute(root).map_err(|_| fail())?;
    let bytes = Project::open(&abs)
        .ok()
        .and_then(|p| p.read_file_bounded(file, 2 << 20).ok().flatten())
        .ok_or_else(fail)?;
    serde_json::from_slice::<SpotAccessFile>(&bytes).map_err(|_| fail())
}

fn secrets(manifest: &Manifest) -> bool {
    manifest.repository.iter().any(|d| {
        d.access_file.is_some()
            || d.url.as_deref().is_some_and(|url| {
                vibe_core::spot::is_private_telegram_invite_url(url)
                    || matches!(
                        crate::spot::peers::parse_telegram_target(url),
                        Ok(crate::spot::peers::TelegramTarget::PrivateInviteHash(_))
                    )
            })
    })
}
pub(crate) fn check_store_admission(manifest: &Manifest) -> Result<(), RegistryError> {
    if secrets(manifest) {
        Err(invalid(
            "secret-bearing repo packages cannot enter the package store",
        ))
    } else {
        Ok(())
    }
}

fn from_wire(
    stage: wire::VerifiedPackageStage,
    archive_sha256: String,
    origin_locator: String,
) -> Result<VerifiedArchiveStage, RegistryError> {
    let manifest = Manifest::read(stage.root().join(Manifest::FILENAME))
        .map_err(|_| invalid("invalid package manifest"))?;
    for file in manifest
        .repository
        .iter()
        .filter_map(|r| r.access_file.as_deref())
    {
        access(stage.root(), file)?;
    }
    let tree_sha256 = format!("sha256:{}", stage.content_sha256());
    Ok(VerifiedArchiveStage {
        stage_dir: stage.into_dir(),
        manifest,
        tree_sha256,
        archive_sha256,
        origin_locator,
    })
}
pub fn stage_from_fetched_message(
    fetched: FetchedMessagePackage,
) -> Result<VerifiedArchiveStage, RegistryError> {
    from_wire(fetched.stage, fetched.archive_sha256, fetched.canonical_url)
}

const MAX_INPUT: usize = 256 << 20;
fn decode(bytes: &[u8]) -> Result<VerifiedArchiveStage, RegistryError> {
    if bytes.len() > MAX_INPUT {
        return Err(invalid("archive exceeds 256 MiB"));
    }
    let stage = if bytes.starts_with(&[0x1f, 0x8b]) {
        wire::extract_verified_package(bytes, None, None, None, None)
    } else if bytes.starts_with(b"PK\x03\x04") {
        wire::extract_verified_zip_package(bytes)
    } else {
        return Err(invalid("unsupported archive signature"));
    }
    .map_err(|_| invalid("invalid or oversized package archive"))?;
    let digest = wire::raw::digest(bytes);
    from_wire(stage, digest.clone(), format!("vibepkg:sha256:{digest}"))
}
fn parent(path: &Path) -> &Path {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-097#VIBEPKG-PORTABLE-ARCHIVE"
)]
pub fn extract_verified_archive(
    archive_path: &Path,
) -> Result<VerifiedArchiveStage, RegistryError> {
    let fail = || invalid("cannot read regular package archive within 256 MiB limit");
    let name = archive_path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(fail)?;
    let bytes = Project::open(&std::path::absolute(parent(archive_path)).map_err(|_| fail())?)
        .map_err(|_| fail())?
        .read_source_bytes_bounded(name, MAX_INPUT)
        .map_err(|_| fail())?
        .ok_or_else(fail)?;
    decode(&bytes)
}

pub(crate) fn publish(path: &Path, bytes: &[u8], force: bool) -> Result<(), RegistryError> {
    let fail = || invalid("could not publish file (destination may already exist)");
    let tmp = NamedTempFile::new_in(parent(path)).map_err(|_| fail())?;
    #[cfg(not(windows))]
    {
        use std::io::Write;
        let mut file = tmp.as_file();
        file.write_all(bytes)
            .and_then(|_| file.sync_all())
            .map_err(|_| fail())?;
    }
    let tmp = tmp.into_temp_path();
    #[cfg(windows)]
    {
        let absolute = std::path::absolute(&*tmp).map_err(|_| fail())?;
        vibe_safefs::windows_private_file::write_atomic(&absolute, bytes).map_err(|_| fail())?;
    }
    if force {
        tmp.persist(path)
    } else {
        tmp.persist_noclobber(path)
    }
    .map_err(|_| fail())?;
    Ok(())
}

pub fn pack_vibepkg(
    source_dir: &Path,
    out_file: &Path,
    force: bool,
) -> Result<PackedVibepkg, RegistryError> {
    let clean = private_stage().map_err(|_| invalid("cannot create private packing stage"))?;
    let src = Project::open(
        &std::path::absolute(source_dir).map_err(|_| invalid("invalid source path"))?,
    )
    .map_err(|_| invalid("cannot open package source"))?;
    let dst = Project::open(clean.path()).map_err(|_| invalid("cannot open packing stage"))?;
    let output = out_file.canonicalize().ok();
    let mut total = 0u64;
    let mut count = 0usize;
    for e in crate::shippable::shippable_entries(source_dir, &[".git", ".vibe", "target"])? {
        if e.file_type().is_dir() {
            continue;
        }
        if !e.file_type().is_file() {
            return Err(invalid("package contains a link or special file"));
        }
        if output
            .as_ref()
            .is_some_and(|p| e.path().canonicalize().ok().as_ref() == Some(p))
        {
            continue;
        }
        let rel = e
            .path()
            .strip_prefix(source_dir)
            .ok()
            .and_then(Path::to_str)
            .ok_or_else(|| invalid("invalid package filename"))?;
        let rel = rel.replace(std::path::MAIN_SEPARATOR, "/");
        let bytes = src
            .read_source_bytes_bounded(&rel, wire::MAX_ARCHIVE_MEMBER_BYTES as usize)
            .map_err(|_| invalid("cannot read bounded package member"))?
            .ok_or_else(|| invalid("package member disappeared"))?;
        total += bytes.len() as u64;
        count += 1;
        if total > wire::MAX_EXPANDED_ARCHIVE_BYTES || count > wire::MAX_ARCHIVE_ENTRIES {
            return Err(invalid("package exceeds archive budget"));
        }
        #[cfg(unix)]
        let mode = {
            use std::os::unix::fs::PermissionsExt;
            e.metadata()
                .map_err(|_| invalid("cannot inspect package member"))?
                .permissions()
                .mode()
                & 0o111
                | 0o600
        };
        #[cfg(not(unix))]
        let mode = 0o600;
        dst.write_atomic_with_mode(&rel, &bytes, Some(mode))
            .map_err(|_| invalid("cannot stage package member"))?;
    }
    let manifest = Manifest::read(clean.path().join(Manifest::FILENAME))
        .map_err(|_| invalid("invalid package manifest"))?;
    let pkg = manifest.require_package()?;
    let (bytes, tree) =
        wire::pack_package_dir(clean.path()).map_err(|_| invalid("cannot pack package tree"))?;
    let verified = decode(&bytes)?;
    if verified.tree_sha256 != format!("sha256:{tree}") {
        return Err(invalid("archive self-verification failed"));
    }
    publish(out_file, &bytes, force)?;
    Ok(PackedVibepkg {
        group: pkg.group.clone(),
        name: pkg.name.clone(),
        version: pkg.version.clone(),
        kind: pkg.kind,
        output_path: out_file.into(),
        archive_sha256: verified.archive_sha256,
        tree_sha256: verified.tree_sha256,
        secret_bearing: secrets(&manifest),
    })
}
