//! The dialect branch of the source scan (PROP-081 #SOURCE-SCAN-DIALECT-BRANCH):
//! the source tree of a dialect row of a node on disk, captured through the
//! held source read of the node (PROP-081 #DIALECT-SOURCE-TREE).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-SOURCE-TREE");

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use specmark::spec;
use vibe_core::manifest::{DialectSource, SourceDescriptor, dialect_rows, mount_directory};
use vibe_dialect::diagnostic::LOWERED_STALE;
use vibe_dialect::manifest::LoweredManifest;
use vibe_dialect::tree::LOWERED_MANIFEST_FILE;
use vibe_dialect::{AreaPath, Diagnostic, Severity, SourceFile, SourceTree, UnitOrigin};
use vibe_safefs::{Pinned, Project};

use vibe_spec::source_policy::{
    PackagePolicyObservation, SourcePolicyError, SourcePolicyErrorKind,
};

use super::{AuthoredSourceObservation, SourceFileWitness, SourceIssue, address_prefix};
use crate::{AuthoredUnit, DialectOrigin, RegistryError, UnitSpace, authored_facts, collect_units};

#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#SOURCE-SCAN-DIALECT-BRANCH")]
pub(super) fn with_dialect_sources(
    root: &Path,
    coordinate: &str,
    policy: &PackagePolicyObservation,
    observation: AuthoredSourceObservation,
) -> Result<AuthoredSourceObservation, RegistryError> {
    let Some(manifest) = policy.manifest() else {
        return Ok(observation);
    };
    let rows = vibe_core::manifest::dialect_rows(manifest);
    if rows.is_empty() {
        return Ok(observation);
    }
    let AuthoredSourceObservation::Available {
        mut facts,
        mut units,
        mut documents,
        mut diagnostics,
    } = observation
    else {
        return Ok(observation);
    };
    let project = hold(root)?;
    let node_rows = policy.source_rows().unwrap_or_default();
    let mut addresses: BTreeSet<_> = facts.iter().map(|fact| fact.address.clone()).collect();
    let mut captures = Vec::new();
    let mut duplicate = None;
    for (row, source) in rows {
        let directory = row.selector().path();
        let (Some(recipe), Some(area)) = (
            vibe_dialect::recipe(&source.dialect, &source.edition),
            vibe_dialect::area(&source.dialect, &source.edition),
        ) else {
            return Err(SourcePolicyError {
                kind: SourcePolicyErrorKind::Unsupported,
                root: root.to_owned(),
                reason: format!(
                    "unsupported-edition: the source row for `{directory}` names the dialect \
                     edition `{}/{}`, which this vibe does not read; `vibe dialect list` shows \
                     the editions it reads",
                    source.dialect, source.edition
                ),
            }
            .into());
        };
        let tree = capture_in(&project, directory, area, node_rows)?;
        captures.push((directory, area, witnesses(directory, &tree)));
        let mount = vibe_core::manifest::mount_directory(&source.mount);
        let lowered = recipe.lower(&tree);
        for document in lowered.documents {
            let path = format!("{mount}/{}.xml", document.path);
            let prefix = address_prefix(coordinate, &path)?;
            for fact in authored_facts(&document.doc, &prefix) {
                if !addresses.insert(fact.address.clone()) && duplicate.is_none() {
                    duplicate = Some(SourceIssue {
                        path: root.join(node_path(directory, &document.source)),
                        line: 1,
                        message: format!("duplicate full fact address `{}`", fact.address),
                    });
                }
                facts.push(fact);
            }
            let space = unit_space(document.space);
            let origins: BTreeMap<_, _> = document
                .units
                .iter()
                .map(|origin| (origin.id.as_str(), origin))
                .collect();
            for mut unit in collect_units(&document.doc, &prefix, &path) {
                unit.space = space;
                if let Some(origin) = unit
                    .address
                    .strip_prefix(&prefix)
                    .and_then(|id| origins.get(id))
                {
                    unit.origin = Some(DialectOrigin {
                        dialect: source.dialect.clone(),
                        edition: source.edition.clone(),
                        file: node_path(directory, &document.source),
                        start_line: origin.start_line,
                        end_line: origin.end_line,
                    });
                }
                units.push(unit);
            }
        }
        diagnostics.extend(lowered.diagnostics.into_iter().map(|mut diagnostic| {
            diagnostic.file = diagnostic.file.map(|file| node_path(directory, &file));
            diagnostic
        }));
    }
    for (directory, area, captured) in captures {
        let current = capture_in(&project, directory, area, node_rows)?;
        if witnesses(directory, &current) != captured {
            return Err(SourcePolicyError {
                kind: SourcePolicyErrorKind::Changed,
                root: root.to_owned(),
                reason: format!(
                    "the files of dialect source `{directory}` changed while they were observed"
                ),
            }
            .into());
        }
        documents.extend(captured);
    }
    policy.recheck_unchanged()?;
    documents.sort_by(|a, b| a.path.cmp(&b.path));
    if let Some(issue) = duplicate {
        return Ok(AuthoredSourceObservation::Invalid {
            documents,
            issue,
            other_issues: vec![],
            browsing: vec![],
        });
    }
    facts.sort_by(|a, b| a.address.cmp(&b.address));
    units.sort_by(|a, b| a.address.cmp(&b.address));
    Ok(AuthoredSourceObservation::Available {
        facts,
        units,
        documents,
        diagnostics,
    })
}

