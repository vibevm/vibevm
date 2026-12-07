//! Launcher specification, scope, mode, and binary inspection data models.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::KitError;

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime");

/// Launcher emission format: native binary wrapper or managed shell/cmd script.
///
/// ```
/// use vibe_exe_runner_kit::LauncherMode;
///
/// assert_eq!(LauncherMode::default(), LauncherMode::Binary);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LauncherMode {
    /// Compiled native stub with patched 64 KiB static config slot.
    #[default]
    Binary,
    /// Lossless managed POSIX `/bin/sh` or Windows `.cmd` script.
    Script,
}

/// Installation scope recorded in launcher metadata.
///
/// ```
/// use vibe_exe_runner_kit::LauncherScope;
///
/// assert_eq!(LauncherScope::User.as_str(), "user");
/// assert_eq!(LauncherScope::System.as_str(), "system");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LauncherScope {
    /// Installed for the current user.
    #[default]
    User,
    /// Installed machine-wide for all users.
    System,
}

impl LauncherScope {
    /// Return the canonical lowercase wire representation (`"user"` or `"system"`).
    ///
    /// ```
    /// use vibe_exe_runner_kit::LauncherScope;
    ///
    /// assert_eq!(LauncherScope::parse("system").ok(), Some(LauncherScope::System));
    /// ```
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::System => "system",
        }
    }

    /// Parse `"user"` or `"system"` into a [`LauncherScope`].
    ///
    /// ```
    /// use vibe_exe_runner_kit::LauncherScope;
    ///
    /// assert_eq!(LauncherScope::parse("user").ok(), Some(LauncherScope::User));
    /// assert!(LauncherScope::parse("invalid").is_err());
    /// ```
    pub fn parse(raw: &str) -> Result<Self, KitError> {
        match raw {
            "user" => Ok(Self::User),
            "system" => Ok(Self::System),
            other => Err(KitError::SlotInvalid {
                detail: format!("unknown launcher scope '{other}'"),
            }),
        }
    }
}

/// Executable container format recognized by the launcher kit.
///
/// ```
/// use vibe_exe_runner_kit::{BinaryFormat, spec::detect_binary_format};
///
/// assert_eq!(detect_binary_format(b"\x7fELF\x02\x01"), Some(BinaryFormat::Elf));
/// assert_eq!(detect_binary_format(b"MZ\x90\x00"), Some(BinaryFormat::Pe));
/// assert_eq!(detect_binary_format(&[0xCF, 0xFA, 0xED, 0xFE]), Some(BinaryFormat::MachO));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BinaryFormat {
    /// Linux / BSD ELF executable.
    Elf,
    /// Windows PE32 / PE32+ executable.
    Pe,
    /// macOS 64-bit Mach-O executable.
    MachO,
}

/// Detect the container format from the leading magic bytes of an executable.
///
/// ```
/// use vibe_exe_runner_kit::{BinaryFormat, spec::detect_binary_format};
///
/// assert_eq!(detect_binary_format(b"\x7fELF"), Some(BinaryFormat::Elf));
/// assert_eq!(detect_binary_format(b"not-a-bin"), None);
/// ```
pub fn detect_binary_format(bytes: &[u8]) -> Option<BinaryFormat> {
    if bytes.starts_with(b"\x7fELF") {
        return Some(BinaryFormat::Elf);
    }
    if bytes.starts_with(b"MZ") {
        return Some(BinaryFormat::Pe);
    }
    if bytes.len() >= 4 {
        let magic = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        if matches!(
            magic,
            0xFEED_FACF | 0xCF_FA_ED_FE | 0xFEED_FACE | 0xCE_FA_ED_FE | 0xCAFE_BABE | 0xBE_BA_FE_CA
        ) {
            return Some(BinaryFormat::MachO);
        }
    }
    None
}

