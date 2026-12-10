//! Opt-in successor inventory; the v1 tree never opens these documents.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#TREE-RENAMED-ANCHORS");

mod legacy_xml;

use super::{PackageTree, model::RenamedAnchor};
use crate::vibedeps;
use anyhow::{Context, Result, bail, ensure};
use std::{collections::BTreeSet, path::Path, sync::Arc};
use vibe_core::{
    layout, machine_json_path,
    manifest::{
        Lockfile, Manifest, SelectedSource, SourceDescriptor, SourceInterpretation, dialect_rows,
        in_mount_directory, mount_directory, select_source_rows,
    },
};
use vibe_dialect::{LOWERED_MANIFEST_FILE, LoweredManifest, Space};
use vibe_safefs::{ChildKind, Pinned, Project};
use vibe_spec::{
    FileResolver, InstalledSourceExpectation, SelectedPackage, SelfCoordinate,
    source_policy::{PackageSourceMode, observe_package_policy, observe_package_policy_in},
};

/// Populate successor rows from the project's original sources and its selected installed slots.
/// ```no_run
/// # fn example(root: &std::path::Path) -> anyhow::Result<()> {
/// let mut tree = vibe_workspace::tree::build_tree(root)?;
/// vibe_workspace::tree::v2::enrich_boot(root, &mut tree)?;
/// # Ok(()) }
/// ```
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-089#TREE-RENAMED-ANCHORS")]
pub fn enrich_boot(root: &Path, tree: &mut PackageTree) -> Result<()> {
    enrich_boot_anchored(root, tree, None)
}
/// Populate inventory using the active checkout’s private lowered mirrors.
pub fn enrich_boot_anchored(
    root: &Path,
    tree: &mut PackageTree,
    bound_target: Option<&Path>,
) -> Result<()> {
    let project = Arc::new(Project::open(root)?);
    let root = project.root_path();
    let host = observe_package_policy(root)?;
    let manifest = host.manifest().context("missing project manifest")?;
    let node = manifest.consumer_node().context("missing project node")?;
    let coord = node.coordinate();
    ensure!(
        coord == tree.project.self_coord,
        "project coordinate changed"
    );
    let index = &tree.boot.index_md.entries;
    let mut boot: BTreeSet<_> = index.iter().map(|e| root.join(&e.path)).collect();
    if let Some(lane) = &tree.boot.static_md {
        boot.extend(lane.contributions.iter().map(|c| root.join(&c.source_path)));
    }
    let mut rows = Vec::new();
    let mut scan = Scan {
        coordinate: &coord,
        bound_target,
        root,
        manifest,
        sources: host.source_rows().unwrap_or_default(),
        boot: &boot,
        rows: &mut rows,
    };
    let read = |p: &str| {
        host.read_source_bytes(p)?
            .with_context(|| format!("missing document: {p}"))
    };
    match host.mode() {
        PackageSourceMode::Explicit => {
            let inventory =
                host.capture_native_inventory(&coord, SourceInterpretation::VibeSpec)?;
            for row in inventory.resources() {
                let path = row.relative();
                if scan.native(path) {
                    let SelectedSource::Descriptor { descriptor, .. } =
                        select_source_rows(&coord, scan.sources, path)
                            .map_err(|e| anyhow::anyhow!("{path}: {e:?}"))?
                    else {
                        bail!("no native descriptor: {path}")
                    };
                    scan.document(
                        path,
                        descriptor.media(),
                        row.bytes(),
                        DocumentPolicy::Strict,
                    )?;
                }
            }
            host.recheck_host_inventory(&inventory)?;
        }
        PackageSourceMode::Legacy => scan.legacy(&project, &project.root_dir()?)?,
        PackageSourceMode::ExplicitEmpty => (),
        PackageSourceMode::MissingManifest => bail!("missing project manifest"),
    }
    scan.lowered(read)?;
    let lock = project.read_source_bytes(Lockfile::FILENAME)?;
    if let Some(bytes) = &lock {
        let locked = Lockfile::parse_str(std::str::from_utf8(bytes)?)?;
        installed(&project, locked, node, &boot, &mut rows)?;
    }
    host.recheck_unchanged()?;
    ensure!(
        lock == project.read_source_bytes(Lockfile::FILENAME)?,
        "lock changed during inventory"
    );
    rows.sort_by(|a, b| (&a.old_uri, &a.document).cmp(&(&b.old_uri, &b.document)));
    tree.boot.renamed_anchors = rows;
    Ok(())
}

