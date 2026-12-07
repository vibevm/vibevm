//! Who owns a file at a PATH proxy's name in the shared `opt/bin`
//! (PROP-059 `#proxy`, the rules of PROP-019 §2.4 shim ownership).
//!
//! `<settings>/opt/bin` is the shim directory by default, and with
//! `[self] install_root` it is a directory the operator already keeps their
//! own tools in. `vibe app` therefore never overwrites or deletes a file it
//! did not write:
//!
//! * **Recorded** — `applications/proxies.toml` names the file with the
//!   digest it still has, or its bytes are exactly the proxy image being
//!   written: vibe wrote it. Only this tier may be deleted.
//! * **Recognised** — no record, but the content is a vibe-app-proxy image
//!   (it carries the proxy's protocol name) or an unrecorded managed proxy
//!   script: an older vibe's proxy. It may be rewritten, never deleted.
//! * **Foreign** — anything else: a write refuses before any file changes,
//!   and a removal leaves it in place.
//!
//! Schema 2 adds optional `format = "binary" | "script"` and `command` fields
//! on `[[proxy]]` entries while remaining backward-compatible with schema 1:
//! schema 1 is written whenever every proxy is binary, and schema 2 is written
//! as soon as any proxy uses `format = "script"`.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#proxy");

use specmark::spec;
use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use vibe_exe_runner_kit::LauncherMode;

use crate::error::AppError;
use crate::settings::{SettingsRoot, io};

pub(crate) const INVENTORY_SCHEMA_V1: u32 = 1;
pub(crate) const INVENTORY_SCHEMA_V2: u32 = 2;
/// A record per proxy name: far below this.
const INVENTORY_MAX_BYTES: u64 = 256 * 1024;
/// Every vibe-app-proxy image answers `--supports-index` with this protocol
/// family, so the name is in its bytes.
const PROXY_SIGNATURE: &[u8] = b"vibe-user-applications/";
/// A proxy image is a native executable of a few megabytes; the read that
/// classifies a file stops well above that.
const PROXY_MAX_BYTES: u64 = 256 * 1024 * 1024;

/// How far `vibe app` may go with the file at one proxy name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ownership {
    Absent,
    Recorded,
    Recognised,
    Foreign,
}

impl Ownership {
    pub(crate) fn writable(self) -> bool {
        !matches!(self, Ownership::Foreign)
    }
    pub(crate) fn removable(self) -> bool {
        matches!(self, Ownership::Recorded)
    }
}