/// Complete, lossless specification embedded in a binary slot or managed script.
///
/// ```
/// use vibe_exe_runner_kit::RunnerSpec;
///
/// let spec = RunnerSpec::new("/usr/bin/env");
/// assert!(spec.validate().is_ok());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunnerSpec {
    /// Target executable path (may contain `$exe_dir` or be relative when `target_relative` is true).
    pub target: String,
    /// Fixed arguments prepended before any caller-supplied arguments.
    #[serde(default)]
    pub args: Vec<String>,
    /// Environment variables to set (`$exe_dir` is expanded in values).
    #[serde(default)]
    pub env_set: BTreeMap<String, String>,
    /// Environment variable names to remove from the child environment.
    #[serde(default)]
    pub env_unset: Vec<String>,
    /// Directories to prepend to `PATH` (`$exe_dir` is expanded).
    #[serde(default)]
    pub path_prepend: Vec<String>,
    /// Optional working directory (`$exe_dir` is expanded; relative to `$exe_dir` when `cwd_relative` is true).
    #[serde(default)]
    pub working_directory: Option<String>,
    /// When true, a relative `target` resolves against the launcher's directory.
    #[serde(default)]
    pub target_relative: bool,
    /// When true, a relative `working_directory` resolves against the launcher's directory.
    #[serde(default)]
    pub cwd_relative: bool,
    /// When true, Windows PE launchers use `IMAGE_SUBSYSTEM_WINDOWS_GUI` (2).
    #[serde(default)]
    pub gui: bool,
    /// Optional advisory icon hint recorded in metadata TLV tag `0x13`.
    #[serde(default)]
    pub icon_hint: Option<String>,
    /// Optional stable launcher key recorded in metadata TLV tag `0x10`.
    #[serde(default)]
    pub launcher_key: Option<String>,
    /// Optional Vibe home directory recorded in metadata TLV tag `0x11`.
    #[serde(default)]
    pub vibe_home: Option<String>,
    /// User or system installation scope recorded in metadata TLV tag `0x12`.
    #[serde(default)]
    pub scope: LauncherScope,
}

impl RunnerSpec {
    /// Construct a minimal specification targeting `target` with default options.
    ///
    /// ```
    /// use vibe_exe_runner_kit::{LauncherScope, RunnerSpec};
    ///
    /// let spec = RunnerSpec::new("bin/tool");
    /// assert_eq!(spec.target, "bin/tool");
    /// assert_eq!(spec.scope, LauncherScope::User);
    /// ```
    pub fn new(target: impl Into<String>) -> Self {
        Self {
            target: target.into(),
            args: Vec::new(),
            env_set: BTreeMap::new(),
            env_unset: Vec::new(),
            path_prepend: Vec::new(),
            working_directory: None,
            target_relative: false,
            cwd_relative: false,
            gui: false,
            icon_hint: None,
            launcher_key: None,
            vibe_home: None,
            scope: LauncherScope::User,
        }
    }

    /// Validate that all fields satisfy the config slot wire invariants.
    ///
    /// ```
    /// use vibe_exe_runner_kit::RunnerSpec;
    ///
    /// assert!(RunnerSpec::new("").validate().is_err());
    /// assert!(RunnerSpec::new("/bin/echo").validate().is_ok());
    /// ```
    pub fn validate(&self) -> Result<(), KitError> {
        if self.target.is_empty() {
            return Err(KitError::SpecInvalid {
                detail: "target must not be empty".to_owned(),
            });
        }
        if self.target.contains('\0') {
            return Err(KitError::SpecInvalid {
                detail: "target must not contain NUL bytes".to_owned(),
            });
        }
        for (key, value) in &self.env_set {
            if key.is_empty() {
                return Err(KitError::SpecInvalid {
                    detail: "env_set key must not be empty".to_owned(),
                });
            }
            if key.contains('\0') || value.contains('\0') {
                return Err(KitError::SpecInvalid {
                    detail: format!("env_set entry '{key}' must not contain NUL bytes"),
                });
            }
        }
        for name in &self.env_unset {
            if name.is_empty() || name.contains('\0') {
                return Err(KitError::SpecInvalid {
                    detail: "env_unset name must be non-empty and contain no NUL bytes".to_owned(),
                });
            }
        }
        Ok(())
    }
}

/// Result of inspecting a patched native launcher binary.
///
/// ```
/// use vibe_exe_runner_kit::{
///     BinaryFormat, InspectedRunner, RunnerSpec, embedded_host_stub, inspect_binary,
///     patch_config_slot,
/// };
///
/// let stub = embedded_host_stub()?;
/// let patched = patch_config_slot(&stub, &RunnerSpec::new("/bin/true"))?;
/// let info: InspectedRunner = inspect_binary(&patched)?;
/// assert_eq!(info.spec.target, "/bin/true");
/// assert_eq!(info.file_sha256.len(), 64);
/// # Ok::<(), vibe_exe_runner_kit::KitError>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InspectedRunner {
    /// Detected executable container format.
    pub format: BinaryFormat,
    /// Decoded and SHA-256 verified embedded launcher specification.
    pub spec: RunnerSpec,
    /// Windows PE `OptionalHeader.Subsystem` value (`2` GUI, `3` CUI) when `format == Pe`.
    pub pe_subsystem: Option<u16>,
    /// Whether an embedded icon resource was detected in the binary.
    pub has_embedded_icon: bool,
    /// Whether a valid Mach-O ad-hoc `LC_CODE_SIGNATURE` was verified in the binary.
    pub has_macho_adhoc_signature: bool,
    /// Lowercase hex SHA-256 digest of the complete binary file.
    pub file_sha256: String,
}
