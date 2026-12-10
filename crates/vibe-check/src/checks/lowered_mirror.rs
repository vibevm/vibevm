//! Check — the host mirror of each dialect row of the selected node is the
//! tree this vibe derives (PROP-081 #MIRROR-CHECK). The cell writes nothing.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#MIRROR-CHECK");

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use specmark::cell;
use vibe_core::manifest::{
    Manifest, SourceAnchor, SourceDescriptor, dialect_rows, mount_directory,
    target_mirror_directory,
};
use vibe_dialect::{LOWERED_MANIFEST_FILE, render_tree};

use crate::{Check, CheckId, CheckOptions, CheckReport, Finding, Severity};

/// The [`CheckId::LoweredMirror`] cell.
///
/// For each dialect row of the node's manifest, in manifest order: an edition
/// no recipe reads is an Error at the row's directory; a mount directory that
/// exists without `LOWERED.toml` is an Error at the mount directory; otherwise
/// the source tree is lowered and rendered in memory, and any difference from
/// the regular files of the mount directory is one Warning. A manifest that
/// does not parse is left to `manifest_validity`.
#[cell(seam = "Check", variant = "lowered-mirror")]
pub struct LoweredMirrorCheck;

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

fn finding(severity: Severity, path: &str, message: String, fix: Option<&str>) -> Finding {
    Finding {
        check: CheckId::LoweredMirror,
        severity,
        path: Some(PathBuf::from(path)),
        line: None,
        column: None,
        field: None,
        package: None,
        message,
        why: None,
        fix: fix.map(str::to_string),
    }
}

/// Every regular file below `directory`, by `/`-separated relative path; links
/// are not followed. `None` when a directory or a file cannot be read.
fn regular_files(directory: &Path) -> Option<BTreeMap<String, Vec<u8>>> {
    let mut files = BTreeMap::new();
    let mut pending = vec![(directory.to_path_buf(), String::new())];
    while let Some((path, relative)) = pending.pop() {
        for entry in fs::read_dir(&path).ok()? {
            let entry = entry.ok()?;
            let kind = entry.file_type().ok()?;
            let name = entry.file_name().to_str()?.to_string();
            let child = if relative.is_empty() {
                name
            } else {
                format!("{relative}/{name}")
            };
            if kind.is_dir() {
                pending.push((entry.path(), child));
            } else if kind.is_file() {
                files.insert(child, fs::read(entry.path()).ok()?);
            }
        }
    }
    Some(files)
}

impl Check for LoweredMirrorCheck {
    fn id(&self) -> CheckId {
        CheckId::LoweredMirror
    }

    fn run(&self, project_root: &Path, _opts: &CheckOptions, report: &mut CheckReport) {
        Self::run_with_target(project_root, None, report);
    }
}

impl LoweredMirrorCheck {
    pub(crate) fn run_with_target(
        project_root: &Path,
        bound_target: Option<&Path>,
        report: &mut CheckReport,
    ) {
        let Ok(manifest) = Manifest::read(project_root.join(Manifest::FILENAME)) else {
            return;
        };
        let rows = node_rows(&manifest);
        for (row, source) in dialect_rows(&manifest) {
            let directory = row.selector().path();
            let (Some(recipe), Some(area)) = (
                vibe_dialect::recipe(&source.dialect, &source.edition),
                vibe_dialect::area(&source.dialect, &source.edition),
            ) else {
                report.push(finding(
                    Severity::Error,
                    directory,
                    format!(
                        "the source row for `{directory}` names the dialect edition `{}/{}`, which this vibe does not read; `vibe dialect list` shows the editions it reads",
                        source.dialect, source.edition
                    ),
                    None,
                ));
                continue;
            };
            let mount = match row.anchor() {
                SourceAnchor::Project => mount_directory(&source.mount),
                SourceAnchor::Target => {
                    let key = bound_target.ok_or_else(|| anyhow::anyhow!(r#"anchor = "target" requires --source-dir or a bound stealth checkout"#)).and_then(vibe_workspace::user_project::stealth::checkout_key);
                    match key {
                        Ok(key) => target_mirror_directory(&key, &source.mount),
                        Err(error) => {
                            report.push(finding(
                                Severity::Error,
                                directory,
                                error.to_string(),
                                None,
                            ));
                            continue;
                        }
                    }
                }
            };
            let target = project_root.join(&mount);
            let on_disk = match fs::symlink_metadata(&target) {
                Err(_) => None,
                Ok(metadata)
                    if metadata.is_dir()
                        && fs::symlink_metadata(target.join(LOWERED_MANIFEST_FILE))
                            .is_ok_and(|file| file.is_file()) =>
                {
                    regular_files(&target)
                }
                Ok(_) => {
                    report.push(finding(
                        Severity::Error,
                        &mount,
                        format!(
                            "the directory `{mount}` exists but holds no LOWERED.toml; move its files out, then run `vibe reinstall`"
                        ),
                        None,
                    ));
                    continue;
                }
            };
            let captured = match row.anchor() {
                SourceAnchor::Project => {
                    vibe_facts::capture_dialect_tree(project_root, directory, area, rows)
                }
                SourceAnchor::Target => vibe_facts::capture_dialect_tree_anchored(
                    project_root,
                    bound_target,
                    row,
                    Default::default(),
                ),
            };
            let tree = match captured {
                Ok(tree) => tree,
                Err(error) => {
                    report.push(finding(
                        Severity::Error,
                        directory,
                        format!("cannot read the dialect source `{directory}`: {error}"),
                        None,
                    ));
                    continue;
                }
            };
            let rendered: BTreeMap<String, Vec<u8>> =
                render_tree(recipe.id(), directory, &tree, &recipe.lower(&tree))
                    .into_iter()
                    .map(|file| (file.path, file.bytes))
                    .collect();
            if on_disk.as_ref() != Some(&rendered) {
                report.push(finding(
                    Severity::Warning,
                    &mount,
                    format!(
                        "stale lowered mirror `{}`; run `vibe reinstall`",
                        source.mount
                    ),
                    Some("run vibe reinstall"),
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests;