/// Serialize an enriched tree using the v2 wire schema, retaining the v1 fields.
/// ```no_run
/// # fn example(root: &std::path::Path) -> anyhow::Result<()> {
/// let mut tree = vibe_workspace::tree::build_tree(root)?;
/// vibe_workspace::tree::v2::enrich_boot(root, &mut tree)?;
/// let report = vibe_workspace::tree::v2::json_v2(&tree)?;
/// assert_eq!(report["schema_version"], 2);
/// # Ok(()) }
/// ```
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-089#TREE-SCHEMA-STAYS-V1")]
pub fn json_v2(tree: &PackageTree) -> Result<serde_json::Value> {
    let mut doc = serde_json::to_value(tree)?;
    doc["schema_version"] = 2.into();
    doc["boot"]["renamed_anchors"] = serde_json::to_value(&tree.boot.renamed_anchors)?;
    if let Some(lane) = &tree.boot.static_md {
        let rows = doc["boot"]["static_md"]["contributions"]
            .as_array_mut()
            .context("missing serialized static contributions")?;
        // Both sequences come from the same lane; serialization preserves its order.
        for (row, contribution) in rows.iter_mut().zip(&lane.contributions) {
            row["content_sha256"] = contribution.content_sha256.as_str().into();
            row["hash12"] = contribution.hash12.as_str().into();
        }
    }
    Ok(doc)
}

