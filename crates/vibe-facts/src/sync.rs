//! Asymmetric host-spec synchronization: the spec marker is authoritative.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-046#laws");

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use progress_core::doc::Severity;
use progress_core::model::Granularity;
use progress_core::parse::parse_document;

use crate::{FactOrigin, FactStatus, Registry, RegistryError, host_package};

#[derive(Debug, Clone, PartialEq, Eq)]
struct SpecFact {
    status: Option<FactStatus>,
    path: PathBuf,
    line: usize,
}

/// One host fact whose registry overlay differs from the authoritative spec.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncMismatch {
    pub address: String,
    pub spec_status: Option<FactStatus>,
    pub registry_status: Option<FactStatus>,
    pub path: Option<PathBuf>,
    pub line: Option<usize>,
}

impl SyncMismatch {
    pub fn spec_status_text(&self) -> String {
        self.spec_status
            .map(|status| status.to_string())
            .unwrap_or_else(|| {
                if self.path.is_some() {
                    "indeterminate".into()
                } else {
                    "missing".into()
                }
            })
    }

    pub fn registry_status_text(&self) -> String {
        self.registry_status
            .map(|status| status.to_string())
            .unwrap_or_else(|| "indeterminate".to_string())
    }
}

/// Compare every present `origin = "spec"` record with its host marker.
/// Completeness is deliberately not checked: absent registry records are valid.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-046#LAW-SYNC")]
pub fn check(project_root: &Path, registry: &Registry) -> Result<Vec<SyncMismatch>, RegistryError> {
    check_with_target(project_root, None, registry)
}
/// Compare cited facts on their admitted source roots.
pub fn check_with_target(
    project_root: &Path,
    bound_target: Option<&Path>,
    registry: &Registry,
) -> Result<Vec<SyncMismatch>, RegistryError> {
    let needed = needed_doc_paths(registry);
    if needed.is_empty() {
        return Ok(Vec::new());
    }
    let snapshot = load_target_snapshot(project_root, bound_target, &needed, registry)?;
    snapshot.recheck()?;
    Ok(compare(registry, &snapshot.facts))
}

/// The canonical doc-paths the registry's host records actually cite —
/// the sync reads ONLY these files, so an unrelated spec file's marker
/// defect can never fail the L2 gate.
fn needed_doc_paths(registry: &Registry) -> BTreeSet<String> {
    registry
        .entries()
        .filter(|entry| entry.origin == FactOrigin::Spec)
        .filter_map(|entry| doc_path_of_address(&entry.address))
        .collect()
}

/// The `<doc>` segment of a full `spec://<group>/<name>/<doc>#<anchor>`
/// address. Malformed addresses yield `None` (store validation already
/// rejects them; the sync never widens its file set on garbage).
fn doc_path_of_address(address: &str) -> Option<String> {
    let rest = address.strip_prefix("spec://")?;
    let (path, _anchor) = rest.split_once('#')?;
    let mut parts = path.splitn(3, '/');
    let _group = parts.next()?;
    let _name = parts.next()?;
    parts.next().map(str::to_string)
}

/// Apply the L2 tie-break. Found host facts copy spec status into the
/// registry; registry records whose host anchor no longer exists are removed.
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-HOST-SYNC",
    r = 1
)]
pub fn reconcile(
    project_root: &Path,
    registry: &mut Registry,
) -> Result<Vec<SyncMismatch>, RegistryError> {
    reconcile_with_target(project_root, None, registry)
}
/// Recheck all cited sources before publishing the first registry change.
pub fn reconcile_with_target(
    project_root: &Path,
    bound_target: Option<&Path>,
    registry: &mut Registry,
) -> Result<Vec<SyncMismatch>, RegistryError> {
    let needed = needed_doc_paths(registry);
    if needed.is_empty() {
        return Ok(Vec::new());
    }
    let snapshot = load_target_snapshot(project_root, bound_target, &needed, registry)?;
    reconcile_snapshot(project_root, registry, snapshot)
}
fn reconcile_snapshot(
    project_root: &Path,
    registry: &mut Registry,
    snapshot: SpecSnapshot,
) -> Result<Vec<SyncMismatch>, RegistryError> {
    let mismatches = compare(registry, &snapshot.facts);
    snapshot.recheck()?;
    for mismatch in &mismatches {
        match snapshot.facts.get(&mismatch.address) {
            Some(spec) => {
                let mut entry = registry.get(&mismatch.address).cloned().ok_or_else(|| {
                    RegistryError::Invariant(format!(
                        "sync mismatch `{}` has no registry entry",
                        mismatch.address
                    ))
                })?;
                entry.status = spec.status;
                registry.upsert(project_root, entry)?;
            }
            None => {
                registry.remove(project_root, &mismatch.address)?;
            }
        }
    }
    Ok(mismatches)
}

