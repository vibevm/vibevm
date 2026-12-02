//! Slot lowering (PROP-081 #SLOT-LOWERING): the lowered trees a consumer derives
//! for the dialect rows of a dependency, and the carried mirror it never trusts.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#SLOT-LOWERING");

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use specmark::spec;
use vibe_core::manifest::{PackageMeta, SpecFormat, in_mount_directory, mount_directory};
use vibe_dialect::{LOWERED_MANIFEST_FILE, LoweredManifest, SourceFile};

use crate::WorkspaceError;

/// One rendered file of a lowered tree in a slot.
pub(in crate::vibedeps) struct LoweredOutput {
    /// The slot path, `<mount directory>/<path>`.
    pub(in crate::vibedeps) path: String,
    pub(in crate::vibedeps) bytes: Vec<u8>,
    /// The `source` of its record row (PROP-081 #SLOT-RECORD-ROWS).
    pub(in crate::vibedeps) source: String,
}

/// What the dialect rows of a package change in one materialisation route.
pub(in crate::vibedeps) struct SlotLowering {
    /// Payload paths inside a mount directory: the carried mirror, never copied.
    pub(in crate::vibedeps) carried: BTreeSet<String>,
    /// The rendered files of every dialect row, row by row in manifest order.
    pub(in crate::vibedeps) outputs: Vec<LoweredOutput>,
}

fn refused(root: &Path, reason: String) -> WorkspaceError {
    WorkspaceError::SpecMaterialization {
        path: root.to_path_buf(),
        reason,
    }
}

fn inside(path: &str, directory: &str) -> bool {
    path.strip_prefix(directory)
        .is_some_and(|rest| rest.starts_with('/'))
}

/// Lower every dialect row of `package` for one route. `payload` holds the
/// node paths the route would copy without the dialect rows; `read` gives the
/// bytes of one of them through the route's held source observation.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#SLOT-LOWERING")]
pub(in crate::vibedeps) fn lower_slot(
    root: &Path,
    package: &PackageMeta,
    spec_format: SpecFormat,
    payload: &[String],
    read: &dyn Fn(&str) -> Result<Vec<u8>, WorkspaceError>,
) -> Result<SlotLowering, WorkspaceError> {
    let node_rows = package.sources.as_deref().unwrap_or(&[]);
    let mut lowering = SlotLowering {
        carried: BTreeSet::new(),
        outputs: Vec::new(),
    };
    let rows: Vec<_> = node_rows
        .iter()
        .filter_map(|row| row.dialect().map(|source| (row, source)))
        .collect();
    if rows.is_empty() {
        return Ok(lowering);
    }
    if spec_format == SpecFormat::Markdown {
        return Err(refused(
            root,
            format!(
                "unsupported-target-format: the package `{}/{}` declares a dialect source, and a slot with spec_format = \"markdown\" cannot hold a lowered tree; use \"mixed\" or \"xml\"; violates REQ spec://org.vibevm.core/vibevm/common/PROP-081#MARKDOWN-TARGET-REFUSES",
                package.group, package.name
            ),
        ));
    }
    lowering.carried = payload
        .iter()
        .filter(|path| in_mount_directory(node_rows, path))
        .cloned()
        .collect();
    for (row, source) in rows {
        let directory = row.selector().path();
        let (Some(recipe), Some(area)) = (
            vibe_dialect::recipe(&source.dialect, &source.edition),
            vibe_dialect::area(&source.dialect, &source.edition),
        ) else {
            return Err(refused(
                root,
                format!(
                    "unsupported-edition: the source row for `{directory}` names the dialect edition `{}/{}`, which this vibe does not read; `vibe dialect list` shows the editions it reads; violates REQ spec://org.vibevm.core/vibevm/common/PROP-081#UNSUPPORTED-EDITION-REFUSES",
                    source.dialect, source.edition
                ),
            ));
        };
        let mount = mount_directory(&source.mount);
        let manifest_path = format!("{mount}/{LOWERED_MANIFEST_FILE}");
        let carried: BTreeSet<&str> = lowering
            .carried
            .iter()
            .map(String::as_str)
            .filter(|path| inside(path, &mount))
            .collect();
        if !carried.is_empty() && !carried.contains(manifest_path.as_str()) {
            return Err(refused(
                root,
                format!(
                    "the directory `{mount}` exists but holds no LOWERED.toml; vibe writes a lowered tree only into a directory it generated; violates REQ spec://org.vibevm.core/vibevm/common/PROP-081#CARRIED-MIRROR-UNTRUSTED"
                ),
            ));
        }
        let mut files = Vec::new();
        for path in payload {
            let relative = if directory == "." {
                Some(path.as_str())
            } else {
                path.strip_prefix(directory)
                    .and_then(|rest| rest.strip_prefix('/'))
            };
            if relative.is_some_and(|relative| vibe_dialect::in_area(area, relative))
                && !in_mount_directory(node_rows, path)
            {
                files.push(SourceFile {
                    path: path.clone(),
                    bytes: read(path)?,
                });
            }
        }
        let tree = vibe_dialect::source_tree(directory, area, node_rows, files);
        let lowered = recipe.lower(&tree);
        let rendered = vibe_dialect::render_tree(recipe.id(), directory, &tree, &lowered);
        let derived: BTreeMap<String, &[u8]> = rendered
            .iter()
            .map(|file| (format!("{mount}/{}", file.path), file.bytes.as_slice()))
            .collect();
        if carried.contains(manifest_path.as_str()) {
            let bytes = read(&manifest_path)?;
            let parsed = std::str::from_utf8(&bytes)
                .ok()
                .and_then(|text| LoweredManifest::parse(text).ok());
            if let Some(parsed) = parsed.filter(|parsed| {
                parsed.recipe == recipe.id().to_string()
                    && parsed.converter_recipe == vibe_specdoc::CONVERTER_RECIPE
            }) {
                let paths: BTreeSet<&str> = carried
                    .iter()
                    .copied()
                    .chain(derived.keys().map(String::as_str))
                    .collect();
                for path in paths {
                    let carried_bytes = if carried.contains(path) {
                        Some(read(path)?)
                    } else {
                        None
                    };
                    if carried_bytes.as_deref() != derived.get(path).copied() {
                        return Err(refused(
                            root,
                            format!(
                                "carried-mirror-mismatch: the package carries a lowered tree `{mount}` from the recipe `{}` that differs from the tree this vibe derives, first at `{path}`; publish the package with a current mirror or without one; violates REQ spec://org.vibevm.core/vibevm/common/PROP-081#CARRIED-MIRROR-UNTRUSTED",
                                parsed.recipe
                            ),
                        ));
                    }
                }
            }
        }
        let node_path = |file: &str| {
            if directory == "." {
                file.to_string()
            } else {
                format!("{directory}/{file}")
            }
        };
        for file in rendered {
            let source = if file.path == LOWERED_MANIFEST_FILE {
                if directory == "." {
                    "vibe.toml".to_string()
                } else {
                    directory.to_string()
                }
            } else {
                let document = file.path.strip_suffix(".xml").unwrap_or(&file.path);
                lowered
                    .documents
                    .iter()
                    .find(|lowered_document| lowered_document.path == document)
                    .map_or_else(|| directory.to_string(), |found| node_path(&found.source))
            };
            lowering.outputs.push(LoweredOutput {
                path: format!("{mount}/{}", file.path),
                bytes: file.bytes,
                source,
            });
        }
    }
    Ok(lowering)
}

