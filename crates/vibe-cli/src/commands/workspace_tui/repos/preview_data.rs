//! Image lookup for the background preview worker. Never called by the renderer.
use super::data::{PackageRow, RepoEntry, RepoKind};
use anyhow::{Result, ensure};
use std::{
    fs,
    path::{Component, Path},
};
use vibe_core::{Group, manifest::Manifest};
use vibe_registry::spot::{
    catalog::SpotCatalogClient,
    wire::{PreviewRgba, SpotMetaEntry, decode_preview_file},
};
const W: u32 = 240;
const H: u32 = 180;
pub(super) fn package(
    repo: &RepoEntry,
    row: &PackageRow,
    offline: bool,
    allow_network: bool,
) -> Result<Option<PreviewRgba>> {
    match repo.kind {
        RepoKind::SpotRaw | RepoKind::SpotPlain | RepoKind::SpotEncrypted => {
            spot(repo, row, offline, allow_network)
        }
        RepoKind::Provider => Ok(None),
        _ => local(repo, row),
    }
}
fn matches(entry: &SpotMetaEntry, row: &PackageRow) -> bool {
    entry.group == row.group
        && entry.name == row.name
        && entry.version == row.version
        && row.content_sha256.as_deref() == Some(&entry.content_sha256)
}
fn spot(
    repo: &RepoEntry,
    row: &PackageRow,
    offline: bool,
    allow_network: bool,
) -> Result<Option<PreviewRgba>> {
    use crate::commands::{tg, tg_spot::info};
    let reg = repo
        .registry
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("missing repository"))?;
    let settings = crate::commands::secrets::admitted_settings()?;
    if let Some((account, peer, entry)) =
        info::cached_preview_entry(&settings, reg, |e| matches(e, row))?
        && let Some(img) = vibe_registry::spot::catalog::cached_package_cover_preview(
            tg::account_manager(&settings).layout(),
            &account,
            &peer,
            &entry,
            W,
            H,
        )?
    {
        return Ok(Some(img));
    }
    if !allow_network || offline || !repo.enabled {
        return Ok(None);
    }
    ensure!(
        super::data::contact_allowed(repo, reg)?,
        "repository excluded by policy"
    );
    let t = tg::open_spot_transport(&settings, false)?;
    let c = SpotCatalogClient::open(reg, &settings, t, false, None)?;
    let head = c.resolve_head(None)?;
    let Some(entry) = head.snapshot.entries.iter().find(|e| matches(e, row)) else {
        return Ok(None);
    };
    c.load_package_cover_preview(entry, true, W, H)
        .map_err(Into::into)
}
fn local(repo: &RepoEntry, row: &PackageRow) -> Result<Option<PreviewRgba>> {
    let group = Group::parse(&row.group)?;
    let version = row.version.parse::<semver::Version>()?;
    ensure!(
        matches!(
            Path::new(&row.name)
                .components()
                .collect::<Vec<_>>()
                .as_slice(),
            [Component::Normal(_)]
        ) && !row.name.contains(['/', '\\']),
        "invalid package name"
    );
    let (base, dir) = match repo.kind {
        RepoKind::Local | RepoKind::Embedded => {
            let base = match &repo.registry {
                Some(reg) => repo.root.join(vibe_registry::localdir_path(&reg.url)?),
                None => repo.root.clone(),
            };
            let dir = base
                .join(group.as_str())
                .join(&row.name)
                .join(format!("v{version}"));
            (base, dir)
        }
        RepoKind::Git => {
            let slot =
                vibe_workspace::vibedeps::slot_abs_path(&repo.root, &group, &row.name, &version);
            if slot.is_dir() {
                (repo.root.clone(), slot)
            } else {
                let Some(dir) = vibe_registry::store::lookup(&group, &row.name, &version) else {
                    return Ok(None);
                };
                (vibe_registry::store::store_root()?, dir)
            }
        }
        _ => return Ok(None),
    };
    if !dir.is_dir() {
        return Ok(None);
    }
    let base = base.canonicalize()?;
    let dir = dir.canonicalize()?;
    ensure!(dir.starts_with(base), "package path escapes registry");
    let mut candidates = Vec::new();
    let manifest_path = dir.join(Manifest::FILENAME);
    if fs::symlink_metadata(&manifest_path).is_ok_and(|m| m.is_file() && m.len() <= 1024 * 1024)
        && let Ok(m) = Manifest::read(&manifest_path)
        && let Some(icon) = m.application.and_then(|app| app.icon)
    {
        for (_, p) in icon.files() {
            if Path::new(p)
                .extension()
                .and_then(|s| s.to_str())
                .is_some_and(|s| {
                    matches!(
                        s.to_ascii_lowercase().as_str(),
                        "png" | "jpg" | "jpeg" | "bmp" | "tif" | "tiff"
                    )
                })
            {
                candidates.push(p.to_owned());
            }
        }
    }
    candidates.push("cover.png".into());
    for candidate in candidates {
        let rel = Path::new(&candidate);
        if !rel
            .components()
            .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
        {
            continue;
        }
        let Ok(path) = dir.join(rel).canonicalize() else {
            continue;
        };
        if path.starts_with(&dir) && path.is_file() {
            return Ok(Some(decode_preview_file(&path, W, H)?));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture(root: &Path) -> (RepoEntry, PackageRow) {
        (
            RepoEntry {
                name: "catalog".into(),
                kind: RepoKind::Embedded,
                enabled: true,
                channel_or_source: String::new(),
                account: None,
                account_id: None,
                depth: None,
                repo_id: None,
                peer_id: None,
                source_scope: "project".into(),
                registry: None,
                root: root.into(),
            },
            PackageRow {
                group: "org.demo".into(),
                name: "demo".into(),
                version: "1.0.0".into(),
                kind: "flow".into(),
                description: String::new(),
                post_msg_id: None,
                content_sha256: None,
                repo: "catalog".into(),
            },
        )
    }
    #[test]
    fn local_cover_reads_only_selected_package() {
        use base64::Engine as _;
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("org.demo/demo/v1.0.0");
        fs::create_dir_all(&dir).unwrap();
        let (repo, row) = fixture(tmp.path());
        assert!(package(&repo, &row, true, false).unwrap().is_none());
        let png=base64::engine::general_purpose::STANDARD.decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGP4z8AAAAMBAQDJ/pLvAAAAAElFTkSuQmCC").unwrap();
        fs::write(dir.join("cover.png"), png).unwrap();
        let img = package(&repo, &row, true, false).unwrap().unwrap();
        assert_eq!((img.format, img.orig_width, img.orig_height), ("PNG", 1, 1));
    }
    #[cfg(unix)]
    #[test]
    fn cover_symlink_outside_package_is_ignored() {
        use std::os::unix::fs::symlink;
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("org.demo/demo/v1.0.0");
        fs::create_dir_all(&dir).unwrap();
        let outside = tmp.path().join("other.bin");
        fs::write(&outside, b"not an image").unwrap();
        symlink(outside, dir.join("cover.png")).unwrap();
        let (repo, row) = fixture(tmp.path());
        assert!(package(&repo, &row, true, false).unwrap().is_none());
    }
}