fn compare(registry: &Registry, snapshot: &BTreeMap<String, SpecFact>) -> Vec<SyncMismatch> {
    registry
        .entries()
        .filter(|entry| entry.origin == FactOrigin::Spec)
        .filter_map(|entry| match snapshot.get(&entry.address) {
            Some(spec) if entry.status == spec.status => None,
            Some(spec) => Some(SyncMismatch {
                address: entry.address.clone(),
                spec_status: spec.status,
                registry_status: entry.status,
                path: Some(spec.path.clone()),
                line: Some(spec.line),
            }),
            None => Some(SyncMismatch {
                address: entry.address.clone(),
                spec_status: None,
                registry_status: entry.status,
                path: None,
                line: None,
            }),
        })
        .collect()
}

fn load_legacy_spec_snapshot(
    project_root: &Path,
    needed: &BTreeSet<String>,
) -> Result<(BTreeMap<String, SpecFact>, Vec<crate::SourceFileWitness>), RegistryError> {
    let mut witnesses = Vec::new();
    if needed.is_empty() {
        return Ok((BTreeMap::new(), witnesses));
    }
    let project = vibe_safefs::Project::open(project_root)
        .map_err(|e| RegistryError::Invariant(e.to_string()))?;
    let package = host_package(project_root)?;
    let spec_root = project_root.join(vibe_core::layout::current_specs_root());
    let mut files = Vec::new();
    collect_markdown(&spec_root, &mut files)?;
    files.sort();

    let mut snapshot = BTreeMap::new();
    for file in files {
        let relative = file.strip_prefix(project_root).map_err(|_| {
            RegistryError::Invariant(format!(
                "spec file `{}` is outside project root `{}`",
                file.display(),
                project_root.display()
            ))
        })?;
        let relative_text = relative.to_string_lossy().replace('\\', "/");
        if !needed.contains(&vibe_spec::canonical_doc_path(&relative_text)) {
            continue;
        }
        // A spec source in either PROP-045 serialisation: `.md` verbatim,
        // `.xml` as its canonical Markdown projection — the scan below is
        // form-blind and addresses stay extensionless.
        let raw = project
            .read_source_bytes(&relative_text)
            .map_err(|e| RegistryError::SpecParse {
                path: relative.into(),
                line: 0,
                message: e.to_string(),
            })?
            .ok_or_else(|| {
                RegistryError::Invariant(format!("cited source disappeared: {relative_text}"))
            })?;
        let media = if file
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("xml"))
        {
            "application/xml"
        } else {
            "text/markdown"
        };
        let text = vibe_spec::project_declared_native(
            &raw,
            media,
            vibe_core::manifest::SourceInterpretation::VibeSpec,
        )
        .map_err(|message| RegistryError::SpecParse {
            path: relative.into(),
            line: 0,
            message,
        })?;
        witnesses.push(crate::SourceFileWitness::of(relative_text.clone(), &raw));
        collect_statuses(&package, &relative_text, &text, &mut snapshot)?;
    }
    Ok((snapshot, witnesses))
}

fn collect_markdown(root: &Path, files: &mut Vec<PathBuf>) -> Result<(), RegistryError> {
    if !root.exists() {
        return Ok(());
    }
    let entries = fs::read_dir(root).map_err(|source| RegistryError::Io {
        path: root.to_path_buf(),
        source,
    })?;
    for entry in entries {
        let entry = entry.map_err(|source| RegistryError::Io {
            path: root.to_path_buf(),
            source,
        })?;
        let path = entry.path();
        let kind = entry.file_type().map_err(|source| RegistryError::Io {
            path: path.clone(),
            source,
        })?;
        if kind.is_dir() {
            collect_markdown(&path, files)?;
        } else if kind.is_file() && vibe_specdoc::is_spec_source(&path) {
            files.push(path);
        }
    }
    Ok(())
}

#[cfg(test)]
mod m_06_a_4_cases;