fn installed(
    project: &Arc<Project>,
    locked: Lockfile,
    node: vibe_core::manifest::ConsumerNode,
    boot: &BTreeSet<std::path::PathBuf>,
    rows: &mut Vec<RenamedAnchor>,
) -> Result<()> {
    let root = project.root_path();
    let mut world = std::collections::BTreeMap::new();
    let mut slots = Vec::new();
    for p in &locked.packages {
        let rel = if p.materialization.is_in_place() {
            vibedeps::in_place_slot_rel_path(&p.group, &p.name)
        } else {
            vibedeps::slot_rel_path(&p.group, &p.name, &p.version)
        };
        world.insert(
            (p.group.to_string(), p.name.to_string()),
            SelectedPackage::new(p.version.to_string(), root.join(&rel)),
        );
        if let Some(slot) = project.dir_if_present(&rel.split('/').collect::<Vec<_>>())? {
            slots.push((p, rel, slot));
        }
    }
    let resolver = FileResolver::with_selected_world(
        root,
        root,
        world,
        SelfCoordinate::new(node.group.map(|g| g.to_string()), node.name),
    );
    for (p, rel, slot) in slots {
        let policy = observe_package_policy_in(project, &slot)?;
        let manifest = policy.manifest().context("missing installed manifest")?;
        let package = manifest.require_package()?;
        ensure!(
            package.group == p.group
                && package.name == p.name.as_str()
                && package.version == p.version
                && package.kind == p.kind,
            "installed identity differs from lock: {rel}"
        );
        let coord = format!("{}/{}", p.group, p.name);
        let mut scan = Scan {
            coordinate: &coord,
            bound_target: None,
            root: slot.path(),
            manifest,
            sources: policy.source_rows().unwrap_or_default(),
            boot,
            rows,
        };
        let declared = package.has_explicit_source_policy();
        let binding = if p.materialization.is_in_place() {
            ensure!(
                !declared,
                "declared in-place source has no installed binding: {rel}"
            );
            None
        } else {
            let format = match (declared, node.spec_format) {
                (true, None) => {
                    vibe_core::user_config::UserConfig::load()?
                        .install
                        .spec_format
                }
                (_, pin) => pin,
            };
            let expected = InstalledSourceExpectation {
                kind: p.kind,
                group: p.group.clone(),
                name: p.name.to_string(),
                version: p.version.to_string(),
                source_hash: p.content_hash.clone(),
                materialized_format: format.unwrap_or_default(),
            };
            vibedeps::prepare_declared_query_read(project, &slot, &rel, &expected)?
        };
        if let Some(binding) = binding {
            let bound = resolver.clone().with_installed_source_bindings(
                project.clone(),
                vec![binding],
                None,
            )?;
            let read = |path: &str| {
                Ok(bound.read_installed_source(p.group.as_str(), &p.name, path, None)?)
            };
            for row in bound
                .installed_source_binding(p.group.as_str(), &p.name)?
                .outputs()
            {
                if row.interpretation == Some(SourceInterpretation::VibeSpec)
                    && scan.native(&row.source_path)
                    && !boot.contains(&slot.join(&row.output_path))
                {
                    scan.document(
                        &row.source_path,
                        &row.media,
                        &read(&row.source_path)?,
                        DocumentPolicy::Strict,
                    )?;
                }
            }
            scan.lowered(read)?;
            bound.recheck_installed_package(p.group.as_str(), &p.name)?;
        } else {
            ensure!(!declared, "missing declared binding: {rel}");
            scan.legacy(project, &slot)?;
            scan.lowered(|p| {
                project
                    .read_source_bytes_in(&slot, p)?
                    .with_context(|| format!("missing published resource: {p}"))
            })?;
        }
        policy.recheck_in(project, &slot)?;
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DocumentPolicy {
    Strict,
    Legacy,
}

struct Scan<'a> {
    bound_target: Option<&'a Path>,
    coordinate: &'a str,
    root: &'a Path,
    manifest: &'a Manifest,
    sources: &'a [SourceDescriptor],
    boot: &'a BTreeSet<std::path::PathBuf>,
    rows: &'a mut Vec<RenamedAnchor>,
}

impl Scan<'_> {
    fn native(&self, path: &str) -> bool {
        let rel = Path::new(path);
        let namespace = rel
            .strip_prefix(layout::vibespecs_root())
            .or_else(|_| rel.strip_prefix(layout::LEGACY_SPECS_DIR))
            .ok();
        if namespace.is_some_and(|ns| ns.starts_with("skills") || ns.starts_with("agents"))
            || self
                .manifest
                .skills
                .iter()
                .any(|skill| rel.starts_with(&skill.path))
        {
            return false;
        }
        let namespace = namespace.unwrap_or(rel);
        !["boot", "changes", "archive", "archives", "closed"]
            .iter()
            .any(|dir| namespace.starts_with(dir))
            && !path.split('/').any(|s| {
                s.starts_with('.')
                    || matches!(
                        s,
                        "vibedeps" | "vibefacts" | "vibepacks" | "target" | "node_modules"
                    )
            })
            && !in_mount_directory(self.sources, path)
            && !self.boot.contains(&self.root.join(rel))
            && !self
                .manifest
                .boot_snippet
                .iter()
                .any(|b| b.source == rel || b.fragments.iter().any(|f| f.source == rel))
    }

    fn document(
        &mut self,
        path: &str,
        media: &str,
        bytes: &[u8],
        policy: DocumentPolicy,
    ) -> Result<()> {
        let text = std::str::from_utf8(bytes).with_context(|| format!("reading {path}"))?;
        let parsed = match media {
            "application/xml" => vibe_specdoc::from_xml(text),
            "text/markdown" => vibe_specdoc::from_markdown(text),
            _ => bail!("unsupported native media {media}: {path}"),
        };
        let prefix = vibe_facts::address_prefix(self.coordinate, path)?;
        let doc = match parsed {
            Err(strict_err) if policy == DocumentPolicy::Legacy && media == "application/xml" => {
                let rows = legacy_xml::renames(text, &prefix)
                    .map_err(|_| strict_err)
                    .with_context(|| format!("parsing {path}"))?;
                self.rows.extend(rows);
                return Ok(());
            }
            parsed => parsed.with_context(|| format!("parsing {path}"))?,
        };
        for unit in vibe_facts::units::collect_units(&doc, &prefix, path) {
            if let Some(heir_uri) = unit.tombstone.and_then(|t| t.heir) {
                self.rows.push(RenamedAnchor {
                    old_uri: unit.address,
                    heir_uri,
                    document: prefix.trim_end_matches('#').to_owned(),
                });
            }
        }
        Ok(())
    }

    fn legacy(&mut self, project: &Project, owner: &Pinned) -> Result<()> {
        let mut pending = Vec::new();
        for prefix in [
            machine_json_path(&layout::vibespecs_root()),
            layout::LEGACY_SPECS_DIR.to_string(),
        ] {
            let relative = owner
                .path()
                .strip_prefix(project.root_path())?
                .join(&prefix);
            let rel = machine_json_path(&relative);
            if let Some(dir) = project.dir_if_present(&rel.split('/').collect::<Vec<_>>())? {
                pending.push((prefix, dir));
                break;
            }
        }
        while let Some((prefix, dir)) = pending.pop() {
            if dir.child_kind(LOWERED_MANIFEST_FILE)?.is_some()
                || dir.child_kind(layout::SLOT_RECORD_FILENAME)?.is_some()
            {
                continue;
            }
            for name in project.child_names(&dir)? {
                let path = format!("{prefix}/{name}");
                if !self.native(&path) {
                    continue;
                }
                match dir.child_kind(&name)? {
                    Some(ChildKind::Directory) => pending.push((path, dir.open_child(&name)?)),
                    Some(ChildKind::Regular) if vibe_specdoc::is_spec_source(Path::new(&path)) => {
                        let bytes = project
                            .read_source_bytes_in(&dir, &name)?
                            .with_context(|| format!("missing document: {path}"))?;
                        let media = if path.ends_with(".xml") {
                            "application/xml"
                        } else {
                            "text/markdown"
                        };
                        self.document(&path, media, &bytes, DocumentPolicy::Legacy)?;
                    }
                    _ => (),
                }
            }
        }
        Ok(())
    }

    fn lowered(&mut self, read: impl Fn(&str) -> Result<Vec<u8>>) -> Result<()> {
        for (row, source) in dialect_rows(self.manifest) {
            let mount = if row.anchor() == vibe_core::manifest::SourceAnchor::Target {
                let target = self
                    .bound_target
                    .context("anchor = target requires a bound checkout")?;
                let key = crate::user_project::stealth::checkout_key(target)?;
                vibe_core::manifest::target_mirror_directory(&key, &source.mount)
            } else {
                mount_directory(&source.mount)
            };
            let path = format!("{mount}/{LOWERED_MANIFEST_FILE}");
            let bytes = read(&path).with_context(|| format!("reading {path}"))?;
            let tree = LoweredManifest::parse(std::str::from_utf8(&bytes)?)
                .with_context(|| format!("parsing {path}"))?;
            ensure!(
                tree.source_directory == row.selector().path()
                    && tree
                        .recipe
                        .split_once('#')
                        .is_some_and(|(recipe, _)| recipe
                            == format!("{}/{}", source.dialect, source.edition)),
                "lowered manifest differs from declaration: {path}"
            );
            for doc in tree
                .documents
                .into_iter()
                .filter(|d| d.space == Space::Baseline)
            {
                ensure!(
                    vibe_dialect::openspec::is_document_path(&doc.path),
                    "invalid lowered path in {path}"
                );
                let xml = format!("{mount}/{}.xml", doc.path);
                let bytes = read(&xml)?;
                ensure!(
                    doc.output_sha256 == format!("sha256:{}", vibedeps::sha256_bytes(&bytes)),
                    "lowered output differs from manifest: {xml}"
                );
                let logical = format!("{}/{}.xml", mount_directory(&source.mount), doc.path);
                self.document(&logical, "application/xml", &bytes, DocumentPolicy::Strict)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
