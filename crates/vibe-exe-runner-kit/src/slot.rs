//! Static 64 KiB config slot TLV encoder, patcher, and binary inspector.

use std::collections::BTreeMap;

use sha2::{Digest, Sha256};

use crate::error::KitError;
use crate::macho::verify_macho_adhoc_structure;
use crate::pe::read_pe_subsystem;
use crate::pe_icon::extract_pe_icon;
use crate::spec::{BinaryFormat, InspectedRunner, LauncherScope, RunnerSpec, detect_binary_format};

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime");

/// Total size in bytes of the embedded static config slot (64 KiB).
pub const SLOT_SIZE: usize = 65_536;
/// Fixed header size in bytes (`magic[16] + version[4] + flags[4] + len[4] + sha256[32]`).
pub const HEADER_SIZE: usize = 60;
/// Maximum TLV payload size in bytes inside a 64 KiB slot.
pub const MAX_PAYLOAD_LEN: usize = SLOT_SIZE - HEADER_SIZE;
/// Config slot binary format version.
pub const FORMAT_VERSION: u32 = 1;

/// 16-byte sentinel written into unpatched stubs.
pub const MAGIC_UNPATCHED: &[u8; 16] = b"VIBE_EXERUN_TMPL";
/// 16-byte magic written into patched runner slots.
pub const MAGIC_PATCHED: &[u8; 16] = b"VIBE_EXERUN_CFG1";

/// Flag bit 0: resolve relative `target` against `$exe_dir`.
pub const FLAG_TARGET_RELATIVE: u32 = 1 << 0;
/// Flag bit 1: resolve relative `working_directory` against `$exe_dir`.
pub const FLAG_CWD_RELATIVE: u32 = 1 << 1;
/// Flag bit 2: Windows PE GUI subsystem requested.
pub const FLAG_GUI_SUBSYSTEM: u32 = 1 << 2;

/// TLV tag for the required target executable path.
pub const TAG_TARGET: u8 = 0x01;
/// TLV tag for a single prepended argument.
pub const TAG_ARG: u8 = 0x02;
/// TLV tag for an `env_set` key-value entry (`u32 key_len || key || value`).
pub const TAG_ENV_SET: u8 = 0x03;
/// TLV tag for an `env_unset` variable name.
pub const TAG_ENV_UNSET: u8 = 0x04;
/// TLV tag for a single `path_prepend` directory.
pub const TAG_PATH_PREPEND: u8 = 0x05;
/// TLV tag for the optional `working_directory`.
pub const TAG_WORKING_DIR: u8 = 0x06;
/// TLV metadata tag for `launcher_key`.
pub const TAG_LAUNCHER_KEY: u8 = 0x10;
/// TLV metadata tag for `vibe_home`.
pub const TAG_VIBE_HOME: u8 = 0x11;
/// TLV metadata tag for `scope` (`"user"` / `"system"`).
pub const TAG_SCOPE: u8 = 0x12;
/// TLV metadata tag for `icon_hint`.
pub const TAG_ICON_HINT: u8 = 0x13;

/// Encode a [`RunnerSpec`] into the binary TLV stream expected by `vibe-exe-runner`.
///
/// ```
/// use vibe_exe_runner_kit::{RunnerSpec, slot::{decode_tlv_payload, encode_tlv_payload}};
///
/// let spec = RunnerSpec::new("/usr/bin/true");
/// let bytes = encode_tlv_payload(&spec)?;
/// let decoded = decode_tlv_payload(0, &bytes)?;
/// assert_eq!(decoded, spec);
/// # Ok::<(), vibe_exe_runner_kit::KitError>(())
/// ```
pub fn encode_tlv_payload(spec: &RunnerSpec) -> Result<Vec<u8>, KitError> {
    spec.validate()?;

    let mut payload = Vec::new();
    push_tlv(&mut payload, TAG_TARGET, spec.target.as_bytes())?;
    for arg in &spec.args {
        push_tlv(&mut payload, TAG_ARG, arg.as_bytes())?;
    }
    for (key, value) in &spec.env_set {
        let key_len = u32::try_from(key.len()).map_err(|_| KitError::PayloadTooLarge {
            size: key.len(),
            max: MAX_PAYLOAD_LEN,
        })?;
        let mut entry = Vec::with_capacity(4 + key.len() + value.len());
        entry.extend_from_slice(&key_len.to_le_bytes());
        entry.extend_from_slice(key.as_bytes());
        entry.extend_from_slice(value.as_bytes());
        push_tlv(&mut payload, TAG_ENV_SET, &entry)?;
    }
    for name in &spec.env_unset {
        push_tlv(&mut payload, TAG_ENV_UNSET, name.as_bytes())?;
    }
    for dir in &spec.path_prepend {
        push_tlv(&mut payload, TAG_PATH_PREPEND, dir.as_bytes())?;
    }
    if let Some(cwd) = &spec.working_directory {
        push_tlv(&mut payload, TAG_WORKING_DIR, cwd.as_bytes())?;
    }
    if let Some(key) = &spec.launcher_key {
        push_tlv(&mut payload, TAG_LAUNCHER_KEY, key.as_bytes())?;
    }
    if let Some(home) = &spec.vibe_home {
        push_tlv(&mut payload, TAG_VIBE_HOME, home.as_bytes())?;
    }
    push_tlv(&mut payload, TAG_SCOPE, spec.scope.as_str().as_bytes())?;
    if let Some(hint) = &spec.icon_hint {
        push_tlv(&mut payload, TAG_ICON_HINT, hint.as_bytes())?;
    }

    if payload.len() > MAX_PAYLOAD_LEN {
        return Err(KitError::PayloadTooLarge {
            size: payload.len(),
            max: MAX_PAYLOAD_LEN,
        });
    }
    Ok(payload)
}

