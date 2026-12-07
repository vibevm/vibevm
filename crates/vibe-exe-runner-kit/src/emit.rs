//! Unified 3-step icon resolution cascade, binary runner emission, and atomic executable writes.

use std::fs;
use std::io::Write;
use std::path::Path;

use image::ImageFormat;
use tempfile::NamedTempFile;

use crate::error::KitError;
use crate::icns::{extract_macos_app_icns, icns_from_png};
use crate::macho::sign_macho_adhoc;
use crate::pe::patch_pe;
use crate::pe_icon::{IconBundle, extract_pe_icon, icon_bundle_from_ico, icon_bundle_from_png};
use crate::slot::{hex_sha256, patch_config_slot};
use crate::spec::{BinaryFormat, RunnerSpec, detect_binary_format};

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime");

/// Icon material selected by the 3-step resolution cascade.
///
/// ```
/// use vibe_exe_runner_kit::ResolvedIcon;
///
/// let icon = ResolvedIcon::KeepStubDefault;
/// assert_eq!(icon.to_pe_icon_bundle()?, None);
/// assert_eq!(icon.to_icns_bytes()?, None);
/// # Ok::<(), vibe_exe_runner_kit::KitError>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolvedIcon {
    /// Windows `.ico` / cloned PE `RT_GROUP_ICON`+`RT_ICON` bundle.
    PeBundle(IconBundle),
    /// Apple `.icns` container bytes (explicit or cloned from a macOS `.app` bundle).
    Icns(Vec<u8>),
    /// Source PNG bytes convertible to both PE `.rsrc` icon bundles and macOS `.icns`.
    Png(Vec<u8>),
    /// Keep the embedded default icon carried by the runner stub.
    KeepStubDefault,
}

impl ResolvedIcon {
    /// Convert this resolved icon into a Windows PE [`IconBundle`] when applicable.
    ///
    /// ```
    /// use vibe_exe_runner_kit::ResolvedIcon;
    ///
    /// assert_eq!(ResolvedIcon::KeepStubDefault.to_pe_icon_bundle()?, None);
    /// # Ok::<(), vibe_exe_runner_kit::KitError>(())
    /// ```
    pub fn to_pe_icon_bundle(&self) -> Result<Option<IconBundle>, KitError> {
        match self {
            Self::PeBundle(bundle) => Ok(Some(bundle.clone())),
            Self::Png(png_bytes) => Ok(Some(icon_bundle_from_png(png_bytes)?)),
            Self::Icns(_) | Self::KeepStubDefault => Ok(None),
        }
    }

    /// Convert this resolved icon into Apple `.icns` bytes when applicable.
    ///
    /// ```
    /// use vibe_exe_runner_kit::ResolvedIcon;
    ///
    /// assert_eq!(ResolvedIcon::KeepStubDefault.to_icns_bytes()?, None);
    /// # Ok::<(), vibe_exe_runner_kit::KitError>(())
    /// ```
    pub fn to_icns_bytes(&self) -> Result<Option<Vec<u8>>, KitError> {
        match self {
            Self::Icns(bytes) => Ok(Some(bytes.clone())),
            Self::Png(png_bytes) => Ok(Some(icns_from_png(png_bytes)?)),
            Self::PeBundle(_) | Self::KeepStubDefault => Ok(None),
        }
    }
}

/// Resolve the launcher icon using the 3-step fallback cascade:
/// 1. Explicit `.ico` / `.icns` / `.png` asset (gracefully skipping `.svg`),
/// 2. Cloned icon from a target PE `.exe` or macOS `.app` bundle,
/// 3. [`ResolvedIcon::KeepStubDefault`].
///
/// ```
/// use vibe_exe_runner_kit::{ResolvedIcon, resolve_icon};
///
/// let icon = resolve_icon(None, None)?;
/// assert_eq!(icon, ResolvedIcon::KeepStubDefault);
/// # Ok::<(), vibe_exe_runner_kit::KitError>(())
/// ```
pub fn resolve_icon(
    explicit_icon: Option<&Path>,
    target_path: Option<&Path>,
) -> Result<ResolvedIcon, KitError> {
    if let Some(icon_path) = explicit_icon {
        let ext = icon_path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase);
        if ext.as_deref() != Some("svg") {
            let bytes = fs::read(icon_path).map_err(|err| {
                KitError::io(
                    format!("reading explicit icon '{}'", icon_path.display()),
                    err,
                )
            })?;
            match ext.as_deref() {
                Some("ico") => {
                    let bundle = icon_bundle_from_ico(&bytes)?;
                    return Ok(ResolvedIcon::PeBundle(bundle));
                }
                Some("icns") => {
                    if !bytes.starts_with(b"icns") {
                        return Err(KitError::IcnsInvalid {
                            detail: format!(
                                "explicit ICNS '{}' does not start with 'icns' magic",
                                icon_path.display()
                            ),
                        });
                    }
                    return Ok(ResolvedIcon::Icns(bytes));
                }
                Some("png") => {
                    image::load_from_memory_with_format(&bytes, ImageFormat::Png).map_err(
                        |err| KitError::IconInvalid {
                            detail: format!(
                                "explicit PNG '{}' is invalid: {err}",
                                icon_path.display()
                            ),
                        },
                    )?;
                    return Ok(ResolvedIcon::Png(bytes));
                }
                _ => {
                    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
                        image::load_from_memory_with_format(&bytes, ImageFormat::Png).map_err(
                            |err| KitError::IconInvalid {
                                detail: format!("invalid PNG icon: {err}"),
                            },
                        )?;
                        return Ok(ResolvedIcon::Png(bytes));
                    }
                    if bytes.starts_with(b"icns") {
                        return Ok(ResolvedIcon::Icns(bytes));
                    }
                    if let Ok(bundle) = icon_bundle_from_ico(&bytes) {
                        return Ok(ResolvedIcon::PeBundle(bundle));
                    }
                    return Err(KitError::IconInvalid {
                        detail: format!(
                            "unsupported explicit icon format for '{}'",
                            icon_path.display()
                        ),
                    });
                }
            }
        }
    }

    if let Some(target) = target_path {
        if let Some(icns_bytes) = extract_macos_app_icns(target)? {
            return Ok(ResolvedIcon::Icns(icns_bytes));
        }
        if target.is_file() {
            let target_bytes = fs::read(target).map_err(|err| {
                KitError::io(format!("reading target binary '{}'", target.display()), err)
            })?;
            if let Some(bundle) = extract_pe_icon(&target_bytes)? {
                return Ok(ResolvedIcon::PeBundle(bundle));
            }
        }
    }

    Ok(ResolvedIcon::KeepStubDefault)
}