fn is_binary(format: &LauncherMode) -> bool {
    *format == LauncherMode::Binary
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Record {
    pub(crate) name: String,
    pub(crate) sha256: String,
    #[serde(default, skip_serializing_if = "is_binary")]
    pub(crate) format: LauncherMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) command: Option<String>,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
struct File {
    schema: u32,
    #[serde(default, rename = "proxy")]
    proxies: Vec<Record>,
}

/// What `vibe app` wrote into `opt/bin`, by file name.
pub(crate) struct Inventory {
    path: PathBuf,
    records: BTreeMap<String, Record>,
}

/// `<home>/applications/proxies.toml`, in vibe's own directory, never in
/// the shared `opt/bin`.
pub(crate) fn inventory_path(settings: &SettingsRoot) -> PathBuf {
    settings.applications_dir().join("proxies.toml")
}

impl Inventory {
    /// Read the inventory; a missing or damaged one records nothing, so
    /// its proxies are recognised by content alone — enough to rewrite one,
    /// never to delete one.
    pub(crate) fn load(settings: &SettingsRoot) -> Result<Self, AppError> {
        let path = inventory_path(settings);
        let records = match read_bounded(&path, INVENTORY_MAX_BYTES) {
            Ok(Some(bytes)) => String::from_utf8(bytes)
                .ok()
                .and_then(|text| toml::from_str::<File>(&text).ok())
                .filter(|file| {
                    file.schema == INVENTORY_SCHEMA_V1 || file.schema == INVENTORY_SCHEMA_V2
                })
                .map(|file| {
                    file.proxies
                        .into_iter()
                        .map(|record| (record.name.clone(), record))
                        .collect()
                })
                .unwrap_or_default(),
            Ok(None) => BTreeMap::new(),
            Err(source) => return Err(io("reading the proxy inventory", &path, source).into()),
        };
        Ok(Self { path, records })
    }

    /// Classify the file at `path`, written as `name`; `image` is the proxy
    /// image this operation writes, when it has one.
    pub(crate) fn classify(&self, name: &str, path: &Path, image: Option<&[u8]>) -> Ownership {
        let bytes = match read_bounded(path, PROXY_MAX_BYTES) {
            Ok(None) => return Ownership::Absent,
            Ok(Some(bytes)) => bytes,
            // A directory, a link, a device or an unreadable file is not a
            // proxy vibe wrote.
            Err(_) => return Ownership::Foreign,
        };
        if image.is_some_and(|image| image == bytes.as_slice())
            || self
                .records
                .get(name)
                .is_some_and(|recorded| recorded.sha256 == digest(&bytes))
        {
            return Ownership::Recorded;
        }
        if bytes
            .windows(PROXY_SIGNATURE.len())
            .any(|window| window == PROXY_SIGNATURE)
        {
            return Ownership::Recognised;
        }
        if !self.records.contains_key(name)
            && super::script_proxy::is_recognised_proxy_script(&bytes)
        {
            Ownership::Recognised
        } else {
            Ownership::Foreign
        }
    }

    pub(crate) fn entry(&self, file_name: &str) -> Option<&Record> {
        self.records.get(file_name)
    }

    pub(crate) fn entry_for_command(&self, command: &str, windows: bool) -> Option<&Record> {
        if let Some(entry) = self
            .records
            .values()
            .find(|record| record.command.as_deref() == Some(command))
        {
            return Some(entry);
        }
        let script_name =
            super::script_proxy::proxy_file_name_for_mode(command, LauncherMode::Script, windows);
        if let Some(entry) = self.records.get(&script_name) {
            return Some(entry);
        }
        let binary_name =
            super::script_proxy::proxy_file_name_for_mode(command, LauncherMode::Binary, windows);
        self.records.get(&binary_name)
    }

    pub(crate) fn format_for_command(&self, command: &str) -> LauncherMode {
        self.entry_for_command(command, cfg!(windows))
            .map(|record| record.format)
            .unwrap_or(LauncherMode::Binary)
    }

    pub(crate) fn is_script_command(&self, command: &str) -> bool {
        self.format_for_command(command) == LauncherMode::Script
    }

    pub(crate) fn is_script_file(&self, file_name: &str) -> bool {
        self.records
            .get(file_name)
            .is_some_and(|record| record.format == LauncherMode::Script)
    }

    pub(crate) fn recorded_commands(&self, windows: bool) -> Vec<String> {
        self.records
            .values()
            .map(|record| {
                record.command.clone().unwrap_or_else(|| {
                    super::script_proxy::command_from_proxy_file_name(&record.name, windows)
                })
            })
            .collect()
    }

    pub(crate) fn record(&mut self, name: &str, bytes: &[u8]) {
        self.records.insert(
            name.to_owned(),
            Record {
                name: name.to_owned(),
                sha256: digest(bytes),
                format: LauncherMode::Binary,
                command: None,
            },
        );
    }

    pub(crate) fn record_entry(
        &mut self,
        name: &str,
        command: Option<&str>,
        format: LauncherMode,
        bytes: &[u8],
    ) {
        self.records.insert(
            name.to_owned(),
            Record {
                name: name.to_owned(),
                sha256: digest(bytes),
                format,
                command: command.map(str::to_owned),
            },
        );
    }

    pub(crate) fn forget(&mut self, name: &str) {
        self.records.remove(name);
    }

    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#proxy")]
    pub(crate) fn save(&self) -> Result<(), AppError> {
        let schema = if self
            .records
            .values()
            .any(|record| record.format == LauncherMode::Script)
        {
            INVENTORY_SCHEMA_V2
        } else {
            INVENTORY_SCHEMA_V1
        };
        let file = File {
            schema,
            proxies: self.records.values().cloned().collect(),
        };
        let text = toml::to_string(&file).map_err(|error| {
            io(
                "serialising the proxy inventory",
                &self.path,
                std::io::Error::other(error),
            )
        })?;
        crate::settings::write_atomic(&self.path, text.as_bytes())?;
        Ok(())
    }
}

pub(crate) fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/// A regular file's bytes, refusing links, directories and anything over
/// `maximum`; `None` when nothing is there.
pub(crate) fn read_bounded(path: &Path, maximum: u64) -> std::io::Result<Option<Vec<u8>>> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    if !metadata.is_file() || metadata.len() > maximum {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("`{}` is not a bounded regular file", path.display()),
        ));
    }
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    fs::File::open(path)?
        .take(maximum + 1)
        .read_to_end(&mut bytes)?;
    Ok(Some(bytes))
}
