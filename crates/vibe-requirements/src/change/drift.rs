specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-ORIGIN-CAPTURE");

use super::SavedChangeError;
use std::{collections::BTreeMap, path::Path};
use vibe_core::{
    PackageRef, machine_json_path,
    manifest::{Lockfile, change::ChangeManifest},
};
use vibe_safefs::Project;
use vibe_spec::{FileResolver, SelectedPackage, SelfCoordinate, SpecAddress};
use vibe_workspace::{SelectedWorkspace, vibedeps};

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum CaptureStatus {
    Matched,
    Stale,
    Missing,
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ChangeCaptureRow {
    pub declared: String,
    pub actual: Option<String>,
    pub status: CaptureStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ChangeCitationRow {
    pub address: String,
    pub declared: String,
    pub actual: Option<String>,
    pub status: CaptureStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ChangeOriginRow {
    pub package: String,
    pub locked_version: Option<String>,
    pub manifest: ChangeCaptureRow,
    pub documents: Vec<ChangeCitationRow>,
}

fn capture(
    project: &Project,
    ws_root: &Path,
    file: &Path,
    declared: &str,
) -> (Option<String>, CaptureStatus) {
    let Ok(relative) = file.strip_prefix(ws_root) else {
        return (None, CaptureStatus::Missing);
    };
    let Ok(Some(bytes)) = project.read_source_bytes(&machine_json_path(relative)) else {
        return (None, CaptureStatus::Missing);
    };
    let actual = format!("sha256:{}", vibedeps::sha256_bytes(&bytes));
    let status = if actual == declared {
        CaptureStatus::Matched
    } else {
        CaptureStatus::Stale
    };
    (Some(actual), status)
}

pub(crate) fn origin_rows(
    selected: &SelectedWorkspace,
    manifest: &ChangeManifest,
) -> Result<Vec<ChangeOriginRow>, SavedChangeError> {
    if manifest.origins().is_empty() {
        return Ok(Vec::new());
    }
    let root = &selected.workspace.root;
    let lock_error = || SavedChangeError::Unavailable("project lock");
    let project = Project::open(root).map_err(|_| lock_error())?;
    let lock = match project
        .read_source_bytes("vibe.lock")
        .map_err(|_| lock_error())?
    {
        Some(bytes) => {
            let text = std::str::from_utf8(&bytes).map_err(|_| lock_error())?;
            Some(Lockfile::parse_str(text).map_err(|_| lock_error())?)
        }
        None => None,
    };
    let coord = manifest.coordinate();
    let self_coord = match coord.split_once('/') {
        Some((group, name)) => SelfCoordinate::new(Some(group.into()), name.into()),
        None => SelfCoordinate::new(None, coord.to_string()),
    };
    let mut origins = Vec::new();
    for origin in manifest.origins() {
        let locked = lock.as_ref().and_then(|lock| {
            let pin = PackageRef::parse(&origin.package).ok()?;
            lock.find(pin.group.as_ref()?, pin.name.as_str())
        });
        let mut row = ChangeOriginRow {
            package: origin.package.clone(),
            locked_version: locked.map(|row| row.version.to_string()),
            manifest: ChangeCaptureRow {
                declared: origin.manifest_sha256.clone(),
                actual: None,
                status: CaptureStatus::Unavailable,
            },
            documents: origin
                .documents
                .iter()
                .map(|doc| ChangeCitationRow {
                    address: doc.address.clone(),
                    declared: doc.sha256.clone(),
                    actual: None,
                    status: CaptureStatus::Unavailable,
                })
                .collect(),
        };
        if let Some(locked) = locked {
            let slot = if locked.materialization.is_in_place() {
                vibedeps::in_place_slot_abs_path(root, &locked.group, locked.name.as_str())
            } else {
                vibedeps::slot_abs_path(root, &locked.group, locked.name.as_str(), &locked.version)
            };
            (row.manifest.actual, row.manifest.status) = capture(
                &project,
                root,
                &slot.join("vibe.toml"),
                &row.manifest.declared,
            );
            let packages = BTreeMap::from([(
                (locked.group.to_string(), locked.name.to_string()),
                SelectedPackage::new(locked.version.to_string(), &slot),
            )]);
            let resolver = FileResolver::with_selected_world(
                &selected.selected_root,
                root,
                packages,
                self_coord.clone(),
            );
            for doc in &mut row.documents {
                (doc.actual, doc.status) = SpecAddress::parse(&doc.address)
                    .ok()
                    .and_then(|address| resolver.resolve_file(&address).ok())
                    .filter(|path| path.starts_with(&slot))
                    .map_or((None, CaptureStatus::Missing), |file| {
                        capture(&project, root, &file, &doc.declared)
                    });
            }
        }
        origins.push(row);
    }
    Ok(origins)
}