/// Patch the static 64 KiB config slot in `stub` and apply any container-specific
/// post-processing (PE subsystem + `.rsrc` icon + checksum, or Mach-O ad-hoc signing).
///
/// ```
/// use vibe_exe_runner_kit::{
///     ResolvedIcon, RunnerSpec, build_runner_binary, embedded_host_stub, inspect_binary,
/// };
///
/// let stub = embedded_host_stub()?;
/// let spec = RunnerSpec::new("/usr/bin/env");
/// let bin = build_runner_binary(&stub, &spec, &ResolvedIcon::KeepStubDefault, "org.vibevm.demo")?;
/// let inspected = inspect_binary(&bin)?;
/// assert_eq!(inspected.spec.target, "/usr/bin/env");
/// # Ok::<(), vibe_exe_runner_kit::KitError>(())
/// ```
pub fn build_runner_binary(
    stub: &[u8],
    spec: &RunnerSpec,
    icon: &ResolvedIcon,
    ident: &str,
) -> Result<Vec<u8>, KitError> {
    let patched = patch_config_slot(stub, spec)?;
    match detect_binary_format(&patched) {
        Some(BinaryFormat::Elf) => Ok(patched),
        Some(BinaryFormat::Pe) => {
            let pe_bundle = icon.to_pe_icon_bundle()?;
            patch_pe(&patched, spec.gui, pe_bundle.as_ref())
        }
        Some(BinaryFormat::MachO) => sign_macho_adhoc(&patched, ident),
        None => Err(KitError::SlotInvalid {
            detail: "unrecognized stub binary format".to_owned(),
        }),
    }
}

/// Atomically write an executable file into `dest`'s parent directory, set `0o755`
/// permissions on Unix, rename into place, and return the lowercase hex SHA-256 digest.
///
/// ```
/// use vibe_exe_runner_kit::write_executable_atomic;
///
/// let dir = tempfile::tempdir().map_err(|e| vibe_exe_runner_kit::KitError::io("tempdir", e))?;
/// let dest = dir.path().join("demo-runner");
/// let sha = write_executable_atomic(&dest, b"#!/bin/sh\nexit 0\n")?;
/// assert_eq!(sha.len(), 64);
/// assert!(dest.is_file());
/// # Ok::<(), vibe_exe_runner_kit::KitError>(())
/// ```
pub fn write_executable_atomic(dest: &Path, bytes: &[u8]) -> Result<String, KitError> {
    let parent = match dest.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    fs::create_dir_all(parent).map_err(|err| {
        KitError::io(
            format!("creating parent directory '{}'", parent.display()),
            err,
        )
    })?;

    let mut tmp = NamedTempFile::new_in(parent).map_err(|err| {
        KitError::io(
            format!("creating temporary file in '{}'", parent.display()),
            err,
        )
    })?;
    tmp.write_all(bytes)
        .map_err(|err| KitError::io("writing temporary launcher bytes", err))?;
    tmp.flush()
        .map_err(|err| KitError::io("flushing temporary launcher bytes", err))?;
    tmp.as_file()
        .sync_all()
        .map_err(|err| KitError::io("syncing temporary launcher file", err))?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let perms = fs::Permissions::from_mode(0o755);
        fs::set_permissions(tmp.path(), perms)
            .map_err(|err| KitError::io("setting 0o755 executable permissions", err))?;
    }

    tmp.persist(dest).map_err(|err| {
        KitError::io(
            format!("atomically renaming launcher to '{}'", dest.display()),
            err.error,
        )
    })?;

    Ok(hex_sha256(bytes))
}