fn unit_space(space: vibe_dialect::Space) -> UnitSpace {
    match space {
        vibe_dialect::Space::Baseline => UnitSpace::Baseline,
        vibe_dialect::Space::Change => UnitSpace::Change,
        vibe_dialect::Space::Closed => UnitSpace::Closed,
    }
}

pub(super) fn slot_tree_path(source: &DialectSource) -> String {
    format!("{}/{LOWERED_MANIFEST_FILE}", mount_directory(&source.mount))
}

#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#UNITS-FROM-DIALECT-SOURCES")]
pub(super) fn with_slot_trees(
    source_root: &Path,
    coordinate: &str,
    policy: &PackagePolicyObservation,
    mut observation: AuthoredSourceObservation,
) -> Result<AuthoredSourceObservation, RegistryError> {
    let (
        Some(manifest),
        AuthoredSourceObservation::Available {
            documents,
            units,
            diagnostics,
            ..
        },
    ) = (policy.manifest(), &mut observation)
    else {
        return Ok(observation);
    };
    let mut trees = Vec::new();
    for (_, source) in dialect_rows(manifest) {
        let relative = slot_tree_path(source);
        let path = source_root.join(&relative);
        let bytes = if super::is_plain_file(&path) {
            let bytes = fs::read(&path).map_err(|source| RegistryError::Io { path, source })?;
            documents.push(SourceFileWitness::of(relative, &bytes));
            Some(bytes)
        } else {
            None
        };
        trees.push((source, bytes));
    }
    apply_slot_trees(coordinate, trees, units, diagnostics)?;
    documents.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(observation)
}

