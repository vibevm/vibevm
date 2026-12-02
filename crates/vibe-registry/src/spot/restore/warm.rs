//! Mirroring uses the authenticated catalog, not raw unauthenticated downloads.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-088#TG-CACHE");
use super::{RestoreError, SpotCatalogClient, SpotEntryKind, cache_ops, err, wire};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WarmReport {
    pub repo_id: String,
    pub repo_alias: String,
    pub meta_generation: u64,
    pub cached_packages: usize,
    pub cached_covers: usize,
}

/// Save an account-independent, secret-free mirror only after every live package
/// has passed canonical-tree verification. Catalog downloads separately verify
/// the remote document digest/authentication before decoding the archive.
pub fn warm_spot_cache(
    settings: &Path,
    client: &SpotCatalogClient,
) -> Result<WarmReport, RestoreError> {
    if client.offline {
        return Err(err("warming requires an online repository"));
    }
    let head = client.resolve_head_fresh(None).map_err(err)?;
    let mut entries = Vec::new();
    let mut cached_covers = 0;
    for entry in &head.snapshot.entries {
        if entry.kind != SpotEntryKind::Package {
            return Err(err(
                "redirect entries cannot be mirrored as standalone packages",
            ));
        }
        let package = client
            .fetch_package_default(&entry.group, &entry.name, &entry.version, None)
            .map_err(err)?;
        if package.entry != *entry {
            return Err(err(
                "repository META changed while warming; retry the snapshot",
            ));
        }
        wire::extract_verified_package(
            &package.archive_bytes,
            Some(&entry.group),
            Some(&entry.name),
            Some(&entry.version),
            Some(&entry.content_sha256),
        )
        .map_err(err)?;
        cache_ops::store_cached_archive(settings, &entry.content_sha256, &package.archive_bytes)
            .map_err(err)?;
        if let Some(preview) = client
            .load_package_cover_preview(entry, true, 4096, 4096)
            .map_err(err)?
        {
            let image = image::RgbaImage::from_raw(preview.width, preview.height, preview.pixels)
                .ok_or_else(|| err("invalid cached cover dimensions"))?;
            let mut png = std::io::Cursor::new(Vec::new());
            image::DynamicImage::ImageRgba8(image)
                .write_to(&mut png, image::ImageFormat::Png)
                .map_err(err)?;
            cache_ops::store_cached_cover(settings, &entry.content_sha256, png.get_ref())
                .map_err(err)?;
            cached_covers += 1;
        }
        entries.push(cache_ops::MirrorEntry {
            group: entry.group.clone(),
            name: entry.name.clone(),
            version: entry.version.clone(),
            content_sha256: entry.content_sha256.clone(),
            description: entry.description.clone(),
        });
    }
    let final_head = client.resolve_head_fresh(None).map_err(err)?;
    if final_head.doc_sha256 != head.doc_sha256 || final_head.snapshot != head.snapshot {
        return Err(err(
            "repository META changed while warming; retry the snapshot",
        ));
    }
    cache_ops::store_mirror_snapshot(
        settings,
        &cache_ops::MirrorSnapshot {
            repo_id: client.repo_id.clone(),
            generation: head.snapshot.generation,
            account_id: client.account.account_id.clone(),
            repo_alias: Some(client.registry_name.clone()),
            entries,
        },
    )
    .map_err(err)?;
    Ok(WarmReport {
        repo_id: client.repo_id.clone(),
        repo_alias: client.registry_name.clone(),
        meta_generation: head.snapshot.generation,
        cached_packages: head.snapshot.entries.len(),
        cached_covers,
    })
}
