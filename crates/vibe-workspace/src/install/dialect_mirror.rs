//! Prepare dialect mirrors without writing, then reconcile only the prepared rows.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#HOST-MIRROR-WRITE");

use std::collections::BTreeSet;
use std::path::Path;
use std::rc::Rc;

use specmark::spec;
use vibe_core::manifest::{Manifest, SourceDescriptor, dialect_rows, mount_directory};
use vibe_dialect::{LOWERED_MANIFEST_FILE, RenderedFile, Severity, render_tree};
use vibe_safefs::{ChildKind, Pinned, Project};

use crate::{Workspace, WorkspaceError};

/// Whether reconciliation changed the contents of a mount.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum MirrorSyncStatus {
    /// A file was published or a stale entry was removed.
    Synced,
    /// The mirror already matched its render.
    Unchanged,
}

/// Counts of actual filesystem changes for one declared mount.
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct MirrorSyncReport {
    /// Mount name as written in the source row.
    pub mount: String,
    /// Whether either counter is nonzero.
    pub status: MirrorSyncStatus,
    /// Published files, including changes to the marker.
    pub written: usize,
    /// Stale files and empty directories deleted inside the mount.
    pub removed: usize,
}

struct Mirror {
    project: Rc<Project>,
    mount: String,
    directory: String,
    existing: Option<Pinned>,
    files: Vec<RenderedFile>,
    errors: usize,
}

fn io(path: &Path, error: impl std::fmt::Display) -> WorkspaceError {
    WorkspaceError::Io {
        path: path.to_owned(),
        reason: error.to_string(),
    }
}

fn node_rows(manifest: &Manifest) -> &[SourceDescriptor] {
    match &manifest.package {
        Some(package) => package.sources.as_deref(),
        None => manifest
            .project
            .as_ref()
            .and_then(|project| project.sources.as_deref()),
    }
    .unwrap_or(&[])
}

/// Refresh the owned dialect mirrors declared by the selected workspace node alone.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-COMMANDS")]
pub fn sync_node_dialect_mirrors(node_dir: &Path) -> Result<Vec<MirrorSyncReport>, WorkspaceError> {
    let selected = Workspace::discover_selected(node_dir)?;
    let (_, manifest) = selected
        .workspace
        .iter_nodes()
        .find(|(rel, _)| *rel == selected.selected.as_str())
        .ok_or_else(|| WorkspaceError::SelectedPathNotNode {
            selected: selected.selected_root.clone(),
            workspace_root: selected.workspace.root.clone(),
        })?;
    prepare_node(&selected.selected_root, manifest)?
        .into_iter()
        .map(write_mirror)
        .collect()
}

#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#HOST-MIRROR-WRITE")]
pub(crate) fn write_host_mirrors(workspace: &Workspace) -> Result<(), WorkspaceError> {
    let mut mirrors = Vec::new();
    for (relative, manifest) in workspace.iter_nodes() {
        mirrors.extend(prepare_node(&workspace.node_abs_path(relative), manifest)?);
    }
    for mirror in mirrors {
        write_mirror(mirror)?;
    }
    Ok(())
}