fn collect_statuses(
    package: &str,
    relative_text: &str,
    text: &str,
    snapshot: &mut BTreeMap<String, SpecFact>,
) -> Result<(), RegistryError> {
    let doc = parse_document(relative_text, text);
    if let Some(issue) = doc
        .issues
        .iter()
        .find(|issue| issue.severity == Severity::Error)
    {
        return Err(RegistryError::SpecParse {
            path: PathBuf::from(relative_text),
            line: issue.line,
            message: issue.message.clone(),
        });
    }

    // The router's forward law: extension stripped, PROP/FEAT slug
    // truncated — the address form every citation in the repo uses.
    let document = vibe_spec::canonical_doc_path(relative_text);
    for fact in doc.blocks.iter().flat_map(|block| &block.facts) {
        let Some(anchor) = fact.id.as_deref() else {
            continue;
        };
        if !fact.marked {
            continue;
        }
        let isolated = parse_document(relative_text, &fact.body);
        let marker = isolated.markers.iter().find(|marker| {
            !matches!(
                marker.granularity,
                Granularity::Document | Granularity::Section
            )
        });
        let Some(marker) = marker else {
            return Err(RegistryError::SpecParse {
                path: PathBuf::from(relative_text),
                line: fact.line,
                message: format!(
                    "fact `{anchor}` is marked but progress-core returned no unit marker"
                ),
            });
        };
        let address = format!("spec://{package}/{document}#{anchor}");
        let spec_fact = SpecFact {
            status: Some(FactStatus::new(marker.stage, marker.state)),
            path: PathBuf::from(relative_text),
            line: fact.line + marker.line.saturating_sub(1),
        };
        if snapshot.insert(address.clone(), spec_fact).is_some() {
            return Err(RegistryError::SpecParse {
                path: PathBuf::from(relative_text),
                line: fact.line,
                message: format!("duplicate full fact address `{address}`"),
            });
        }
    }
    Ok(())
}
mod declared;
mod dialect_sync;
#[cfg(test)]
fn load_spec_snapshot(
    project_root: &Path,
    needed: &BTreeSet<String>,
    registry: &Registry,
) -> Result<SpecSnapshot, RegistryError> {
    load_target_snapshot(project_root, None, needed, registry)
}
fn load_target_snapshot(
    project_root: &Path,
    bound_target: Option<&Path>,
    needed: &BTreeSet<String>,
    registry: &Registry,
) -> Result<SpecSnapshot, RegistryError> {
    let policy = vibe_spec::source_policy::observe_package_policy(project_root)?;
    let (native, dialect, captures) =
        dialect_sync::partition(project_root, bound_target, &policy, needed, registry)?;
    let mut result = match policy.mode() {
        vibe_spec::source_policy::PackageSourceMode::Explicit
        | vibe_spec::source_policy::PackageSourceMode::ExplicitEmpty => {
            declared::load(policy, &native, registry)
        }
        _ => load_legacy_spec_snapshot(project_root, &native).map(|(facts, witnesses)| {
            SpecSnapshot {
                legacy: Some((project_root.to_path_buf(), native, witnesses)),
                facts,
                policy,
                captured: Vec::new(),
                dialects: Vec::new(),
            }
        }),
    }?;
    result.facts.extend(dialect);
    result.dialects = captures;
    Ok(result)
}

struct SpecSnapshot {
    legacy: Option<(PathBuf, BTreeSet<String>, Vec<crate::SourceFileWitness>)>,
    facts: BTreeMap<String, SpecFact>,
    policy: vibe_spec::source_policy::PackagePolicyObservation,
    dialects: Vec<crate::scan::RowCapture>,
    captured: Vec<vibe_spec::source_policy::CitedNativeSource>,
}
impl SpecSnapshot {
    fn recheck(&self) -> Result<(), RegistryError> {
        if let Some((root, needed, before)) = &self.legacy
            && load_legacy_spec_snapshot(root, needed)?.1 != *before
        {
            return Err(RegistryError::Invariant(
                "legacy cited sources changed during sync".into(),
            ));
        }
        for source in &self.captured {
            self.policy.recheck_cited_native(source)?;
        }
        for row in &self.dialects {
            row.recheck(self.policy.source_rows().unwrap_or_default())?;
        }
        self.policy.recheck_unchanged()?;
        Ok(())
    }
}
