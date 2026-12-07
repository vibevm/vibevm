//! Pure-Rust, cross-platform binary launcher builder, PE icon & subsystem
//! patcher, Mach-O ad-hoc signer, `.icns` writer, and managed script emitter.

#![forbid(unsafe_code)]

use std::io::Read;

use flate2::read::GzDecoder;

pub mod emit;
pub mod error;
pub mod icns;
pub mod macho;
pub mod pe;
pub mod pe_icon;
pub mod script;
pub mod slot;
pub mod spec;

pub use emit::{ResolvedIcon, build_runner_binary, resolve_icon, write_executable_atomic};
pub use error::KitError;
pub use icns::{extract_macos_app_icns, icns_from_png, render_app_info_plist};
pub use macho::{sign_macho_adhoc, verify_macho_adhoc_structure};
pub use pe::{
    SUBSYSTEM_WINDOWS_CUI, SUBSYSTEM_WINDOWS_GUI, compute_pe_checksum, patch_pe, read_pe_subsystem,
};
pub use pe_icon::{
    IconBundle, IconFrame, extract_pe_icon, icon_bundle_from_ico, icon_bundle_from_png,
};
pub use script::{parse_managed_script, render_posix_script, render_windows_cmd};
pub use slot::{
    HEADER_SIZE, MAGIC_PATCHED, MAGIC_UNPATCHED, MAX_PAYLOAD_LEN, SLOT_SIZE, inspect_binary,
    patch_config_slot,
};
pub use spec::{BinaryFormat, InspectedRunner, LauncherMode, LauncherScope, RunnerSpec};

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime");

const EMBEDDED_HOST_STUB_GZ: &[u8] =
    include_bytes!(concat!(env!("OUT_DIR"), "/vibe-exe-runner.gz"));

/// Decompress and return the embedded host `vibe-exe-runner` native stub bytes.
///
/// ```
/// use vibe_exe_runner_kit::{embedded_host_stub, slot::MAGIC_UNPATCHED};
///
/// let stub = embedded_host_stub()?;
/// assert!(stub.windows(MAGIC_UNPATCHED.len()).any(|w| w == MAGIC_UNPATCHED));
/// # Ok::<(), vibe_exe_runner_kit::KitError>(())
/// ```
pub fn embedded_host_stub() -> Result<Vec<u8>, KitError> {
    let mut decoder = GzDecoder::new(EMBEDDED_HOST_STUB_GZ);
    let mut out = Vec::new();
    decoder
        .read_to_end(&mut out)
        .map_err(|err| KitError::StubDecompress {
            detail: err.to_string(),
        })?;
    Ok(out)
}