/// Decode a binary TLV stream and header `flags` back into a [`RunnerSpec`].
///
/// ```
/// use vibe_exe_runner_kit::{
///     RunnerSpec,
///     slot::{FLAG_GUI_SUBSYSTEM, decode_tlv_payload, encode_tlv_payload},
/// };
///
/// let mut spec = RunnerSpec::new("app.exe");
/// spec.gui = true;
/// let payload = encode_tlv_payload(&spec)?;
/// let decoded = decode_tlv_payload(FLAG_GUI_SUBSYSTEM, &payload)?;
/// assert!(decoded.gui);
/// # Ok::<(), vibe_exe_runner_kit::KitError>(())
/// ```
pub fn decode_tlv_payload(flags: u32, payload: &[u8]) -> Result<RunnerSpec, KitError> {
    let mut target: Option<String> = None;
    let mut args = Vec::new();
    let mut env_set = BTreeMap::new();
    let mut env_unset = Vec::new();
    let mut path_prepend = Vec::new();
    let mut working_directory: Option<String> = None;
    let mut launcher_key: Option<String> = None;
    let mut vibe_home: Option<String> = None;
    let mut scope = LauncherScope::User;
    let mut icon_hint: Option<String> = None;

    let mut pos = 0usize;
    while pos < payload.len() {
        if payload.len() - pos < 5 {
            return Err(KitError::SlotInvalid {
                detail: "truncated TLV record header".to_owned(),
            });
        }
        let tag = payload[pos];
        let len = u32::from_le_bytes([
            payload[pos + 1],
            payload[pos + 2],
            payload[pos + 3],
            payload[pos + 4],
        ]) as usize;
        pos += 5;

        if len > payload.len() - pos {
            return Err(KitError::SlotInvalid {
                detail: format!("truncated TLV value for tag 0x{tag:02x}"),
            });
        }
        let val = &payload[pos..pos + len];
        pos += len;

        match tag {
            TAG_TARGET => {
                if target.is_some() {
                    return Err(KitError::SlotInvalid {
                        detail: "duplicate target TLV tag".to_owned(),
                    });
                }
                let s = decode_utf8(tag, val)?;
                if s.is_empty() {
                    return Err(KitError::SlotInvalid {
                        detail: "empty target TLV tag".to_owned(),
                    });
                }
                target = Some(s);
            }
            TAG_ARG => args.push(decode_utf8(tag, val)?),
            TAG_ENV_SET => {
                if val.len() < 4 {
                    return Err(KitError::SlotInvalid {
                        detail: "malformed env_set TLV value".to_owned(),
                    });
                }
                let key_len = u32::from_le_bytes([val[0], val[1], val[2], val[3]]) as usize;
                if key_len == 0 || key_len > val.len() - 4 {
                    return Err(KitError::SlotInvalid {
                        detail: "malformed env_set key length".to_owned(),
                    });
                }
                let key = decode_utf8(tag, &val[4..4 + key_len])?;
                let value = decode_utf8(tag, &val[4 + key_len..])?;
                env_set.insert(key, value);
            }
            TAG_ENV_UNSET => env_unset.push(decode_utf8(tag, val)?),
            TAG_PATH_PREPEND => path_prepend.push(decode_utf8(tag, val)?),
            TAG_WORKING_DIR => {
                if working_directory.is_some() {
                    return Err(KitError::SlotInvalid {
                        detail: "duplicate working_directory TLV tag".to_owned(),
                    });
                }
                working_directory = Some(decode_utf8(tag, val)?);
            }
            TAG_LAUNCHER_KEY => launcher_key = Some(decode_utf8(tag, val)?),
            TAG_VIBE_HOME => vibe_home = Some(decode_utf8(tag, val)?),
            TAG_SCOPE => {
                let raw = decode_utf8(tag, val)?;
                scope = LauncherScope::parse(&raw)?;
            }
            TAG_ICON_HINT => icon_hint = Some(decode_utf8(tag, val)?),
            0x14..=0x1F => {}
            _ => {
                return Err(KitError::SlotInvalid {
                    detail: format!("unknown TLV tag 0x{tag:02x}"),
                });
            }
        }
    }

    let target = target.ok_or_else(|| KitError::SlotInvalid {
        detail: "missing required target TLV tag".to_owned(),
    })?;

    Ok(RunnerSpec {
        target,
        args,
        env_set,
        env_unset,
        path_prepend,
        working_directory,
        target_relative: (flags & FLAG_TARGET_RELATIVE) != 0,
        cwd_relative: (flags & FLAG_CWD_RELATIVE) != 0,
        gui: (flags & FLAG_GUI_SUBSYSTEM) != 0,
        icon_hint,
        launcher_key,
        vibe_home,
        scope,
    })
}

