//! Logical addresses of fresh dialect mirrors, never addresses of the physical cache.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#UNIFIED-SPECDOC-IN-DIALECTS");
use super::{Origin, WhereHit};
use anyhow::Result;
use std::{collections::BTreeSet, path::Path};
use vibe_core::{
    machine_json_path,
    manifest::{SourceAnchor, dialect_rows, mount_directory, target_mirror_directory},
};
use vibe_dialect::{LOWERED_MANIFEST_FILE, LoweredDocument, render_tree};
use vibe_safefs::Project;

fn visit(
    root: &Path,
    target: Option<&Path>,
    targets_only: bool,
    query: Option<&str>,
    mut emit: impl FnMut(&LoweredDocument, &str, &Origin),
) -> Result<()> {
    let Some(manifest) = super::sources::manifest(root) else {
        return Ok(());
    };
    let Some(node) = manifest.consumer_node() else {
        return Ok(());
    };
    let coord = node.coordinate();
    let rows = match &manifest.package {
        Some(p) => p.sources.as_deref(),
        None => manifest.project.as_ref().and_then(|p| p.sources.as_deref()),
    }
    .unwrap_or_default();
    let project = Project::open(root)?;
    for (row, source) in dialect_rows(&manifest) {
        let logical = format!("spec://{coord}/{}/", source.mount);
        if query.is_some_and(|q| q.starts_with("spec://") && !q.starts_with(&logical)) {
            continue;
        }
        let (base, mount) = match row.anchor() {
            SourceAnchor::Target => {
                let Some(target) = target else { continue };
                (
                    target,
                    target_mirror_directory(
                        &crate::user_project::stealth::checkout_key(target)?,
                        &source.mount,
                    ),
                )
            }
            SourceAnchor::Project if targets_only => continue,
            SourceAnchor::Project => (root, mount_directory(&source.mount)),
        };
        let record = format!("{mount}/{LOWERED_MANIFEST_FILE}");
        let Some(record_bytes) = project.read_source_bytes_bounded(&record, 32 * 1024 * 1024)?
        else {
            continue;
        };
        let tree = vibe_facts::capture_dialect_row(root, target, row, rows)?;
        let Some(recipe) = vibe_dialect::recipe(&source.dialect, &source.edition) else {
            continue;
        };
        let lowered = recipe.lower(&tree);
        // Reproducing the manifest binds its source digests, recipe and unit metadata
        // to this capture. Compare the output bytes too: a valid record alone is insufficient.
        let rendered = render_tree(recipe.id(), row.selector().path(), &tree, &lowered);
        if !rendered
            .iter()
            .any(|f| f.path == LOWERED_MANIFEST_FILE && f.bytes == record_bytes)
        {
            continue;
        }
        for doc in &lowered.documents {
            let xml = format!("{}.xml", doc.path);
            let prefix = vibe_facts::address_prefix(&coord, &format!("{}/{xml}", source.mount))?;
            if query.is_some_and(|q| q.starts_with("spec://") && !q.starts_with(&prefix)) {
                continue;
            }
            let Some(expected) = rendered.iter().find(|f| f.path == xml) else {
                continue;
            };
            if project
                .read_source_bytes_bounded(&format!("{mount}/{xml}"), 32 * 1024 * 1024)?
                .as_deref()
                != Some(expected.bytes.as_slice())
            {
                continue;
            }
            let path = if row.selector().path() == "." {
                base.join(&doc.source)
            } else {
                base.join(row.selector().path()).join(&doc.source)
            };
            let owner = Origin {
                package: Some(coord.clone()),
                version: manifest
                    .package
                    .as_ref()
                    .map(|p| p.version.to_string())
                    .or_else(|| manifest.project.as_ref().map(|p| p.version.clone())),
                layer: Some("project".into()),
                editable_source_path: Some(machine_json_path(&path)),
            };
            emit(doc, &prefix, &owner);
        }
    }
    Ok(())
}
fn origin_hits(
    doc: &LoweredDocument,
    prefix: &str,
    owner: &Origin,
    query: &str,
    hits: &mut Vec<WhereHit>,
) {
    for (id, start, end) in doc
        .units
        .iter()
        .map(|u| (&u.id, u.start_line, u.end_line))
        .chain(
            doc.fact_origins
                .iter()
                .map(|f| (&f.id, f.start_line, f.end_line)),
        )
    {
        let uri = format!("{prefix}{id}");
        if query == uri || query.strip_prefix('#') == Some(id.as_str()) {
            let mut hit = WhereHit::code_edge(uri, owner, id);
            hit.authored_lines = Some((start, end));
            hits.push(hit);
        }
    }
}
pub(super) fn hits(root: &Path, target: Option<&Path>, query: &str) -> Result<Vec<WhereHit>> {
    let mut hits = Vec::new();
    visit(root, target, false, Some(query), |doc, prefix, owner| {
        origin_hits(doc, prefix, owner, query, &mut hits)
    })?;
    Ok(hits)
}
/// Coverage addresses from the selected checkout's verified target mirrors only.
pub fn target_mirror_addresses(root: &Path, target: &Path) -> Result<BTreeSet<String>> {
    let mut addresses = BTreeSet::new();
    visit(root, Some(target), true, None, |doc, prefix, _| {
        addresses.extend(
            vibe_facts::collect_units(&doc.doc, prefix, &doc.path)
                .into_iter()
                .map(|u| u.address),
        );
        addresses.extend(
            vibe_facts::authored_facts(&doc.doc, prefix)
                .into_iter()
                .map(|f| f.address),
        );
    })?;
    Ok(addresses)
}

#[cfg(test)]
#[test]
fn where_hit_populates_fact_origin_authored_lines_per_hit() {
    let recipe = vibe_dialect::recipe("openspec", "2.2").unwrap();
    let tree=vibe_dialect::SourceTree{files:vec![vibe_dialect::SourceFile{path:"specs/session/spec.md".into(),bytes:b"# Session\n\n## Purpose\n\nLong enough to describe session behavior without any doubt or ambiguity.\n\n## Requirements\n".to_vec()}]};
    let mut doc = recipe.lower(&tree).documents.remove(0);
    doc.fact_origins.push(vibe_dialect::DialectFactOrigin {
        id: "BODY".into(),
        start_line: 17,
        end_line: 19,
    });
    let mut hits = Vec::new();
    origin_hits(
        &doc,
        "spec://org.acme/demo/openspec/session#",
        &Origin::default(),
        "#BODY",
        &mut hits,
    );
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].authored_lines, Some((17, 19)));
    assert_eq!(
        hits[0].spec_uri.as_deref(),
        Some("spec://org.acme/demo/openspec/session#BODY")
    );
}
