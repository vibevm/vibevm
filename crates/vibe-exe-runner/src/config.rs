//! Embedded 64 KiB static config slot, binary TLV decoder, and `$exe_dir` expansion.

use std::fmt;
use std::path::{Path, PathBuf};

use crate::sha256::sha256;

pub(crate) const SLOT_SIZE: usize = 65_536;
pub(crate) const HEADER_SIZE: usize = 60;
pub(crate) const MAX_PAYLOAD_LEN: usize = SLOT_SIZE - HEADER_SIZE;
pub(crate) const FORMAT_VERSION: u32 = 1;

pub(crate) const MAGIC_PATCHED: [u8; 16] = *b"VIBE_EXERUN_CFG1";

pub(crate) const FLAG_TARGET_RELATIVE: u32 = 1 << 0;
pub(crate) const FLAG_CWD_RELATIVE: u32 = 1 << 1;
#[allow(dead_code)]
pub(crate) const FLAG_GUI_SUBSYSTEM: u32 = 1 << 2;

pub(crate) const TAG_TARGET: u8 = 0x01;
pub(crate) const TAG_ARG: u8 = 0x02;
pub(crate) const TAG_ENV_SET: u8 = 0x03;
pub(crate) const TAG_ENV_UNSET: u8 = 0x04;
pub(crate) const TAG_PATH_PREPEND: u8 = 0x05;
pub(crate) const TAG_WORKING_DIR: u8 = 0x06;
pub(crate) const TAG_LAUNCHER_KEY: u8 = 0x10;
pub(crate) const TAG_VIBE_HOME: u8 = 0x11;
pub(crate) const TAG_SCOPE: u8 = 0x12;
pub(crate) const TAG_ICON_HINT: u8 = 0x13;

// Mask the unpatched sentinel in code so the literal 16-byte sentinel appears
// exactly once in the compiled binary (at byte 0 of `CONFIG_SLOT`).
const SENTINEL_MASK: u8 = 0x5A;
const UNPATCHED_MAGIC_MASKED: [u8; 16] = [
    b'V' ^ SENTINEL_MASK,
    b'I' ^ SENTINEL_MASK,
    b'B' ^ SENTINEL_MASK,
    b'E' ^ SENTINEL_MASK,
    b'_' ^ SENTINEL_MASK,
    b'E' ^ SENTINEL_MASK,
    b'X' ^ SENTINEL_MASK,
    b'E' ^ SENTINEL_MASK,
    b'R' ^ SENTINEL_MASK,
    b'U' ^ SENTINEL_MASK,
    b'N' ^ SENTINEL_MASK,
    b'_' ^ SENTINEL_MASK,
    b'T' ^ SENTINEL_MASK,
    b'M' ^ SENTINEL_MASK,
    b'P' ^ SENTINEL_MASK,
    b'L' ^ SENTINEL_MASK,
];

const fn initial_slot() -> [u8; SLOT_SIZE] {
    let mut slot = [0u8; SLOT_SIZE];
    let mut i = 0;
    while i < 16 {
        slot[i] = UNPATCHED_MAGIC_MASKED[i] ^ SENTINEL_MASK;
        i += 1;
    }
    slot
}

/// Single initialized 64 KiB file-backed config slot (`.rodata`/`.data`, never `.bss`).
#[used]
static CONFIG_SLOT: [u8; SLOT_SIZE] = initial_slot();

