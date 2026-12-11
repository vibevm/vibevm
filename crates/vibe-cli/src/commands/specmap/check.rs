//! Read-only specmap checks. Overlay mode compares addresses, never saved index bytes.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-DENOMINATOR");

use super::{Config, MAP_FILENAME, Manifest, carried_map, to_canonical_bytes};
use anyhow::{Context, Result, bail};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
use vibe_dialect::Severity;
use vibe_requirements::change::{
    self, Freshness, Named, WritablePreview,
    evaluation::{evaluate, live_anchor_ids},
};

type Delta = (BTreeMap<String, String>, BTreeSet<String>);

#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-COMMAND-AND-SPECMAP-OVERLAY"
)]
fn overlay(dir: &Path, id: &str) -> Result<Delta> {
    let selected = vibe_workspace::Workspace::discover_selected(dir)?;
    let read = change::read_dialect_changes(&selected)?;
    let native = match change::resolve(&read, id)? {
        Named::Native(_) => true,
        Named::Dialect(ch) => {
            let src = read.source_of(ch).context("missing dialect source")?;
            if vibe_dialect::patch_backend(&src.dialect, &src.edition).is_none() {
                if ch.diagnostics.iter().any(|d| d.severity == Severity::Error) {
                    bail!("{id}: invalid change: {:?}", ch.diagnostics);
                }
                let mut new = BTreeMap::new();
                let prefix = format!("{}/", ch.id);
                for doc in &src.lowered.documents {
                    if doc.path != ch.id && !doc.path.starts_with(&prefix) {
                        continue;
                    }
                    let base = format!("spec://{}/{}/{}", src.coordinate, ch.mount, doc.path);
                    for anchor in live_anchor_ids(&doc.doc)
                        .into_iter()
                        .chain(std::iter::once("root".into()))
                    {
                        new.insert(format!("{base}#{anchor}"), ch.id.clone());
                    }
                }
                return Ok((new, BTreeSet::new()));
            }
            false
        }
    };
    let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
    let held = evaluate(&selected, id, None, &today)?;
    let plan = &held.evaluation.plan;
    if plan
        .operations
        .iter()
        .any(|r| r.freshness != Freshness::Fresh)
    {
        bail!("{id}: stale or unpinned operation in --with-change preview");
    }
    if plan.refused()
        || plan
            .diagnostics
            .iter()
            .any(|d| d.severity == Severity::Error)
        || (native && held.evaluation.writable_preview != WritablePreview::CheckedOk)
    {
        bail!("{id}: fold refused: {:?}", plan.diagnostics);
    }
    Ok(held.anchor_delta())
}

/// Check a project or package without writing an index.
/// ```no_run
/// let _ = std::process::Command::new("vibe").args(["specmap", "--check"]);
/// ```
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-DENOMINATOR")]
pub(super) fn run(dir: &Path, change: Option<&str>) -> Result<()> {
    let cfg = Config::load(dir)?.context("specmap.toml disappeared")?;
    let manifest = Manifest::read(dir.join(Manifest::FILENAME))?;
    let map = specmap_core::index::build(dir, &cfg);
    let orphans = specmap_core::ratchet::orphans(dir, &map, &cfg);
    if !orphans.is_empty() {
        bail!("specmap: orphaned symbols: {orphans:#?}");
    }
    let (new, removed) = if let Some(id) = change {
        overlay(dir, id)?
    } else {
        let path = if manifest.package.is_some() {
            dir.join(MAP_FILENAME)
        } else {
            specmap_core::index::index_path(dir)
        };
        if path.is_file() {
            let bytes = match &manifest.package {
                Some(pkg) => to_canonical_bytes(&carried_map(dir, &cfg, pkg))?,
                None => to_canonical_bytes(&map)?,
            };
            if std::fs::read(&path)? != bytes.as_bytes() {
                bail!("{} is stale; run vibe specmap", path.display());
            }
        }
        Delta::default()
    };
    let nickname = format!("spec://{}/", cfg.namespace);
    let coordinate = manifest
        .consumer_node()
        .map(|n| format!("spec://{}/", n.coordinate()));
    // Use the longest matching prefix first when a nickname is also a group name.
    let mut prefixes = vec![nickname.as_str()];
    prefixes.extend(coordinate.as_deref());
    prefixes.sort_by_key(|s| std::cmp::Reverse(s.len()));
    let local = |uri: &str| {
        prefixes
            .iter()
            .find_map(|p| uri.strip_prefix(p).map(str::to_owned))
    };
    let carried: BTreeSet<_> = map.specUnits.iter().filter_map(|u| local(&u.uri)).collect();
    let new: BTreeMap<_, _> = new
        .into_iter()
        .filter_map(|(uri, op)| Some((local(&uri)?, op)))
        .collect();
    let removed: BTreeSet<_> = removed.iter().filter_map(|u| local(u)).collect();
    let mut blockers = 0;
    for edge in &map.edges {
        let Some(key) = local(&edge.uri) else {
            continue;
        };
        if let Some(op) = new.get(&key) {
            eprintln!(
                "{}:{}: pending-fold {} (change {}, operation {op})",
                edge.file,
                edge.line,
                edge.uri,
                change.unwrap_or_default()
            );
        } else if removed.contains(&key) || !carried.contains(&key) {
            blockers += 1;
            eprintln!(
                "{}:{}: unresolved local citation {}",
                edge.file, edge.line, edge.uri
            );
        }
    }
    if blockers != 0 {
        bail!("specmap resolve: {blockers} unresolved host edge(s)");
    }
    eprintln!("specmap: check passed");
    Ok(())
}
