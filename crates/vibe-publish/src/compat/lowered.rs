//! Inventory a release's published lowered baseline, without consulting upstream sources.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-CLASSIFICATIONS");

use super::{Release, inventory::insert_document};
use anyhow::{Context, Result, ensure};
use specmark::spec;
use std::collections::BTreeSet;
use vibe_core::manifest::{Manifest, dialect_rows, mount_directory};
use vibe_dialect::{LOWERED_MANIFEST_FILE, LoweredManifest, Space};
use vibe_workspace::vibedeps::sha256_bytes;

#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-CLASSIFICATIONS")]
pub(super) fn insert_baselines(
    release: &mut Release,
    manifest: &Manifest,
    read: impl Fn(&str) -> Result<Vec<u8>>,
) -> Result<()> {
    for (row, source) in dialect_rows(manifest) {
        let mount = mount_directory(&source.mount);
        let path = format!("{mount}/{LOWERED_MANIFEST_FILE}");
        let bytes = read(&path).with_context(|| format!("reading {path}"))?;
        let tree = LoweredManifest::parse(std::str::from_utf8(&bytes)?)
            .with_context(|| format!("parsing {path}"))?;
        // Compare to the published edition, not the revision of the local converter.
        let edition = format!("{}/{}", source.dialect, source.edition);
        ensure!(
            tree.recipe
                .split_once('#')
                .is_some_and(|(id, _)| id == edition)
                && tree.source_directory == row.selector().path()
                && !tree.converter_recipe.is_empty(),
            "lowered manifest does not match the declared source: {path}"
        );
        let mut paths = BTreeSet::new();
        for document in tree.documents {
            ensure!(
                vibe_dialect::openspec::is_document_path(&document.path)
                    && paths.insert(document.path.to_ascii_lowercase()),
                "invalid or duplicate lowered document path in {path}: {}",
                document.path
            );
            // Provenance is a relative path, not another input to the inspector.
            vibe_safefs::split_relative(&document.source)
                .with_context(|| format!("invalid source path in {path}: {}", document.source))?;
            if document.space != Space::Baseline {
                continue;
            }
            let xml = format!("{mount}/{}.xml", document.path);
            let bytes = read(&xml).with_context(|| format!("reading {xml}"))?;
            ensure!(
                document.output_sha256 == format!("sha256:{}", sha256_bytes(&bytes)),
                "lowered output digest differs from {path}: {xml}"
            );
            let doc = vibe_specdoc::from_xml(std::str::from_utf8(&bytes)?)
                .with_context(|| format!("parsing {xml}"))?;
            insert_document(release, &xml, &doc)?;
        }
    }
    Ok(())
}