/// Patch the unique 64 KiB `VIBE_EXERUN_TMPL` slot inside `stub` in place.
///
/// ```
/// use vibe_exe_runner_kit::{RunnerSpec, embedded_host_stub, inspect_binary, patch_config_slot};
///
/// let stub = embedded_host_stub()?;
/// let mut spec = RunnerSpec::new("/usr/bin/env");
/// spec.args = vec!["--version".to_owned()];
/// let patched = patch_config_slot(&stub, &spec)?;
/// let inspected = inspect_binary(&patched)?;
/// assert_eq!(inspected.spec, spec);
/// # Ok::<(), vibe_exe_runner_kit::KitError>(())
/// ```
pub fn patch_config_slot(stub: &[u8], spec: &RunnerSpec) -> Result<Vec<u8>, KitError> {
    let matches = find_all_occurrences(stub, MAGIC_UNPATCHED);
    if matches.len() != 1 {
        return Err(KitError::SlotSentinelCount {
            expected: 1,
            found: matches.len(),
        });
    }
    let offset = matches[0];
    if offset
        .checked_add(SLOT_SIZE)
        .is_none_or(|end| end > stub.len())
    {
        return Err(KitError::SlotInvalid {
            detail: format!(
                "config slot at offset {offset} does not have {SLOT_SIZE} trailing bytes"
            ),
        });
    }

    let payload = encode_tlv_payload(spec)?;
    let digest = Sha256::digest(&payload);
    let mut flags = 0u32;
    if spec.target_relative {
        flags |= FLAG_TARGET_RELATIVE;
    }
    if spec.cwd_relative {
        flags |= FLAG_CWD_RELATIVE;
    }
    if spec.gui {
        flags |= FLAG_GUI_SUBSYSTEM;
    }
    let payload_len_u32 = u32::try_from(payload.len()).map_err(|_| KitError::PayloadTooLarge {
        size: payload.len(),
        max: MAX_PAYLOAD_LEN,
    })?;

    let mut out = stub.to_vec();
    out[offset..offset + SLOT_SIZE].fill(0);
    out[offset..offset + 16].copy_from_slice(MAGIC_PATCHED);
    out[offset + 16..offset + 20].copy_from_slice(&FORMAT_VERSION.to_le_bytes());
    out[offset + 20..offset + 24].copy_from_slice(&flags.to_le_bytes());
    out[offset + 24..offset + 28].copy_from_slice(&payload_len_u32.to_le_bytes());
    out[offset + 28..offset + 60].copy_from_slice(&digest);
    out[offset + HEADER_SIZE..offset + HEADER_SIZE + payload.len()].copy_from_slice(&payload);

    Ok(out)
}

