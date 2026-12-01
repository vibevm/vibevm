//! Shared Spot torrent target resolution and publication summaries.
use std::path::Path;

use anyhow::{Result, bail};
use vibe_core::manifest::RegistrySection;
use vibe_registry::spot::{
    publish::{PublishOutcome, TorrentPublishTarget},
    torrent::config::TorrentStore,
};

use crate::commands::{tg_i18n::tr, torrent_output};

pub(crate) fn publish_target(
    settings: &Path,
    reg: &RegistrySection,
    tracker: Option<&str>,
) -> Result<Option<TorrentPublishTarget>> {
    let mut target = TorrentPublishTarget::from_endpoint(
        settings,
        &reg.name,
        reg.spot.as_ref().and_then(|s| s.data.as_ref()),
    )?;
    if let Some(tracker) = tracker {
        torrent_output::validate_tracker(tracker)?;
        let Some(target) = target.as_mut() else {
            bail!("--tracker requires a torrent repository");
        };
        if !target.trackers.iter().any(|url| url == tracker) {
            target.trackers.push(tracker.to_owned());
        }
    }
    Ok(target)
}

pub(crate) struct Publication {
    info_hash: String,
    magnet_uri: String,
}

/// The publisher durably registers the exact seed before committing the catalog.
pub(crate) fn publication(
    settings: &Path,
    target: Option<&TorrentPublishTarget>,
    repo_id: &str,
    outcome: &PublishOutcome,
) -> Result<Option<Publication>> {
    if target.is_none() {
        return Ok(None);
    }
    let coordinate = format!("{}/{}@{}", outcome.group, outcome.name, outcome.version);
    let filename = format!("{}.vbsp", outcome.pub_id);
    let store = TorrentStore::open(settings)?;
    let entry = store.list_entries()?.into_iter().find(|entry| {
        entry.repo_id.as_deref() == Some(repo_id)
            && entry.package_coord.as_deref() == Some(coordinate.as_str())
            && entry.content_sha256.as_deref() == Some(outcome.content_sha256.as_str())
            && (!entry.encrypted || entry.payload_filename == filename)
    });
    Ok(entry.map(|entry| Publication {
        info_hash: entry.info_hash,
        magnet_uri: torrent_output::safe_magnet(&entry.magnet_uri),
    }))
}

pub(crate) fn json_fields(report: &mut serde_json::Value, torrent: Option<&Publication>) {
    if let Some(torrent) = torrent {
        report["info_hash"] = torrent.info_hash.clone().into();
        report["magnet_uri"] = torrent.magnet_uri.clone().into();
    }
}

pub(crate) fn human_fields(fields: &mut Vec<(&str, String)>, torrent: Option<&Publication>) {
    if let Some(torrent) = torrent {
        fields.push((tr("Info hash", "Хеш торрента"), torrent.info_hash.clone()));
        fields.push((
            tr("Magnet URI", "Magnet-ссылка"),
            torrent.magnet_uri.clone(),
        ));
    }
}
