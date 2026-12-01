//! Source resolution never transfers Telegram access material to batch publication.
use std::{collections::BTreeSet, path::PathBuf};

use anyhow::{Result, bail, ensure};
use vibe_core::manifest::Manifest;

use super::{CopySource, wire};
use crate::spot::{
    cache_ops,
    wire::{SpotEntryKind, SpotMetaEntry, VerifiedPackageStage},
};

pub(super) struct Entry {
    pub group: String,
    pub name: String,
    pub version: String,
    pub content_sha256: String,
    pub description: Option<String>,
    path: Option<PathBuf>,
    remote: Option<SpotMetaEntry>,
}
impl Entry {
    pub fn coordinate(&self) -> String {
        format!("{}/{}@{}", self.group, self.name, self.version)
    }
}

pub(super) fn resolve(source: &CopySource<'_>, coordinates: &[String]) -> Result<Vec<Entry>> {
    let mut seen = BTreeSet::new();
    for coordinate in coordinates {
        ensure!(
            seen.insert(coordinate),
            "duplicate copy coordinate: {coordinate}"
        );
    }
    let available = match source {
        CopySource::Spot(client) => {
            let head = client.resolve_head_fresh(None)?;
            head.snapshot
                .entries
                .into_iter()
                .map(|e| Entry {
                    group: e.group.clone(),
                    name: e.name.clone(),
                    version: e.version.clone(),
                    content_sha256: e.content_sha256.clone(),
                    description: e.description.clone(),
                    path: None,
                    remote: Some(e),
                })
                .collect::<Vec<_>>()
        }
        CopySource::Directory { root, .. } => {
            let root = std::fs::canonicalize(root)?;
            ensure!(root.is_dir(), "source must be an existing directory");
            let mut found = Vec::new();
            for version in vibe_core::layout_registry::version_dirs(&root)? {
                let path = root.join(version.path());
                // No symlink escape, even when the layout scanner finds an alias.
                let canonical = std::fs::canonicalize(&path)?;
                ensure!(
                    canonical.starts_with(&root),
                    "local package escapes source root"
                );
                let manifest = Manifest::read(canonical.join("vibe.toml"))?;
                let package = manifest.require_package()?;
                ensure!(
                    package.group.to_string() == version.group.to_string()
                        && package.name == version.name
                        && package.version == version.version,
                    "local layout disagrees with package manifest"
                );
                let coordinate = format!("{}/{}@{}", package.group, package.name, package.version);
                if !coordinates.contains(&coordinate) {
                    continue;
                }
                found.push(Entry {
                    group: package.group.to_string(),
                    name: package.name.clone(),
                    version: package.version.to_string(),
                    content_sha256: wire::canonical_package_content_sha256(&canonical)?,
                    description: package.description.clone(),
                    path: Some(canonical),
                    remote: None,
                });
            }
            found
        }
    };
    coordinates
        .iter()
        .map(|coordinate| {
            let mut matches = available
                .iter()
                .filter(|entry| &entry.coordinate() == coordinate);
            let entry = matches
                .next()
                .ok_or_else(|| anyhow::anyhow!("source coordinate not found: {coordinate}"))?;
            ensure!(
                matches.next().is_none(),
                "ambiguous source coordinate: {coordinate}"
            );
            ensure!(
                entry
                    .remote
                    .as_ref()
                    .is_none_or(|e| e.kind == SpotEntryKind::Package),
                "redirect cannot be copied as a standalone package: {coordinate}"
            );
            Ok(Entry {
                group: entry.group.clone(),
                name: entry.name.clone(),
                version: entry.version.clone(),
                content_sha256: entry.content_sha256.clone(),
                description: entry.description.clone(),
                path: entry.path.clone(),
                remote: entry.remote.clone(),
            })
        })
        .collect()
}

pub(super) fn fetch(
    settings: &std::path::Path,
    source: &CopySource<'_>,
    entry: &Entry,
) -> Result<(VerifiedPackageStage, Option<Vec<u8>>)> {
    let archive = match source {
        CopySource::Directory { .. } => {
            let path = entry
                .path
                .as_deref()
                .ok_or_else(|| anyhow::anyhow!("missing local package path"))?;
            wire::pack_package_dir(path)?.0
        }
        CopySource::Spot(client) => {
            match cache_ops::read_cached_archive(settings, &entry.content_sha256)? {
                Some(bytes) => bytes,
                None => {
                    let package = client.fetch_package_default(
                        &entry.group,
                        &entry.name,
                        &entry.version,
                        None,
                    )?;
                    ensure!(
                        Some(&package.entry) == entry.remote.as_ref(),
                        "source META changed during copy"
                    );
                    package.archive_bytes
                }
            }
        }
    };
    let stage = wire::extract_verified_package(
        &archive,
        Some(&entry.group),
        Some(&entry.name),
        Some(&entry.version),
        Some(&entry.content_sha256),
    )?;
    // Publication's package-only pruning must not alter a verified source tree.
    let (_, published_digest) = wire::pack_for_publication(stage.root())?;
    ensure!(
        published_digest == entry.content_sha256,
        "source contains non-publishable files; exact content cannot be preserved"
    );
    let cover = match source {
        CopySource::Spot(client) => {
            if let Some(bytes) = cache_ops::read_cached_cover(settings, &entry.content_sha256)? {
                Some(bytes)
            } else if let Some(remote) = &entry.remote {
                if let Some(preview) =
                    client.load_package_cover_preview(remote, true, 4096, 4096)?
                {
                    let image =
                        image::RgbaImage::from_raw(preview.width, preview.height, preview.pixels)
                            .ok_or_else(|| anyhow::anyhow!("invalid source cover dimensions"))?;
                    let mut png = std::io::Cursor::new(Vec::new());
                    image::DynamicImage::ImageRgba8(image)
                        .write_to(&mut png, image::ImageFormat::Png)?;
                    Some(png.into_inner())
                } else {
                    None
                }
            } else {
                None
            }
        }
        CopySource::Directory { .. } => None,
    };
    Ok((stage, cover))
}

pub(super) fn check_source(source: &CopySource<'_>, entries: &[Entry]) -> Result<()> {
    if let CopySource::Spot(client) = source {
        let head = client.resolve_head_fresh(None)?;
        for entry in entries {
            if !head
                .snapshot
                .entries
                .iter()
                .any(|e| Some(e) == entry.remote.as_ref())
            {
                bail!("source META selection changed during copy; review again");
            }
        }
    }
    Ok(())
}