/// The lowered trees of a package slot, read as they are (PROP-081
/// #UNITS-FROM-DIALECT-SOURCES, #LOWERED-MANIFEST): `trees` pairs each dialect
/// row of the slot manifest, in manifest order, with the bytes of its
/// `<mount directory>/LOWERED.toml`, `None` when the slot has no such file.
/// Every unit of a lowered document gets the space of its document and the
/// origin of its unit row; a tree of another recipe or converter recipe, or of
/// a row no recipe reads, adds one `lowered-stale` warning.
pub(super) fn apply_slot_trees(
    coordinate: &str,
    trees: Vec<(&DialectSource, Option<Vec<u8>>)>,
    units: &mut [AuthoredUnit],
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<(), RegistryError> {
    for (source, bytes) in trees {
        let Some(tree) = bytes
            .as_deref()
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
            .and_then(|text| LoweredManifest::parse(text).ok())
        else {
            continue;
        };
        let current = vibe_dialect::recipe(&source.dialect, &source.edition)
            .map(|recipe| recipe.id().to_string());
        if current.as_deref() != Some(tree.recipe.as_str())
            || tree.converter_recipe != vibe_specdoc::CONVERTER_RECIPE
        {
            diagnostics.push(Diagnostic {
                severity: Severity::Warning,
                code: LOWERED_STALE,
                message: format!(
                    "the lowered tree `{}` of `{coordinate}` was produced by `{}`; run `vibe install` to derive it again",
                    source.mount, tree.recipe
                ),
                file: None,
                start_line: None,
                end_line: None,
                address: None,
                fix: None,
            });
        }
        for document in &tree.documents {
            let path = format!("{}/{}.xml", mount_directory(&source.mount), document.path);
            let prefix = address_prefix(coordinate, &path)?;
            let file = node_path(&tree.source_directory, &document.source);
            let lines: BTreeMap<&str, &UnitOrigin> = document
                .units
                .iter()
                .map(|origin| (origin.id.as_str(), origin))
                .collect();
            for unit in units.iter_mut() {
                let Some(id) = unit.address.strip_prefix(prefix.as_str()) else {
                    continue;
                };
                unit.space = unit_space(document.space);
                unit.origin = lines.get(id).map(|origin| DialectOrigin {
                    dialect: source.dialect.clone(),
                    edition: source.edition.clone(),
                    file: file.clone(),
                    start_line: origin.start_line,
                    end_line: origin.end_line,
                });
            }
        }
    }
    Ok(())
}

fn witnesses(directory: &str, tree: &SourceTree) -> Vec<SourceFileWitness> {
    tree.files
        .iter()
        .map(|file| SourceFileWitness::of(node_path(directory, &file.path), &file.bytes))
        .collect()
}

fn node_path(directory: &str, relative: &str) -> String {
    if directory == "." {
        relative.to_owned()
    } else {
        format!("{directory}/{relative}")
    }
}

/// A refusal of the held source read, as the scan's I/O error.
fn held(path: &Path, error: impl std::fmt::Display) -> RegistryError {
    RegistryError::Io {
        path: path.to_path_buf(),
        source: std::io::Error::other(format!("{error:#}")),
    }
}

/// Hold the root of a node for no-follow reads: canonicalised, as the
/// materialiser's held walk does, then opened with `vibe_safefs::Project::open`.
fn hold(node_root: &Path) -> Result<Project, RegistryError> {
    let physical = node_root
        .canonicalize()
        .map_err(|source| RegistryError::Io {
            path: node_root.to_path_buf(),
            source,
        })?;
    Project::open(&physical).map_err(|error| held(node_root, error))
}

/// The source tree of one dialect row of the node at `node_root`, captured
/// through the held source read of the node: directories are listed with
/// `Project::child_names` and entered with the no-follow `Pinned::open_child`,
/// files are read with `Project::read_source_bytes_in`, and a link is never
/// followed and never read. The walk starts at the declared `directory` (`.`
/// for the node root), enters only the directories `vibe_dialect::may_enter`
/// allows and no mount directory of `node_rows`, reads once each regular file
/// that `vibe_dialect::in_area` admits and no other file, and keeps what
/// `vibe_dialect::source_tree` keeps. An absent declared directory gives an
/// empty tree.
///
/// ```
/// let root = tempfile::tempdir().unwrap();
/// let tree = vibe_facts::capture_dialect_tree(root.path(), "openspec", &[vibe_dialect::AreaPath::All], &[]).unwrap();
/// assert!(tree.files.is_empty());
/// ```
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-SOURCE-TREE")]
pub fn capture_dialect_tree(
    node_root: &Path,
    directory: &str,
    area: &[AreaPath],
    node_rows: &[SourceDescriptor],
) -> Result<SourceTree, RegistryError> {
    capture_in(&hold(node_root)?, directory, area, node_rows)
}

/// Finite budgets for authored dialect captures; overflow refuses the capture.
#[derive(Debug, Clone, Copy)]
pub struct DialectCaptureLimits {
    pub max_files: usize,
    pub max_file_bytes: usize,
    pub max_total_bytes: usize,
    pub max_depth: usize,
}
impl Default for DialectCaptureLimits {
    fn default() -> Self {
        Self {
            max_files: 4096,
            max_file_bytes: 2 * 1024 * 1024,
            max_total_bytes: 32 * 1024 * 1024,
            max_depth: 32,
        }
    }
}
/// Capture a declared dialect with explicit checkout authority and finite budgets.
pub fn capture_dialect_tree_anchored(
    project_root: &Path,
    target_root: Option<&Path>,
    row: &SourceDescriptor,
    limits: DialectCaptureLimits,
) -> Result<SourceTree, RegistryError> {
    let project = if row.anchor() == vibe_core::manifest::SourceAnchor::Target {
        let target = target_root.ok_or_else(|| {
            held(
                project_root,
                "anchor = \"target\" requires --source-dir or a bound stealth checkout",
            )
        })?;
        let host = hold(project_root)?;
        let target_project = Project::open(target).map_err(|e| held(target, e))?;
        let target = target_project.root_path();
        if target.starts_with(host.root_path()) || host.root_path().starts_with(target) {
            return Err(held(
                target,
                "target checkout must be disjoint from the Vibe project",
            ));
        }
        target_project
    } else {
        hold(project_root)?
    };
    let root = project.root_path();
    let source = row
        .dialect()
        .ok_or_else(|| held(root, "expected dialect source"))?;
    let area = vibe_dialect::area(&source.dialect, &source.edition)
        .ok_or_else(|| held(root, "unsupported dialect edition"))?;
    capture_limited(
        &project,
        row.selector().path(),
        area,
        std::slice::from_ref(row),
        limits,
    )
}

/// [`capture_dialect_tree`] through a root the caller already holds, so that a
/// query captures and rechecks through one held read.
fn capture_in(
    project: &Project,
    directory: &str,
    area: &[AreaPath],
    node_rows: &[SourceDescriptor],
) -> Result<SourceTree, RegistryError> {
    capture_limited(
        project,
        directory,
        area,
        node_rows,
        DialectCaptureLimits::default(),
    )
}

fn capture_limited(
    project: &Project,
    directory: &str,
    area: &[AreaPath],
    node_rows: &[SourceDescriptor],
    limits: DialectCaptureLimits,
) -> Result<SourceTree, RegistryError> {
    let components: Vec<&str> = if directory == "." {
        Vec::new()
    } else {
        directory.split('/').collect()
    };
    let base = project
        .dir_if_present(&components)
        .map_err(|error| held(&project.root_path().join(directory), error))?;
    let mut files = Vec::new();
    if let Some(base) = base {
        let walk = Walk {
            project,
            directory,
            area,
            node_rows,
            limits,
        };
        walk.visit(&base, "", &mut files)?;
    }
    Ok(vibe_dialect::source_tree(directory, area, node_rows, files))
}

struct Walk<'a> {
    project: &'a Project,
    directory: &'a str,
    area: &'a [AreaPath],
    node_rows: &'a [SourceDescriptor],
    limits: DialectCaptureLimits,
}