fn is_unpatched_magic(magic: &[u8; 16]) -> bool {
    let mut i = 0;
    while i < 16 {
        if (magic[i] ^ SENTINEL_MASK) != UNPATCHED_MAGIC_MASKED[i] {
            return false;
        }
        i += 1;
    }
    true
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SlotState {
    Unpatched,
    Configured(LauncherConfig),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LauncherConfig {
    pub flags: u32,
    pub target: String,
    pub args: Vec<String>,
    pub env_set: Vec<(String, String)>,
    pub env_unset: Vec<String>,
    pub path_prepend: Vec<String>,
    pub working_directory: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ResolvedConfig {
    pub target: PathBuf,
    pub args: Vec<String>,
    pub env_set: Vec<(String, String)>,
    pub env_unset: Vec<String>,
    pub path_prepend: Vec<PathBuf>,
    pub working_directory: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ConfigError {
    TruncatedHeader,
    InvalidMagic,
    UnsupportedVersion(u32),
    PayloadTooLarge(usize),
    TruncatedPayload,
    ChecksumMismatch,
    TruncatedTlv,
    InvalidUtf8(u8),
    EmptyTarget,
    DuplicateTarget,
    MissingTarget,
    DuplicateWorkingDirectory,
    MalformedEnvSet,
    UnknownTag(u8),
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TruncatedHeader => write!(f, "embedded config header is truncated"),
            Self::InvalidMagic => write!(f, "embedded config slot has invalid magic"),
            Self::UnsupportedVersion(v) => {
                write!(f, "unsupported embedded config format version {v}")
            }
            Self::PayloadTooLarge(len) => {
                write!(
                    f,
                    "embedded config payload length {len} exceeds maximum {MAX_PAYLOAD_LEN}"
                )
            }
            Self::TruncatedPayload => write!(f, "embedded config payload is truncated"),
            Self::ChecksumMismatch => write!(f, "embedded config SHA-256 verification failed"),
            Self::TruncatedTlv => write!(f, "embedded config TLV stream is truncated"),
            Self::InvalidUtf8(tag) => {
                write!(
                    f,
                    "embedded config TLV tag 0x{tag:02x} contains invalid UTF-8"
                )
            }
            Self::EmptyTarget => write!(f, "embedded config target must not be empty"),
            Self::DuplicateTarget => write!(f, "embedded config contains duplicate target tag"),
            Self::MissingTarget => write!(f, "embedded config is missing required target tag"),
            Self::DuplicateWorkingDirectory => {
                write!(
                    f,
                    "embedded config contains duplicate working_directory tag"
                )
            }
            Self::MalformedEnvSet => write!(f, "embedded config env_set entry is malformed"),
            Self::UnknownTag(tag) => write!(f, "embedded config contains unknown tag 0x{tag:02x}"),
        }
    }
}

struct ParsedHeader {
    flags: u32,
    payload_len: usize,
    payload_sha256: [u8; 32],
}

enum HeaderKind {
    Unpatched,
    Patched(ParsedHeader),
}

fn read_slot_bytes(offset: usize, len: usize) -> Vec<u8> {
    assert!(offset <= SLOT_SIZE && len <= SLOT_SIZE - offset);
    let slot: &[u8] = std::hint::black_box(&CONFIG_SLOT[..]);
    let mut out = Vec::with_capacity(len);
    for &byte in &slot[offset..offset + len] {
        out.push(std::hint::black_box(byte));
    }
    out
}

/// Read, verify, and decode the embedded 64 KiB static config slot.
pub(crate) fn load_embedded_slot() -> Result<SlotState, ConfigError> {
    let header_bytes = read_slot_bytes(0, HEADER_SIZE);
    let header_arr: [u8; HEADER_SIZE] = header_bytes
        .try_into()
        .map_err(|_| ConfigError::TruncatedHeader)?;
    match parse_header(&header_arr)? {
        HeaderKind::Unpatched => Ok(SlotState::Unpatched),
        HeaderKind::Patched(header) => {
            let payload = read_slot_bytes(HEADER_SIZE, header.payload_len);
            let config = verify_and_decode_payload(&header, &payload)?;
            Ok(SlotState::Configured(config))
        }
    }
}

/// Decode a raw config slot byte buffer (used for testing and verification).
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn decode_slot(slot: &[u8]) -> Result<SlotState, ConfigError> {
    if slot.len() < HEADER_SIZE {
        return Err(ConfigError::TruncatedHeader);
    }
    let header_arr: [u8; HEADER_SIZE] = slot[..HEADER_SIZE]
        .try_into()
        .map_err(|_| ConfigError::TruncatedHeader)?;
    match parse_header(&header_arr)? {
        HeaderKind::Unpatched => Ok(SlotState::Unpatched),
        HeaderKind::Patched(header) => {
            let end = HEADER_SIZE
                .checked_add(header.payload_len)
                .ok_or(ConfigError::TruncatedPayload)?;
            if end > slot.len() {
                return Err(ConfigError::TruncatedPayload);
            }
            let config = verify_and_decode_payload(&header, &slot[HEADER_SIZE..end])?;
            Ok(SlotState::Configured(config))
        }
    }
}

fn parse_header(header: &[u8; HEADER_SIZE]) -> Result<HeaderKind, ConfigError> {
    let mut magic = [0u8; 16];
    magic.copy_from_slice(&header[0..16]);

    if is_unpatched_magic(&magic) {
        return Ok(HeaderKind::Unpatched);
    }
    if magic != MAGIC_PATCHED {
        return Err(ConfigError::InvalidMagic);
    }

    let format_version = u32::from_le_bytes([header[16], header[17], header[18], header[19]]);
    if format_version != FORMAT_VERSION {
        return Err(ConfigError::UnsupportedVersion(format_version));
    }

    let flags = u32::from_le_bytes([header[20], header[21], header[22], header[23]]);
    let payload_len = u32::from_le_bytes([header[24], header[25], header[26], header[27]]) as usize;
    if payload_len > MAX_PAYLOAD_LEN {
        return Err(ConfigError::PayloadTooLarge(payload_len));
    }

    let mut payload_sha256 = [0u8; 32];
    payload_sha256.copy_from_slice(&header[28..60]);

    Ok(HeaderKind::Patched(ParsedHeader {
        flags,
        payload_len,
        payload_sha256,
    }))
}

fn verify_and_decode_payload(
    header: &ParsedHeader,
    payload: &[u8],
) -> Result<LauncherConfig, ConfigError> {
    if payload.len() != header.payload_len {
        return Err(ConfigError::TruncatedPayload);
    }
    if sha256(payload) != header.payload_sha256 {
        return Err(ConfigError::ChecksumMismatch);
    }
    decode_tlv_payload(header.flags, payload)
}

fn decode_tlv_payload(flags: u32, payload: &[u8]) -> Result<LauncherConfig, ConfigError> {
    let mut target: Option<String> = None;
    let mut args = Vec::new();
    let mut env_set = Vec::new();
    let mut env_unset = Vec::new();
    let mut path_prepend = Vec::new();
    let mut working_directory: Option<String> = None;

    let mut pos = 0usize;
    while pos < payload.len() {
        if payload.len() - pos < 5 {
            return Err(ConfigError::TruncatedTlv);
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
            return Err(ConfigError::TruncatedTlv);
        }
        let val = &payload[pos..pos + len];
        pos += len;

        match tag {
            TAG_TARGET => {
                if target.is_some() {
                    return Err(ConfigError::DuplicateTarget);
                }
                let s = std::str::from_utf8(val).map_err(|_| ConfigError::InvalidUtf8(tag))?;
                if s.is_empty() {
                    return Err(ConfigError::EmptyTarget);
                }
                target = Some(s.to_owned());
            }
            TAG_ARG => {
                let s = std::str::from_utf8(val).map_err(|_| ConfigError::InvalidUtf8(tag))?;
                args.push(s.to_owned());
            }
            TAG_ENV_SET => {
                if val.len() < 4 {
                    return Err(ConfigError::MalformedEnvSet);
                }
                let key_len = u32::from_le_bytes([val[0], val[1], val[2], val[3]]) as usize;
                if key_len == 0 || key_len > val.len() - 4 {
                    return Err(ConfigError::MalformedEnvSet);
                }
                let key = std::str::from_utf8(&val[4..4 + key_len])
                    .map_err(|_| ConfigError::InvalidUtf8(tag))?;
                let value = std::str::from_utf8(&val[4 + key_len..])
                    .map_err(|_| ConfigError::InvalidUtf8(tag))?;
                env_set.push((key.to_owned(), value.to_owned()));
            }
            TAG_ENV_UNSET => {
                let s = std::str::from_utf8(val).map_err(|_| ConfigError::InvalidUtf8(tag))?;
                env_unset.push(s.to_owned());
            }
            TAG_PATH_PREPEND => {
                let s = std::str::from_utf8(val).map_err(|_| ConfigError::InvalidUtf8(tag))?;
                path_prepend.push(s.to_owned());
            }
            TAG_WORKING_DIR => {
                if working_directory.is_some() {
                    return Err(ConfigError::DuplicateWorkingDirectory);
                }
                let s = std::str::from_utf8(val).map_err(|_| ConfigError::InvalidUtf8(tag))?;
                working_directory = Some(s.to_owned());
            }
            TAG_LAUNCHER_KEY | TAG_VIBE_HOME | TAG_SCOPE | TAG_ICON_HINT | 0x14..=0x1F => {
                // Metadata tags are ignored at execution time; unknown 0x10..=0x1F
                // tags are skipped cleanly for forward compatibility.
            }
            _ => return Err(ConfigError::UnknownTag(tag)),
        }
    }

    let target = target.ok_or(ConfigError::MissingTarget)?;
    Ok(LauncherConfig {
        flags,
        target,
        args,
        env_set,
        env_unset,
        path_prepend,
        working_directory,
    })
}

impl LauncherConfig {
    /// Expand `$exe_dir` tokens and apply `target_relative` / `cwd_relative` flags.
    pub fn resolve(&self, exe_dir: &Path) -> ResolvedConfig {
        let exe_dir_str = exe_dir.to_string_lossy();

        let expanded_target = expand_exe_dir(&self.target, &exe_dir_str);
        let mut target = PathBuf::from(&expanded_target);
        if (self.flags & FLAG_TARGET_RELATIVE) != 0 && target.is_relative() {
            target = exe_dir.join(target);
        }

        let args = self
            .args
            .iter()
            .map(|arg| expand_exe_dir(arg, &exe_dir_str))
            .collect();

        let env_set = self
            .env_set
            .iter()
            .map(|(k, v)| (k.clone(), expand_exe_dir(v, &exe_dir_str)))
            .collect();

        let path_prepend = self
            .path_prepend
            .iter()
            .map(|entry| PathBuf::from(expand_exe_dir(entry, &exe_dir_str)))
            .collect();

        let working_directory = self.working_directory.as_deref().map(|cwd| {
            let expanded = expand_exe_dir(cwd, &exe_dir_str);
            let mut cwd_path = PathBuf::from(&expanded);
            if (self.flags & FLAG_CWD_RELATIVE) != 0 && cwd_path.is_relative() {
                cwd_path = exe_dir.join(cwd_path);
            }
            cwd_path
        });

        ResolvedConfig {
            target,
            args,
            env_set,
            env_unset: self.env_unset.clone(),
            path_prepend,
            working_directory,
        }
    }
}

fn expand_exe_dir(input: &str, exe_dir: &str) -> String {
    input.replace("$exe_dir", exe_dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn push_tlv(buf: &mut Vec<u8>, tag: u8, bytes: &[u8]) {
        buf.push(tag);
        buf.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        buf.extend_from_slice(bytes);
    }

    fn push_env_set(buf: &mut Vec<u8>, key: &str, val: &str) {
        let mut entry = Vec::with_capacity(4 + key.len() + val.len());
        entry.extend_from_slice(&(key.len() as u32).to_le_bytes());
        entry.extend_from_slice(key.as_bytes());
        entry.extend_from_slice(val.as_bytes());
        push_tlv(buf, TAG_ENV_SET, &entry);
    }

    fn build_patched_slot(flags: u32, payload: &[u8]) -> Vec<u8> {
        let mut slot = vec![0u8; SLOT_SIZE];
        slot[0..16].copy_from_slice(&MAGIC_PATCHED);
        slot[16..20].copy_from_slice(&FORMAT_VERSION.to_le_bytes());
        slot[20..24].copy_from_slice(&flags.to_le_bytes());
        slot[24..28].copy_from_slice(&(payload.len() as u32).to_le_bytes());
        slot[28..60].copy_from_slice(&sha256(payload));
        slot[HEADER_SIZE..HEADER_SIZE + payload.len()].copy_from_slice(payload);
        slot
    }

    #[test]
    fn decode_tlv_round_trip_and_sha256_verify() {
        let mut payload = Vec::new();
        push_tlv(&mut payload, TAG_TARGET, b"/usr/local/bin/tool");
        push_tlv(&mut payload, TAG_ARG, b"--mode");
        push_tlv(&mut payload, TAG_ARG, b"fast");
        push_env_set(&mut payload, "VIBE_APP", "demo");
        push_env_set(&mut payload, "EMPTY_VAL", "");
        push_tlv(&mut payload, TAG_ENV_UNSET, b"OLD_VAR");
        push_tlv(&mut payload, TAG_PATH_PREPEND, b"/opt/vibe/bin");
        push_tlv(&mut payload, TAG_PATH_PREPEND, b"/opt/vibe/shims");
        push_tlv(&mut payload, TAG_WORKING_DIR, b"/var/tmp/work");
        push_tlv(&mut payload, TAG_LAUNCHER_KEY, b"demo-launcher");
        push_tlv(&mut payload, TAG_VIBE_HOME, b"/home/user/.vibe");
        push_tlv(&mut payload, TAG_SCOPE, b"user");
        push_tlv(&mut payload, TAG_ICON_HINT, b"demo.ico");
        // Unknown forward-compatible metadata tag in 0x10..=0x1F must be skipped.
        push_tlv(&mut payload, 0x1E, b"future-metadata");

        let slot = build_patched_slot(FLAG_GUI_SUBSYSTEM, &payload);
        let decoded = decode_slot(&slot).expect("valid slot must decode");
        assert_eq!(
            decoded,
            SlotState::Configured(LauncherConfig {
                flags: FLAG_GUI_SUBSYSTEM,
                target: "/usr/local/bin/tool".to_owned(),
                args: vec!["--mode".to_owned(), "fast".to_owned()],
                env_set: vec![
                    ("VIBE_APP".to_owned(), "demo".to_owned()),
                    ("EMPTY_VAL".to_owned(), String::new()),
                ],
                env_unset: vec!["OLD_VAR".to_owned()],
                path_prepend: vec!["/opt/vibe/bin".to_owned(), "/opt/vibe/shims".to_owned()],
                working_directory: Some("/var/tmp/work".to_owned()),
            })
        );
    }

    #[test]
    fn corrupt_sha256_is_rejected() {
        let mut payload = Vec::new();
        push_tlv(&mut payload, TAG_TARGET, b"/bin/true");
        let mut slot = build_patched_slot(0, &payload);

        // Flip a single bit in the payload after signing.
        slot[HEADER_SIZE + 5] ^= 0x01;
        assert_eq!(decode_slot(&slot), Err(ConfigError::ChecksumMismatch));

        // Flip a single bit in the header checksum itself.
        let mut slot2 = build_patched_slot(0, &payload);
        slot2[28] ^= 0x80;
        assert_eq!(decode_slot(&slot2), Err(ConfigError::ChecksumMismatch));
    }

    #[test]
    fn exe_dir_expansion_and_relative_target_work() {
        let exe_dir = Path::new("/opt/vibe/launchers");

        let cfg = LauncherConfig {
            flags: FLAG_TARGET_RELATIVE | FLAG_CWD_RELATIVE,
            target: "runtime/bin/app".to_owned(),
            args: vec![
                "--config".to_owned(),
                "$exe_dir/conf/app.toml".to_owned(),
                "$exe_dir:$exe_dir/extra".to_owned(),
            ],
            env_set: vec![
                ("APP_HOME".to_owned(), "$exe_dir/data".to_owned()),
                ("LITERAL".to_owned(), "value".to_owned()),
            ],
            env_unset: vec!["CLEAR_ME".to_owned()],
            path_prepend: vec!["$exe_dir/shims".to_owned(), "/usr/local/bin".to_owned()],
            working_directory: Some("work/sub".to_owned()),
        };

        let resolved = cfg.resolve(exe_dir);
        assert_eq!(
            resolved.target,
            exe_dir.join("runtime/bin/app"),
            "relative target with FLAG_TARGET_RELATIVE joins onto exe_dir"
        );
        assert_eq!(
            resolved.args,
            vec![
                "--config".to_owned(),
                "/opt/vibe/launchers/conf/app.toml".to_owned(),
                "/opt/vibe/launchers:/opt/vibe/launchers/extra".to_owned(),
            ]
        );
        assert_eq!(
            resolved.env_set,
            vec![
                ("APP_HOME".to_owned(), "/opt/vibe/launchers/data".to_owned()),
                ("LITERAL".to_owned(), "value".to_owned()),
            ]
        );
        assert_eq!(resolved.env_unset, vec!["CLEAR_ME".to_owned()]);
        assert_eq!(
            resolved.path_prepend,
            vec![
                PathBuf::from("/opt/vibe/launchers/shims"),
                PathBuf::from("/usr/local/bin"),
            ]
        );
        assert_eq!(
            resolved.working_directory,
            Some(exe_dir.join("work/sub")),
            "relative cwd with FLAG_CWD_RELATIVE joins onto exe_dir"
        );

        // `$exe_dir` inside target and working_directory expands even without relative flags.
        let cfg_token = LauncherConfig {
            flags: 0,
            target: "$exe_dir/bin/real".to_owned(),
            args: Vec::new(),
            env_set: Vec::new(),
            env_unset: Vec::new(),
            path_prepend: Vec::new(),
            working_directory: Some("$exe_dir/run".to_owned()),
        };
        let resolved_token = cfg_token.resolve(exe_dir);
        assert_eq!(
            resolved_token.target,
            PathBuf::from("/opt/vibe/launchers/bin/real")
        );
        assert_eq!(
            resolved_token.working_directory,
            Some(PathBuf::from("/opt/vibe/launchers/run"))
        );
    }

    #[test]
    fn embedded_slot_is_unpatched_and_file_backed_sentinel() {
        assert_eq!(load_embedded_slot(), Ok(SlotState::Unpatched));
        assert_eq!(&CONFIG_SLOT[..16], b"VIBE_EXERUN_TMPL");
        assert!(CONFIG_SLOT[16..].iter().all(|&b| b == 0));
    }
}