/// Inspect a patched native launcher binary, verifying its config slot SHA-256
/// and probing container-specific metadata.
///
/// ```
/// use vibe_exe_runner_kit::{RunnerSpec, embedded_host_stub, inspect_binary, patch_config_slot};
///
/// let stub = embedded_host_stub()?;
/// let patched = patch_config_slot(&stub, &RunnerSpec::new("/bin/echo"))?;
/// let inspected = inspect_binary(&patched)?;
/// assert_eq!(inspected.spec.target, "/bin/echo");
/// # Ok::<(), vibe_exe_runner_kit::KitError>(())
/// ```
pub fn inspect_binary(bytes: &[u8]) -> Result<InspectedRunner, KitError> {
    let format = detect_binary_format(bytes).ok_or_else(|| KitError::SlotInvalid {
        detail: "unrecognized executable binary format".to_owned(),
    })?;

    let matches = find_all_occurrences(bytes, MAGIC_PATCHED);
    if matches.is_empty() {
        return Err(KitError::SlotNotFound);
    }

    let mut decoded_spec: Option<RunnerSpec> = None;
    let mut plausible_error: Option<KitError> = None;

    for offset in matches {
        if offset
            .checked_add(HEADER_SIZE)
            .is_none_or(|end| end > bytes.len())
        {
            continue;
        }
        let version = u32::from_le_bytes([
            bytes[offset + 16],
            bytes[offset + 17],
            bytes[offset + 18],
            bytes[offset + 19],
        ]);
        let flags = u32::from_le_bytes([
            bytes[offset + 20],
            bytes[offset + 21],
            bytes[offset + 22],
            bytes[offset + 23],
        ]);
        let payload_len = u32::from_le_bytes([
            bytes[offset + 24],
            bytes[offset + 25],
            bytes[offset + 26],
            bytes[offset + 27],
        ]) as usize;

        if version != FORMAT_VERSION || payload_len > MAX_PAYLOAD_LEN {
            continue;
        }
        let Some(payload_end) = offset
            .checked_add(HEADER_SIZE)
            .and_then(|s| s.checked_add(payload_len))
        else {
            continue;
        };
        if payload_end > bytes.len() {
            continue;
        }

        let payload = &bytes[offset + HEADER_SIZE..payload_end];
        let expected_sha = &bytes[offset + 28..offset + 60];
        let actual_sha = Sha256::digest(payload);
        if actual_sha.as_slice() != expected_sha {
            plausible_error = Some(KitError::SlotInvalid {
                detail: "embedded config slot SHA-256 verification failed".to_owned(),
            });
            continue;
        }

        match decode_tlv_payload(flags, payload) {
            Ok(spec) => {
                decoded_spec = Some(spec);
                break;
            }
            Err(err) => {
                plausible_error = Some(err);
            }
        }
    }

    let spec = match decoded_spec {
        Some(spec) => spec,
        None => return Err(plausible_error.unwrap_or(KitError::SlotNotFound)),
    };

    let (pe_subsystem, has_embedded_icon, has_macho_adhoc_signature) = match format {
        BinaryFormat::Elf => (None, false, false),
        BinaryFormat::Pe => {
            let subsystem = read_pe_subsystem(bytes)?;
            let has_icon = extract_pe_icon(bytes)?.is_some();
            (subsystem, has_icon, false)
        }
        BinaryFormat::MachO => {
            let signed = verify_macho_adhoc_structure(bytes).unwrap_or(false);
            (None, false, signed)
        }
    };

    Ok(InspectedRunner {
        format,
        spec,
        pe_subsystem,
        has_embedded_icon,
        has_macho_adhoc_signature,
        file_sha256: hex_sha256(bytes),
    })
}

/// Compute the lowercase hex SHA-256 digest of `bytes`.
pub(crate) fn hex_sha256(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

fn push_tlv(buf: &mut Vec<u8>, tag: u8, val: &[u8]) -> Result<(), KitError> {
    let len = u32::try_from(val.len()).map_err(|_| KitError::PayloadTooLarge {
        size: val.len(),
        max: MAX_PAYLOAD_LEN,
    })?;
    buf.push(tag);
    buf.extend_from_slice(&len.to_le_bytes());
    buf.extend_from_slice(val);
    Ok(())
}

fn decode_utf8(tag: u8, bytes: &[u8]) -> Result<String, KitError> {
    std::str::from_utf8(bytes)
        .map(str::to_owned)
        .map_err(|_| KitError::SlotInvalid {
            detail: format!("TLV tag 0x{tag:02x} contains invalid UTF-8"),
        })
}

fn find_all_occurrences(haystack: &[u8], needle: &[u8]) -> Vec<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut idx = 0usize;
    let limit = haystack.len() - needle.len();
    while idx <= limit {
        if &haystack[idx..idx + needle.len()] == needle {
            out.push(idx);
            idx += needle.len();
        } else {
            idx += 1;
        }
    }
    out
}
