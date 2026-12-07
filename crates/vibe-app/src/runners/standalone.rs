//! Standalone launcher inspection and creation (`PROP-059#launcher-runtime`):
//! inspects both patched `exe-runner` native binaries and lossless managed vibe
//! scripts, and emits standalone launchers through the 3-step icon cascade.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime");

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use specmark::spec;
use vibe_exe_runner_kit::{
    BinaryFormat, KitError, LauncherMode, ResolvedIcon, RunnerSpec, build_runner_binary,
    embedded_host_stub, inspect_binary, parse_managed_script, render_posix_script,
    render_windows_cmd, resolve_icon, spec::detect_binary_format, write_executable_atomic,
};

use crate::error::AppError;
use crate::error_runners::RunnerError;

/// Unified inspection result for either a patched `exe-runner` binary or a
/// lossless managed vibe script (`PROP-059#launcher-runtime`).
///
/// ```
/// use vibe_app::{LauncherMode, RunnerSpec, create_standalone, inspect_path};
///
/// let dir = tempfile::tempdir().unwrap();
/// let out = dir.path().join("demo");
/// let spec = RunnerSpec::new("/usr/bin/env");
/// create_standalone(&spec, &out, LauncherMode::Script, None).unwrap();
/// let info = inspect_path(&out).unwrap();
/// assert_eq!(info.format, LauncherMode::Script);
/// assert_eq!(info.spec, spec);
/// assert_eq!(info.sha256.len(), 64);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[spec(documents = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
pub struct InspectedLauncher {
    /// Launcher representation on disk (`Binary` or `Script`).
    pub format: LauncherMode,
    /// Decoded lossless specification (target, args, env, unset, path_prepend, cwd, gui, metadata).
    pub spec: RunnerSpec,
    /// Executable container format when `format == LauncherMode::Binary`.
    pub binary_format: Option<BinaryFormat>,
    /// Windows PE subsystem (`2` GUI, `3` CUI) when `binary_format == Some(BinaryFormat::Pe)`.
    pub pe_subsystem: Option<u16>,
    /// Whether an embedded icon resource was detected in the binary.
    pub has_embedded_icon: bool,
    /// Whether a valid Mach-O ad-hoc `LC_CODE_SIGNATURE` was verified.
    pub has_macho_adhoc_signature: bool,
    /// Lowercase hex SHA-256 digest of the launcher file on disk.
    pub sha256: String,
}

/// Receipt returned after emitting a standalone `exe-runner` binary or managed
/// script (`PROP-059#launcher-runtime`).
///
/// ```
/// use vibe_app::{LauncherMode, RunnerSpec, create_standalone};
///
/// let dir = tempfile::tempdir().unwrap();
/// let out = dir.path().join("demo-bin");
/// let created = create_standalone(&RunnerSpec::new("/bin/echo"), &out, LauncherMode::Binary, None).unwrap();
/// assert_eq!(created.mode, LauncherMode::Binary);
/// assert_eq!(created.sha256.len(), 64);
/// assert!(created.binary_format.is_some());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[spec(documents = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
pub struct CreatedLauncher {
    /// Output path atomically written on disk.
    pub path: PathBuf,
    /// Emitted launcher format (`Binary` or `Script`).
    pub mode: LauncherMode,
    /// Lowercase hex SHA-256 digest of the written file.
    pub sha256: String,
    /// Detected native binary format when `mode == LauncherMode::Binary`.
    pub binary_format: Option<BinaryFormat>,
    /// `true` when step 1 (explicit icon) or step 2 (target icon) resolved a non-default icon.
    pub custom_icon_resolved: bool,
}

