//! Local torrent snapshots are loaded on the background metadata lane only.
use anyhow::Result;
use std::path::Path;
use vibe_registry::spot::torrent::config::{TorrentCatalogEntry, TorrentSettings};

#[derive(Clone, Debug, Default)]
pub(super) struct TorrentSnapshot {
    pub settings: TorrentSettings,
    pub entries: Vec<TorrentCatalogEntry>,
    pub seeder_running: bool,
    pub seeder_pid: Option<u32>,
    pub seeder_listen_addr: Option<String>,
    pub total_bytes: u64,
}

pub(super) fn load(settings: &Path) -> Result<TorrentSnapshot> {
    let snapshot = crate::commands::torrent::snapshot::load_snapshot(settings)?;
    Ok(TorrentSnapshot {
        settings: snapshot.settings,
        entries: snapshot.entries,
        seeder_running: snapshot.seeder.running,
        seeder_pid: snapshot.seeder.pid,
        seeder_listen_addr: snapshot.seeder.listen_addr,
        total_bytes: snapshot.total_bytes,
    })
}

/// Torrent names and coordinates are not credentials; strip terminal controls.
pub(super) fn text(value: &str) -> String {
    value
        .chars()
        .filter(|c| !c.is_control())
        .take(512)
        .collect()
}