impl Walk<'_> {
    fn visit(
        &self,
        holder: &Pinned,
        relative: &str,
        files: &mut Vec<SourceFile>,
    ) -> Result<(), RegistryError> {
        let names = self
            .project
            .child_names(holder)
            .map_err(|error| held(holder.path(), error))?;
        for name in names {
            let child = if relative.is_empty() {
                name.clone()
            } else {
                format!("{relative}/{name}")
            };
            let enter = vibe_dialect::may_enter(self.area, &child)
                && !vibe_core::manifest::in_mount_directory(
                    self.node_rows,
                    &node_path(self.directory, &child),
                );
            let read = vibe_dialect::in_area(self.area, &child);
            if !enter && !read {
                continue;
            }
            let path = holder.join(&name);
            // The kind of the entry itself, never of what a link names; no byte is read here.
            let metadata = fs::symlink_metadata(&path).map_err(|source| RegistryError::Io {
                path: path.clone(),
                source,
            })?;
            let kind = metadata.file_type();
            if kind.is_dir() && enter {
                let next = holder
                    .open_child(&name)
                    .map_err(|error| held(&path, error))?;
                if child.split('/').count() > self.limits.max_depth {
                    return Err(limit_error(&path, "max_depth", self.limits.max_depth));
                }
                self.visit(&next, &child, files)?;
            } else if kind.is_file() && read {
                if files.len() >= self.limits.max_files {
                    return Err(limit_error(&path, "max_files", self.limits.max_files));
                }
                let total: usize = files.iter().map(|f| f.bytes.len()).sum();
                if metadata.len() > self.limits.max_file_bytes as u64 {
                    return Err(limit_error(
                        &path,
                        "max_file_bytes",
                        self.limits.max_file_bytes,
                    ));
                }
                if metadata.len() > self.limits.max_total_bytes.saturating_sub(total) as u64 {
                    return Err(limit_error(
                        &path,
                        "max_total_bytes",
                        self.limits.max_total_bytes,
                    ));
                }
                let cap = self
                    .limits
                    .max_file_bytes
                    .min(self.limits.max_total_bytes.saturating_sub(total));
                let bytes = self
                    .project
                    .read_source_bytes_bounded(&node_path(self.directory, &child), cap)
                    .map_err(|error| held(&path, error))?;
                if let Some(bytes) = bytes {
                    files.push(SourceFile {
                        path: node_path(self.directory, &child),
                        bytes,
                    });
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "dialect_tests.rs"]
mod dialect_tests;

fn limit_error(path: &Path, limit: &'static str, maximum: usize) -> RegistryError {
    RegistryError::DialectCaptureLimit {
        path: path.to_owned(),
        limit,
        maximum,
    }
}
