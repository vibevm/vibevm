specmark::scope!(
    "spec://org.vibevm.core/vibevm/modules/vibe-workspace/PROP-035#URI-OBSERVED-SOURCE-READ"
);

use std::{collections::BTreeMap, path::Path};

use vibe_core::manifest::Lockfile;
use vibe_spec::{
    Authority, FileResolver, FsSectionSource, ResolveError, SectionSource, SelectedPackage,
    SelfCoordinate, SpecAddress,
};

use crate::{Workspace, vibedeps};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ReadOptions {
    pub expand_embeds: bool,
}

/// How the file appeared in the selected package; not proof of write provenance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Disposition {
    Authored,
    Converted,
    Copied,
}

impl Disposition {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Authored => "authored",
            Self::Converted => "converted",
            Self::Copied => "copied",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct SectionRead {
    pub ok: bool,
    pub command: &'static str,
    pub address: String,
    pub package: String,
    pub version: Option<String>,
    pub file: String,
    pub format: &'static str,
    pub disposition: Disposition,
    /// Digest of `text` after any requested embed expansion, not of the source file.
    pub sha256: String,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RefusalKind {
    InvalidAddress,
    NotInstalled,
    VersionMismatch,
    DocNotFound,
    AnchorNotFound,
    OutsidePackage,
    UnreadableSource,
}

impl RefusalKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::InvalidAddress => "invalid-address",
            Self::NotInstalled => "not-installed",
            Self::VersionMismatch => "version-mismatch",
            Self::DocNotFound => "doc-not-found",
            Self::AnchorNotFound => "anchor-not-found",
            Self::OutsidePackage => "outside-package",
            Self::UnreadableSource => "unreadable-source",
        }
    }

    fn refusal(self, message: impl ToString) -> SectionRefusal {
        SectionRefusal {
            kind: self,
            message: message.to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct SectionRefusal {
    pub kind: RefusalKind,
    pub message: String,
}

impl From<ResolveError> for SectionRefusal {
    fn from(error: ResolveError) -> Self {
        use ResolveError::*;
        let kind = match error {
            LegacyHostAuthority { .. } | PatternNotExpanded { .. } => RefusalKind::InvalidAddress,
            UnselectedPackage { .. } | PackageSlotNotFound(_) => RefusalKind::NotInstalled,
            SelectedVersionMismatch { .. } | SelfCoordinateVersioned { .. } => {
                RefusalKind::VersionMismatch
            }
            DocNotFound { .. } => RefusalKind::DocNotFound,
            InvalidLookupPath { .. } => RefusalKind::OutsidePackage,
            SourceObservation { .. }
            | AmbiguousDoc { .. }
            | PairCollision { .. }
            | ActiveFormatCollision { .. } => RefusalKind::UnreadableSource,
        };
        kind.refusal(error)
    }
}

type SelectedWorld = BTreeMap<(String, String), SelectedPackage>;

fn selected_world(workspace: &Workspace) -> Result<SelectedWorld, SectionRefusal> {
    let path = workspace.lockfile_path();
    if !path
        .try_exists()
        .map_err(|e| RefusalKind::UnreadableSource.refusal(e))?
    {
        return Ok(BTreeMap::new());
    }
    let lock = Lockfile::read(&path).map_err(|e| RefusalKind::UnreadableSource.refusal(e))?;
    Ok(lock
        .packages
        .iter()
        .map(|locked| {
            let path = if locked.materialization.is_in_place() {
                vibedeps::in_place_slot_abs_path(&workspace.root, &locked.group, &locked.name)
            } else {
                vibedeps::slot_abs_path(
                    &workspace.root,
                    &locked.group,
                    &locked.name,
                    &locked.version,
                )
            };
            (
                (locked.group.to_string(), locked.name.to_string()),
                SelectedPackage::new(locked.version.to_string(), path),
            )
        })
        .collect())
}

fn self_identity(workspace: &Workspace) -> (SelfCoordinate, Option<String>) {
    if let Some(host) = &workspace.root_manifest.project {
        (
            SelfCoordinate::new(
                host.group.as_ref().map(ToString::to_string),
                host.name.clone(),
            ),
            Some(host.version.clone()),
        )
    } else if let Some(host) = &workspace.root_manifest.package {
        (
            SelfCoordinate::new(Some(host.group.to_string()), host.name.to_string()),
            Some(host.version.to_string()),
        )
    } else {
        (SelfCoordinate::new(None, String::new()), None)
    }
}

fn relative_file(root: &Path, path: &Path) -> Result<String, SectionRefusal> {
    let relative = path
        .strip_prefix(root)
        .ok()
        .or_else(|| path.strip_prefix(root.canonicalize().ok()?).ok())
        .ok_or_else(|| {
            RefusalKind::OutsidePackage.refusal(format!(
                "`{}` is outside selected package `{}`",
                path.display(),
                root.display()
            ))
        })?;
    Ok(relative
        .components()
        .map(|part| part.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/"))
}

fn slot_disposition(root: &Path, file: &str) -> Disposition {
    let recorded = vibedeps::read_slot_record(root)
        .ok()
        .and_then(|record| record.files.into_iter().find(|row| row.path == file))
        .and_then(|row| row.disposition);
    match recorded {
        Some(vibedeps::SlotFileDisposition::Converted) => Disposition::Converted,
        Some(vibedeps::SlotFileDisposition::Copied) | None => Disposition::Copied,
    }
}

/// Read an authored or lock-selected section without installing or modifying a package.
pub fn read(
    project_root: &Path,
    address: &str,
    options: ReadOptions,
) -> Result<SectionRead, SectionRefusal> {
    let addr = SpecAddress::parse(address).map_err(|e| RefusalKind::InvalidAddress.refusal(e))?;
    let workspace =
        Workspace::discover(project_root).map_err(|e| RefusalKind::UnreadableSource.refusal(e))?;
    let world = selected_world(&workspace)?;
    let (self_coordinate, self_version) = self_identity(&workspace);
    let resolver = FileResolver::with_selected_world(
        &workspace.root,
        &workspace.root,
        world.clone(),
        self_coordinate.clone(),
    );
    let path = resolver.resolve_file(&addr)?;
    let source = FsSectionSource::new(resolver);
    let mut text = source.section_text(&addr).map_err(|message| {
        let kind = if message.starts_with("anchor not found")
            || message.starts_with("ambiguous requested anchor path")
        {
            RefusalKind::AnchorNotFound
        } else {
            RefusalKind::UnreadableSource
        };
        SectionRefusal { kind, message }
    })?;
    if options.expand_embeds {
        text = vibe_spec::expand_embeds(&text, &source).map_err(|e| {
            RefusalKind::UnreadableSource.refusal(format!("embed expansion failed: {e}"))
        })?;
    }
    let Authority::Package { group, name, .. } = &addr.authority else {
        return Err(RefusalKind::InvalidAddress.refusal("expected a package authority"));
    };
    let (file, version, disposition) =
        if Some(group) == self_coordinate.group.as_ref() && name == &self_coordinate.name {
            (
                relative_file(&workspace.root, &path)?,
                self_version,
                Disposition::Authored,
            )
        } else {
            let selected = world.get(&(group.clone(), name.clone())).ok_or_else(|| {
                RefusalKind::NotInstalled.refusal(format!("no selected package `{group}/{name}`"))
            })?;
            let file = relative_file(&selected.root, &path)?;
            let disposition = slot_disposition(&selected.root, &file);
            (file, Some(selected.version.clone()), disposition)
        };
    let format = if file.ends_with(".xml") {
        "xml"
    } else {
        "markdown"
    };
    Ok(SectionRead {
        ok: true,
        command: "show section",
        address: address.to_owned(),
        package: format!("{group}/{name}"),
        version,
        file,
        format,
        disposition,
        sha256: vibedeps::sha256_bytes(text.as_bytes()),
        text,
    })
}