/// Inspect a patched `exe-runner` native binary or lossless managed vibe script
/// at `path`, returning its decoded [`RunnerSpec`], container metadata, and
/// live file SHA-256 (`PROP-059#launcher-runtime`).
///
/// ```
/// use vibe_app::{LauncherMode, RunnerSpec, create_standalone, inspect_path};
///
/// let dir = tempfile::tempdir().unwrap();
/// let path = dir.path().join("demo");
/// let mut spec = RunnerSpec::new("/bin/echo");
/// spec.args = vec!["hello".into()];
/// create_standalone(&spec, &path, LauncherMode::Binary, None).unwrap();
/// let inspected = inspect_path(&path).unwrap();
/// assert_eq!(inspected.format, LauncherMode::Binary);
/// assert_eq!(inspected.spec, spec);
/// ```
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
pub fn inspect_path(path: &Path) -> Result<InspectedLauncher, AppError> {
    let bytes = read_launcher_bytes(path)?;
    inspect_bytes(path, &bytes)
}

/// Create a standalone `exe-runner` binary or lossless managed script at `out`
/// using the 3-step icon resolution cascade and atomic executable writes
/// (`PROP-059#launcher-runtime`).
///
/// ```
/// use vibe_app::{LauncherMode, RunnerSpec, create_standalone, inspect_path};
///
/// let dir = tempfile::tempdir().unwrap();
/// let out = dir.path().join("tool");
/// let spec = RunnerSpec::new("/usr/bin/true");
/// let created = create_standalone(&spec, &out, LauncherMode::Script, None).unwrap();
/// assert_eq!(created.path, out);
/// assert_eq!(inspect_path(&out).unwrap().spec, spec);
/// ```
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
pub fn create_standalone(
    spec: &RunnerSpec,
    out: &Path,
    mode: LauncherMode,
    explicit_icon: Option<&Path>,
) -> Result<CreatedLauncher, AppError> {
    let emitted = emit_launcher_bytes(spec, mode, explicit_icon, out, is_windows_script_path(out))?;
    let sha256 = write_launcher_atomic(out, &emitted.bytes)?;
    Ok(CreatedLauncher {
        path: out.to_path_buf(),
        mode,
        sha256,
        binary_format: emitted.binary_format,
        custom_icon_resolved: emitted.custom_icon_resolved,
    })
}

pub(crate) struct EmittedLauncher {
    pub(crate) bytes: Vec<u8>,
    pub(crate) binary_format: Option<BinaryFormat>,
    pub(crate) custom_icon_resolved: bool,
}

pub(crate) fn read_launcher_bytes(path: &Path) -> Result<Vec<u8>, AppError> {
    fs::read(path).map_err(|source| {
        if source.kind() == ErrorKind::NotFound {
            RunnerError::NotFound {
                path: path.display().to_string(),
            }
            .into()
        } else {
            RunnerError::ReceiptIo {
                action: "reading",
                path: path.display().to_string(),
                source,
            }
            .into()
        }
    })
}

pub(crate) fn inspect_bytes(path: &Path, bytes: &[u8]) -> Result<InspectedLauncher, AppError> {
    let sha256 = hex_sha256(bytes);
    if detect_binary_format(bytes).is_some() {
        let info = inspect_binary(bytes).map_err(|err| RunnerError::ForeignLauncher {
            path: path.display().to_string(),
            reason: err.to_string(),
        })?;
        return Ok(InspectedLauncher {
            format: LauncherMode::Binary,
            spec: info.spec,
            binary_format: Some(info.format),
            pe_subsystem: info.pe_subsystem,
            has_embedded_icon: info.has_embedded_icon,
            has_macho_adhoc_signature: info.has_macho_adhoc_signature,
            sha256,
        });
    }

    let text = std::str::from_utf8(bytes).map_err(|_| RunnerError::ForeignLauncher {
        path: path.display().to_string(),
        reason: "file is neither a supported executable binary nor a UTF-8 managed script"
            .to_owned(),
    })?;
    match parse_managed_script(text) {
        Ok(Some(spec)) => Ok(InspectedLauncher {
            format: LauncherMode::Script,
            spec,
            binary_format: None,
            pe_subsystem: None,
            has_embedded_icon: false,
            has_macho_adhoc_signature: false,
            sha256,
        }),
        Ok(None) => Err(RunnerError::ForeignLauncher {
            path: path.display().to_string(),
            reason: "script does not carry a `vibe-managed-launcher: 1` header".to_owned(),
        }
        .into()),
        Err(err) => Err(RunnerError::ForeignLauncher {
            path: path.display().to_string(),
            reason: err.to_string(),
        }
        .into()),
    }
}

