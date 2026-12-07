//! Error types for the executable launcher kit.

use specmark::spec;

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime");

/// Errors produced while building, patching, signing, inspecting, or emitting
/// native binary and managed script launchers.
///
/// ```
/// use vibe_exe_runner_kit::KitError;
///
/// let err = KitError::SlotNotFound;
/// assert!(err.to_string().contains("PROP-059#launcher-runtime"));
/// ```
#[derive(Debug, thiserror::Error)]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
pub enum KitError {
    /// Failed to gunzip the embedded host runner binary stub.
    #[error(
        "failed to decompress embedded host runner stub: {detail}; rebuild vibe-exe-runner-kit (spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime)"
    )]
    StubDecompress {
        /// Diagnostic detail from the gzip decoder.
        detail: String,
    },

    /// The unpatched slot sentinel did not appear the expected number of times.
    #[error(
        "expected {expected} unpatched config slot sentinel(s), found {found}; pass an unpatched vibe-exe-runner stub (spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime)"
    )]
    SlotSentinelCount {
        /// Expected match count (always 1).
        expected: usize,
        /// Actual number of matches found in the stub binary.
        found: usize,
    },

    /// No valid patched config slot magic was found during inspection.
    #[error(
        "patched config slot magic VIBE_EXERUN_CFG1 not found; pass a launcher produced by patch_config_slot (spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime)"
    )]
    SlotNotFound,

    /// The config slot header, checksum, or TLV stream was malformed.
    #[error(
        "invalid embedded config slot: {detail}; regenerate the launcher from a valid RunnerSpec (spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime)"
    )]
    SlotInvalid {
        /// Diagnostic detail describing the slot corruption or mismatch.
        detail: String,
    },

    /// The encoded TLV payload exceeds the 64 KiB static slot capacity.
    #[error(
        "encoded config payload ({size} bytes) exceeds maximum slot payload ({max} bytes); shorten args or env entries (spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime)"
    )]
    PayloadTooLarge {
        /// Encoded payload size in bytes.
        size: usize,
        /// Maximum allowed payload size in bytes.
        max: usize,
    },

    /// The launcher specification violates required invariants.
    #[error(
        "invalid runner specification: {detail}; provide a non-empty target and valid env entries (spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime)"
    )]
    SpecInvalid {
        /// Diagnostic detail explaining what field is invalid.
        detail: String,
    },

    /// A PE32/PE32+ image or `.rsrc` resource directory could not be parsed or patched.
    #[error(
        "invalid PE binary or resource structure: {detail}; supply a valid PE32/PE32+ executable (spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime)"
    )]
    PeInvalid {
        /// Diagnostic detail describing the PE error.
        detail: String,
    },

    /// An icon asset (`.ico`, `.png`, or embedded resource) is malformed.
    #[error(
        "invalid icon asset: {detail}; supply a valid PNG or ICO file (spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime)"
    )]
    IconInvalid {
        /// Diagnostic detail describing the icon error.
        detail: String,
    },

    /// A 64-bit Mach-O binary or ad-hoc `LC_CODE_SIGNATURE` blob is malformed.
    #[error(
        "invalid Mach-O binary or signature structure: {detail}; supply a valid 64-bit arm64/x86_64 Mach-O binary (spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime)"
    )]
    MachoInvalid {
        /// Diagnostic detail describing the Mach-O error.
        detail: String,
    },

    /// An `.icns` container or macOS `.app` bundle icon metadata is malformed.
    #[error(
        "invalid ICNS icon or macOS app bundle: {detail}; verify Info.plist and .icns resources (spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime)"
    )]
    IcnsInvalid {
        /// Diagnostic detail describing the ICNS or bundle error.
        detail: String,
    },

    /// A managed launcher script header or base64 spec payload is corrupted.
    #[error(
        "corrupted managed launcher script: {detail}; re-emit the managed script launcher (spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime)"
    )]
    ScriptInvalid {
        /// Diagnostic detail describing the script parse error.
        detail: String,
    },

    /// A filesystem I/O operation failed.
    #[error(
        "I/O error during {context}: {source}; check file path and permissions (spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime)"
    )]
    Io {
        /// Human-readable operation context.
        context: String,
        /// Underlying OS I/O error.
        #[source]
        source: std::io::Error,
    },
}

impl KitError {
    /// Wrap an [`std::io::Error`] with a short operation context.
    ///
    /// ```
    /// use std::io;
    /// use vibe_exe_runner_kit::KitError;
    ///
    /// let err = KitError::io("reading icon", io::Error::from(io::ErrorKind::NotFound));
    /// assert!(err.to_string().contains("reading icon"));
    /// ```
    pub fn io(context: impl Into<String>, source: std::io::Error) -> Self {
        Self::Io {
            context: context.into(),
            source,
        }
    }
}
