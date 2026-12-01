//! Bounded, passive local snapshots shared with Network; no network or mkdir.
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::Path;
use vibe_registry::spot::torrent::config::{TorrentCatalogEntry, TorrentSettings};
use vibe_safefs::Project;

#[derive(Debug, Clone, Default, Serialize)]
pub(crate) struct TorrentSnapshot {
    pub settings: TorrentSettings,
    pub entries: Vec<TorrentCatalogEntry>,
    pub seeder: SeederStatus,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub(crate) struct SeederStatus {
    pub running: bool,
    pub stale: bool,
    pub pid: Option<u32>,
    pub listen_addr: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct SeederRecord {
    pub pid: u32,
    pub listen_addr: Option<String>,
    pub seeded_count: usize,
    pub info_hashes: Vec<String>,
    #[serde(default)]
    pub process_identity: Option<String>,
}

pub(crate) fn load_snapshot(settings: &Path) -> Result<TorrentSnapshot> {
    let project = match Project::open(settings) {
        Ok(project) => project,
        Err(error)
            if error.chain().any(|e| {
                e.downcast_ref::<std::io::Error>()
                    .is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound)
            }) =>
        {
            return Ok(TorrentSnapshot::default());
        }
        Err(error) => return Err(error),
    };
    let Some(directory) = project.dir_if_present(&["torrent"])? else {
        return Ok(TorrentSnapshot::default());
    };
    let settings_value = project
        .read_file_bounded_in(&directory, "settings.toml", 64 * 1024)?
        .map(|bytes| -> Result<TorrentSettings> {
            Ok(toml::from_str(std::str::from_utf8(&bytes)?)?)
        })
        .transpose()?
        .unwrap_or_default();
    let entries: Vec<TorrentCatalogEntry> = project
        .read_file_bounded_in(&directory, "catalog.json", 8 * 1024 * 1024)?
        .map(|bytes| serde_json::from_slice(&bytes))
        .transpose()?
        .unwrap_or_default();
    let mut hashes = std::collections::HashSet::new();
    for entry in &entries {
        vibe_registry::spot::torrent::config::validate_info_hash(&entry.info_hash)?;
        vibe_safefs::ensure_safe_component(&entry.payload_filename)?;
        anyhow::ensure!(
            entry.payload_dir == directory.path().join("seeds").join(&entry.info_hash)
                && entry.torrent_file_path
                    == directory
                        .path()
                        .join("metainfo")
                        .join(format!("{}.torrent", entry.info_hash)),
            "catalog path escapes torrent store"
        );
        anyhow::ensure!(
            hashes.insert(&entry.info_hash),
            "duplicate torrent catalog entry"
        );
    }
    let total_bytes = entries
        .iter()
        .fold(0u64, |sum, e| sum.saturating_add(e.total_bytes));
    let seeder = match project.read_file_bounded_in(&directory, "seeder.json", 1024 * 1024)? {
        None => SeederStatus::default(),
        Some(bytes) => match serde_json::from_slice::<SeederRecord>(&bytes) {
            Ok(record) => {
                let identity = process_identity(record.pid);
                let running = identity.is_some()
                    && record
                        .process_identity
                        .as_ref()
                        .is_none_or(|expected| identity.as_ref() == Some(expected));
                SeederStatus {
                    running,
                    stale: !running,
                    pid: Some(record.pid),
                    listen_addr: record.listen_addr,
                }
            }
            Err(_) => SeederStatus {
                stale: true,
                ..Default::default()
            },
        },
    };
    Ok(TorrentSnapshot {
        settings: settings_value,
        entries,
        seeder,
        total_bytes,
    })
}

/// The kernel's start time distinguishes PID reuse; zombies are not live seeders.
#[cfg(target_os = "linux")]
pub(super) fn process_identity(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let fields = stat
        .rsplit_once(") ")?
        .1
        .split_whitespace()
        .collect::<Vec<_>>();
    if matches!(fields.first().copied(), Some("Z" | "X")) {
        return None;
    }
    Some(fields.get(19)?.to_string())
}

#[cfg(all(unix, not(target_os = "linux")))]
pub(super) fn process_identity(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    let output = std::process::Command::new("/bin/ps")
        .args(["-p", &pid.to_string(), "-o", "stat=,lstart="])
        .output()
        .ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    let text = text.trim();
    if !output.status.success() || text.is_empty() || text.starts_with('Z') {
        return None;
    }
    let (_, started) = text.split_once(char::is_whitespace)?;
    Some(started.trim().to_owned())
}

#[cfg(windows)]
pub(super) fn process_identity(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    let output = std::process::Command::new("tasklist.exe")
        .args(["/FI", &format!("PID eq {pid}"), "/FO", "CSV", "/NH"])
        .output()
        .ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    let found = text.lines().any(|line| {
        line.split(',')
            .nth(1)
            .is_some_and(|field| field.trim_matches('"') == pid.to_string())
    });
    (output.status.success() && found).then(|| pid.to_string())
}

#[cfg(not(any(unix, windows)))]
pub(super) fn process_identity(_pid: u32) -> Option<String> {
    None
}
