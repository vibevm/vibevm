//! Bounded BEP-3 single-file metadata, validated before opening payload storage.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-087#WIRE-REDIRECT");
use super::{SpotTorrentError, runtime::SyncRuntime};
use librqbit::{CreateTorrentOptions, Magnet, create_torrent, torrent_from_bytes};
use std::path::Path;

pub const MAX_TORRENT_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_PAYLOAD_BYTES: u64 = 256 * 1024 * 1024;
pub const MAX_FILENAME_BYTES: usize = 240;

#[derive(Clone, Debug)]
pub struct CreatedTorrent {
    pub torrent_bytes: Vec<u8>,
    pub info_hash_hex: String,
    pub magnet_uri: String,
    pub total_bytes: u64,
    pub filename: String,
}
#[derive(Clone, Debug)]
pub struct TorrentMetaSummary {
    pub info_hash_hex: String,
    pub name: String,
    pub filename: String,
    pub total_bytes: u64,
    pub trackers: Vec<String>,
    pub magnet_uri: String,
}
fn invalid(message: &str) -> SpotTorrentError {
    SpotTorrentError::InvalidMetainfo(message.into())
}

pub(crate) fn validate_filename(name: &str) -> Result<(), SpotTorrentError> {
    if name.is_empty()
        || name.len() > MAX_FILENAME_BYTES
        || name == "."
        || name == ".."
        || name.starts_with('.')
        || name.ends_with(['.', ' '])
        || name.chars().any(|c| {
            c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
        })
    {
        return Err(invalid("unsafe single-file torrent name"));
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && matches!(stem.as_bytes()[3], b'1'..=b'9'))
    {
        return Err(invalid("reserved single-file torrent name"));
    }
    Ok(())
}

pub(crate) fn validate_trackers(
    trackers: &[String],
    loopback_only: bool,
) -> Result<(), SpotTorrentError> {
    if trackers.len() > 64 {
        return Err(invalid("too many torrent trackers"));
    }
    for tracker in trackers {
        if tracker.len() > 2048 {
            return Err(invalid("tracker URL too long"));
        }
        let url = reqwest::Url::parse(tracker).map_err(|_| invalid("invalid tracker URL"))?;
        if !matches!(url.scheme(), "http" | "https" | "udp")
            || url.host().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err(invalid("unsupported tracker URL"));
        }
        if loopback_only
            && !url
                .host_str()
                .and_then(|s| s.trim_matches(['[', ']']).parse::<std::net::IpAddr>().ok())
                .is_some_and(|ip| ip.is_loopback())
        {
            return Err(invalid(
                "non-loopback tracker forbidden by session override",
            ));
        }
    }
    Ok(())
}

pub fn inspect_torrent_bytes(bytes: &[u8]) -> Result<TorrentMetaSummary, SpotTorrentError> {
    if bytes.is_empty() || bytes.len() > MAX_TORRENT_BYTES {
        return Err(invalid("torrent metainfo exceeds size bound"));
    }
    let meta = torrent_from_bytes(bytes).map_err(|_| invalid("invalid BEP-3 metainfo"))?;
    let info = &meta.info.data;
    if info.files.is_some() || info.symlink_path.is_some() || info.attr.is_some() {
        return Err(invalid("only ordinary single-file torrents are supported"));
    }
    let total_bytes = info
        .length
        .ok_or_else(|| invalid("missing single-file length"))?;
    if total_bytes == 0 || total_bytes > MAX_PAYLOAD_BYTES {
        return Err(invalid("torrent payload exceeds size bound"));
    }
    let filename = info
        .name
        .as_ref()
        .and_then(|n| std::str::from_utf8(n.as_ref()).ok())
        .ok_or_else(|| invalid("missing UTF-8 torrent filename"))?
        .to_owned();
    validate_filename(&filename)?;
    if info.piece_length == 0 || u64::from(info.piece_length) > MAX_PAYLOAD_BYTES {
        return Err(invalid("invalid piece length"));
    }
    let expected_pieces = total_bytes.div_ceil(u64::from(info.piece_length));
    let pieces: &[u8] = info.pieces.as_ref();
    if pieces.len() as u64 != expected_pieces * 20 {
        return Err(invalid("piece hashes do not match payload length"));
    }
    let mut trackers = Vec::new();
    for t in meta.iter_announce() {
        let tracker = std::str::from_utf8(t.as_ref())
            .map_err(|_| invalid("invalid UTF-8 tracker"))?
            .to_owned();
        if !trackers.contains(&tracker) {
            trackers.push(tracker);
        }
    }
    validate_trackers(&trackers, false)?;
    let magnet_uri = Magnet::from_id20(meta.info_hash, trackers.clone(), None).to_string();
    Ok(TorrentMetaSummary {
        info_hash_hex: meta.info_hash.as_string(),
        name: filename.clone(),
        filename,
        total_bytes,
        trackers,
        magnet_uri,
    })
}

pub fn create_single_file_torrent(
    file_path: &Path,
    trackers: &[String],
    name: Option<&str>,
) -> Result<CreatedTorrent, SpotTorrentError> {
    let metadata = std::fs::symlink_metadata(file_path)?;
    if !metadata.is_file() || metadata.len() == 0 || metadata.len() > MAX_PAYLOAD_BYTES {
        return Err(invalid("torrent input must be a bounded regular file"));
    }
    let basename = file_path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| invalid("input filename must be UTF-8"))?;
    validate_filename(basename)?;
    validate_filename(name.unwrap_or(basename))?;
    validate_trackers(trackers, false)?;
    // Avoid librqbit 9.1's extra empty piece hash at exact piece boundaries.
    let piece_length = if metadata.len().is_multiple_of(256 * 1024) {
        256 * 1024 + 1
    } else {
        256 * 1024
    };
    let runtime = SyncRuntime::new()?;
    let torrent_bytes = runtime.run(|_| async {
        let created = create_torrent(
            file_path,
            CreateTorrentOptions {
                name,
                trackers: trackers.to_vec(),
                piece_length: Some(piece_length),
            },
            &librqbit::spawn_utils::BlockingSpawner::new(1),
        )
        .await
        .map_err(|e| SpotTorrentError::Engine(e.to_string()))?;
        Ok(created
            .as_bytes()
            .map_err(|e| SpotTorrentError::Engine(e.to_string()))?
            .to_vec())
    })?;
    let summary = inspect_torrent_bytes(&torrent_bytes)?;
    Ok(CreatedTorrent {
        torrent_bytes,
        info_hash_hex: summary.info_hash_hex,
        magnet_uri: summary.magnet_uri,
        total_bytes: summary.total_bytes,
        filename: summary.filename,
    })
}

#[cfg(test)]
#[path = "metainfo/tests.rs"]
mod tests;