fn prepare_node(root: &Path, manifest: &Manifest) -> Result<Vec<Mirror>, WorkspaceError> {
    let rows = dialect_rows(manifest);
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let project = Rc::new(Project::open(root).map_err(|e| io(root, e))?);
    let mut mirrors = Vec::new();
    for (row, source) in rows {
        let directory = row.selector().path();
        let (Some(recipe), Some(area)) = (
            vibe_dialect::recipe(&source.dialect, &source.edition),
            vibe_dialect::area(&source.dialect, &source.edition),
        ) else {
            return Err(WorkspaceError::SpecMaterialization {
                path: root.to_owned(),
                reason: format!(
                    "unsupported-edition: the source row for `{directory}` names the dialect edition `{}/{}`, which this vibe does not read; `vibe dialect list` shows the editions it reads; violates REQ spec://org.vibevm.core/vibevm/common/PROP-081#UNSUPPORTED-EDITION-REFUSES",
                    source.dialect, source.edition
                ),
            });
        };
        let mount = mount_directory(&source.mount);
        let target = root.join(&mount);
        let existing = project
            .dir_if_present(&mount.split('/').collect::<Vec<_>>())
            .map_err(|e| io(&target, e))?;
        if let Some(dir) = &existing
            && dir
                .child_kind(LOWERED_MANIFEST_FILE)
                .map_err(|e| io(&target, e))?
                != Some(ChildKind::Regular)
        {
            return Err(WorkspaceError::SpecMaterialization {
                path: target,
                reason: format!(
                    "the directory `{mount}` exists but holds no LOWERED.toml; vibe writes a lowered tree only into a directory it generated; violates REQ spec://org.vibevm.core/vibevm/common/PROP-081#HOST-MIRROR-WRITE"
                ),
            });
        }
        let tree = vibe_facts::capture_dialect_tree(root, directory, area, node_rows(manifest))
            .map_err(|e| io(&root.join(directory), e))?;
        let lowered = recipe.lower(&tree);
        let errors = lowered
            .diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .count();
        let files = render_tree(recipe.id(), directory, &tree, &lowered);
        for file in &files {
            project
                .preflight(&format!("{mount}/{}", file.path))
                .map_err(|e| io(&target, e))?;
        }
        mirrors.push(Mirror {
            project: Rc::clone(&project),
            mount: source.mount.clone(),
            directory: directory.to_owned(),
            existing,
            files,
            errors,
        });
    }
    Ok(mirrors)
}

fn write_mirror(mirror: Mirror) -> Result<MirrorSyncReport, WorkspaceError> {
    let project = &mirror.project;
    let mount = mount_directory(&mirror.mount);
    let target = project.root_path().join(&mount);
    let dir = match mirror.existing {
        Some(dir) => dir,
        None => {
            // Do not adopt a mount another writer created after preflight.
            let components: Vec<_> = mount.split('/').collect();
            let Some((name, parents)) = components.split_last() else {
                return Err(io(&target, "dialect mount path has no directory name"));
            };
            let parent = project.dir(parents, true).map_err(|e| io(&target, e))?;
            parent
                .create_child_exclusive(name)
                .map_err(|e| io(&target, e))?
        }
    };
    let mut written = 0;
    let mut keep = BTreeSet::new();
    for file in &mirror.files {
        let path = dir.join(&file.path);
        let current = project
            .read_file_in(&dir, &file.path)
            .map_err(|e| io(&path, e))?;
        if current.as_deref() != Some(&file.bytes) {
            project
                .write_atomic_in(&dir, &file.path, &file.bytes)
                .map_err(|e| io(&path, e))?;
            written += 1;
        }
        keep.insert(path);
    }
    let removed = prune(project, &dir, &keep).map_err(|e| io(&target, e))?;
    if mirror.errors > 0 {
        eprintln!(
            "dialect source `{}`: {} error diagnostics; run `vibe dialect check`",
            mirror.directory, mirror.errors
        );
    }
    Ok(MirrorSyncReport {
        mount: mirror.mount,
        status: if written > 0 || removed > 0 {
            MirrorSyncStatus::Synced
        } else {
            MirrorSyncStatus::Unchanged
        },
        written,
        removed,
    })
}

/// Enumerate and remove through directory handles, never through an ambient path.
fn prune(
    project: &Project,
    dir: &Pinned,
    keep: &BTreeSet<std::path::PathBuf>,
) -> anyhow::Result<usize> {
    let mut removed = 0;
    for name in project.child_names(dir)? {
        if keep.contains(&dir.join(&name)) {
            continue;
        }
        match dir.child_kind(&name)? {
            Some(ChildKind::Directory) => {
                removed += prune(project, &dir.open_child(&name)?, keep)?;
                removed += usize::from(project.remove_dir_if_empty(dir, &name)?);
            }
            Some(ChildKind::Regular) => {
                removed += usize::from(project.remove_file_in(dir, &name)?);
            }
            _ => {} // A link or special file is neither traversed nor removed.
        }
    }
    Ok(removed)
}

#[cfg(test)]
mod tests;
