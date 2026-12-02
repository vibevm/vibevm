//! The host mirror (PROP-081 #HOST-MIRROR-WRITE): the lowered tree of every
//! dialect row of the workspace's nodes, written before boot regeneration.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#HOST-MIRROR-WRITE");

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use specmark::spec;
use vibe_core::manifest::{Manifest, SourceDescriptor, dialect_rows, mount_directory};
use vibe_dialect::{LOWERED_MANIFEST_FILE, RenderedFile, Severity, render_tree};

use crate::{Workspace, WorkspaceError, safe_file};

/// One row's rendered tree, prepared before anything is written.
struct Mirror {
    /// The declared directory of the row, as its manifest writes it.
    directory: String,
    /// The mount directory, absolute.
    target: PathBuf,
    files: Vec<RenderedFile>,
    /// How many diagnostics of severity Error the lowering reported.
    errors: usize,
}

fn refused(path: &Path, reason: String) -> WorkspaceError {
    WorkspaceError::SpecMaterialization {
        path: path.to_path_buf(),
        reason,
    }
}

fn io(path: &Path, error: impl std::fmt::Display) -> WorkspaceError {
    WorkspaceError::Io {
        path: path.to_path_buf(),
        reason: error.to_string(),
    }
}

/// The source rows of a node: `[[package.sources]]` of a package, else
/// `[[project.sources]]`.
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

/// Write the mirror of every dialect row of every node of `workspace`. Every
/// row is checked, captured, lowered and rendered first, so a refusal writes
/// nothing; then each mount directory is made to hold exactly its rendered files.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#HOST-MIRROR-WRITE")]
pub(crate) fn write_host_mirrors(workspace: &Workspace) -> Result<(), WorkspaceError> {
    let mut mirrors = Vec::new();
    for (relative, manifest) in workspace.iter_nodes() {
        let root = workspace.node_abs_path(relative);
        let rows = node_rows(manifest);
        for (row, source) in dialect_rows(manifest) {
            let directory = row.selector().path();
            let (Some(recipe), Some(area)) = (
                vibe_dialect::recipe(&source.dialect, &source.edition),
                vibe_dialect::area(&source.dialect, &source.edition),
            ) else {
                return Err(refused(
                    &root,
                    format!(
                        "unsupported-edition: the source row for `{directory}` names the dialect edition `{}/{}`, which this vibe does not read; `vibe dialect list` shows the editions it reads; violates REQ spec://org.vibevm.core/vibevm/common/PROP-081#UNSUPPORTED-EDITION-REFUSES",
                        source.dialect, source.edition
                    ),
                ));
            };
            let mount = mount_directory(&source.mount);
            let target = root.join(&mount);
            let generated = match fs::symlink_metadata(&target) {
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => true,
                Err(error) => return Err(io(&target, error)),
                Ok(metadata) => {
                    metadata.is_dir()
                        && fs::symlink_metadata(target.join(LOWERED_MANIFEST_FILE))
                            .is_ok_and(|file| file.is_file())
                }
            };
            if !generated {
                return Err(refused(
                    &target,
                    format!(
                        "the directory `{mount}` exists but holds no LOWERED.toml; vibe writes a lowered tree only into a directory it generated; violates REQ spec://org.vibevm.core/vibevm/common/PROP-081#HOST-MIRROR-WRITE"
                    ),
                ));
            }
            let tree = vibe_facts::capture_dialect_tree(&root, directory, area, rows)
                .map_err(|error| io(&root.join(directory), error))?;
            let lowered = recipe.lower(&tree);
            let errors = lowered
                .diagnostics
                .iter()
                .filter(|diagnostic| diagnostic.severity == Severity::Error)
                .count();
            mirrors.push(Mirror {
                directory: directory.to_string(),
                target,
                files: render_tree(recipe.id(), directory, &tree, &lowered),
                errors,
            });
        }
    }
    for mirror in &mirrors {
        write_mirror(mirror)?;
        if mirror.errors > 0 {
            eprintln!(
                "dialect source `{}`: {} error diagnostics; run `vibe dialect check`",
                mirror.directory, mirror.errors
            );
        }
    }
    Ok(())
}

/// Make the mount directory hold exactly the rendered files: write a file that
/// is absent or differs, leave equal bytes untouched, then delete every other
/// regular file and every directory inside that became empty.
fn write_mirror(mirror: &Mirror) -> Result<(), WorkspaceError> {
    fs::create_dir_all(&mirror.target).map_err(|error| io(&mirror.target, error))?;
    let mut keep = BTreeSet::new();
    for file in &mirror.files {
        let path = mirror.target.join(&file.path);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| io(parent, error))?;
        }
        safe_file::preflight_absent_or_regular(&path).map_err(|error| io(&path, error))?;
        let current = safe_file::read_optional(&path).map_err(|error| io(&path, error))?;
        if current.as_deref() != Some(file.bytes.as_slice()) {
            fs::write(&path, &file.bytes).map_err(|error| io(&path, error))?;
        }
        keep.insert(path);
    }
    let mut directories = Vec::new();
    let mut pending = vec![mirror.target.clone()];
    while let Some(directory) = pending.pop() {
        for entry in fs::read_dir(&directory).map_err(|error| io(&directory, error))? {
            let entry = entry.map_err(|error| io(&directory, error))?;
            let kind = entry.file_type().map_err(|error| io(&directory, error))?;
            let path = entry.path();
            if kind.is_dir() {
                directories.push(path.clone());
                pending.push(path);
            } else if kind.is_file() && !keep.contains(&path) {
                fs::remove_file(&path).map_err(|error| io(&path, error))?;
            }
        }
    }
    directories.sort_by_key(|directory| std::cmp::Reverse(directory.components().count()));
    for directory in directories {
        let mut entries = fs::read_dir(&directory).map_err(|error| io(&directory, error))?;
        if entries.next().is_none() {
            fs::remove_dir(&directory).map_err(|error| io(&directory, error))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