pub(crate) fn emit_launcher_bytes(
    spec: &RunnerSpec,
    mode: LauncherMode,
    explicit_icon: Option<&Path>,
    out_hint: &Path,
    windows_script: bool,
) -> Result<EmittedLauncher, AppError> {
    let ident = spec
        .launcher_key
        .as_deref()
        .unwrap_or("org.vibevm.standalone");
    spec.validate().map_err(|err| RunnerError::Emit {
        step: ident.to_owned(),
        reason: err.to_string(),
    })?;

    let fallback_icon = spec
        .icon_hint
        .as_deref()
        .map(Path::new)
        .filter(|path| path.is_file());
    let effective_icon = explicit_icon.or(fallback_icon);
    let target_for_icon = resolve_target_for_icon(spec, out_hint);
    let resolved_icon = resolve_icon(effective_icon, target_for_icon.as_deref())
        .map_err(|err| map_kit_error(ident, err))?;
    let custom_icon_resolved = resolved_icon != ResolvedIcon::KeepStubDefault;

    match mode {
        LauncherMode::Binary => {
            let stub = embedded_host_stub().map_err(|err| map_kit_error(ident, err))?;
            let bytes = build_runner_binary(&stub, spec, &resolved_icon, ident)
                .map_err(|err| map_kit_error(ident, err))?;
            let binary_format = detect_binary_format(&bytes);
            Ok(EmittedLauncher {
                bytes,
                binary_format,
                custom_icon_resolved,
            })
        }
        LauncherMode::Script => {
            let bytes = if windows_script {
                render_windows_cmd(spec).into_bytes()
            } else {
                render_posix_script(spec).into_bytes()
            };
            Ok(EmittedLauncher {
                bytes,
                binary_format: None,
                custom_icon_resolved,
            })
        }
    }
}

pub(crate) fn write_launcher_atomic(dest: &Path, bytes: &[u8]) -> Result<String, AppError> {
    write_executable_atomic(dest, bytes)
        .map_err(|err| match err {
            KitError::Io { source, .. } if source.kind() == ErrorKind::PermissionDenied => {
                RunnerError::SystemPermissionDenied {
                    path: dest.display().to_string(),
                }
            }
            other => RunnerError::Emit {
                step: dest.display().to_string(),
                reason: other.to_string(),
            },
        })
        .map_err(Into::into)
}

pub(crate) fn is_windows_script_path(path: &Path) -> bool {
    cfg!(windows)
        || path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("cmd") || ext.eq_ignore_ascii_case("bat"))
}

pub(crate) fn canonical_script_bytes(spec: &RunnerSpec, raw_bytes: &[u8]) -> Vec<u8> {
    let is_cmd = raw_bytes
        .strip_prefix(b"@echo off")
        .or_else(|| raw_bytes.strip_prefix(b"@ECHO OFF"))
        .is_some();
    if is_cmd {
        render_windows_cmd(spec).into_bytes()
    } else {
        render_posix_script(spec).into_bytes()
    }
}

pub(crate) fn hex_sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn resolve_target_for_icon(spec: &RunnerSpec, out_hint: &Path) -> Option<PathBuf> {
    let parent = out_hint.parent().unwrap_or(Path::new("."));
    if spec.target.contains("$exe_dir") {
        let expanded = spec
            .target
            .replace("$exe_dir", &parent.display().to_string());
        return Some(PathBuf::from(expanded));
    }
    let path = PathBuf::from(&spec.target);
    if spec.target_relative && !path.is_absolute() {
        Some(parent.join(path))
    } else {
        Some(path)
    }
}

fn map_kit_error(ident: &str, err: KitError) -> AppError {
    match err {
        KitError::Io { context, source } if source.kind() == ErrorKind::PermissionDenied => {
            RunnerError::SystemPermissionDenied { path: context }.into()
        }
        other => RunnerError::Emit {
            step: ident.to_owned(),
            reason: other.to_string(),
        }
        .into(),
    }
}
