//! The dialect branch of the source scan (PROP-081 #SOURCE-SCAN-DIALECT-BRANCH):
//! the source tree of a dialect row of a node on disk, captured through the
//! held source read of the node (PROP-081 #DIALECT-SOURCE-TREE).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-SOURCE-TREE");

use std::fs;
use std::path::Path;

use specmark::spec;
use vibe_core::manifest::SourceDescriptor;
use vibe_dialect::{AreaPath, SourceFile, SourceTree};
use vibe_safefs::{Pinned, Project};

use crate::RegistryError;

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

/// [`capture_dialect_tree`] through a root the caller already holds, so that a
/// query captures and rechecks through one held read.
fn capture_in(
    project: &Project,
    directory: &str,
    area: &[AreaPath],
    node_rows: &[SourceDescriptor],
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
}

impl Walk<'_> {
    /// The node path of a path relative to the declared directory.
    fn node_path(&self, relative: &str) -> String {
        if self.directory == "." {
            relative.to_string()
        } else {
            format!("{}/{relative}", self.directory)
        }
    }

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
                    &self.node_path(&child),
                );
            let read = vibe_dialect::in_area(self.area, &child);
            if !enter && !read {
                continue;
            }
            let path = holder.join(&name);
            // The kind of the entry itself, never of what a link names; no byte is read here.
            let kind = fs::symlink_metadata(&path)
                .map_err(|source| RegistryError::Io {
                    path: path.clone(),
                    source,
                })?
                .file_type();
            if kind.is_dir() && enter {
                let next = holder
                    .open_child(&name)
                    .map_err(|error| held(&path, error))?;
                self.visit(&next, &child, files)?;
            } else if kind.is_file() && read {
                let bytes = self
                    .project
                    .read_source_bytes_in(holder, &name)
                    .map_err(|error| held(&path, error))?;
                if let Some(bytes) = bytes {
                    files.push(SourceFile {
                        path: self.node_path(&child),
                        bytes,
                    });
                }
            }
        }
        Ok(())
    }
}