/// Whether the lowered trees of the slot at `slot` are current for this vibe
/// (PROP-081 #SLOT-CURRENCY): for every dialect row of the slot's `vibe.toml`
/// the slot holds `<mount directory>/LOWERED.toml`, it parses, and its
/// `recipe`, `converter_recipe` and `source_directory` are this vibe's recipe
/// id, `vibe_specdoc::CONVERTER_RECIPE` and the row's `directory`. A slot
/// without `vibe.toml`, or whose manifest has no dialect row, is current; a
/// `vibe.toml` that does not parse is not, nor is a row no recipe reads.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#SLOT-CURRENCY")]
pub fn lowered_trees_are_current(slot: &Path) -> bool {
    let text = match std::fs::read_to_string(slot.join(vibe_core::manifest::Manifest::FILENAME)) {
        Ok(text) => text,
        Err(error) => return error.kind() == std::io::ErrorKind::NotFound,
    };
    let Ok(manifest) = vibe_core::manifest::Manifest::parse_str(&text) else {
        return false;
    };
    vibe_core::manifest::dialect_rows(&manifest)
        .into_iter()
        .all(|(row, source)| {
            let Some(recipe) = vibe_dialect::recipe(&source.dialect, &source.edition) else {
                return false;
            };
            let path = slot
                .join(mount_directory(&source.mount))
                .join(LOWERED_MANIFEST_FILE);
            std::fs::read_to_string(path)
                .ok()
                .and_then(|text| LoweredManifest::parse(&text).ok())
                .is_some_and(|tree| {
                    tree.recipe == recipe.id().to_string()
                        && tree.converter_recipe == vibe_specdoc::CONVERTER_RECIPE
                        && tree.source_directory == row.selector().path()
                })
        })
}
