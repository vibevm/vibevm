//! Inventory admitted native sections without comparing releases.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-CLASSIFICATIONS");

use super::{AnchorState, Release};
use anyhow::{Context, Result, bail, ensure};
use specmark::spec;
use std::collections::{BTreeSet, btree_map::Entry};
use std::path::Path;
use vibe_core::manifest::{
    LockedPackage, Manifest, PackageMeta, SelectedSource, SourceInterpretation, in_mount_directory,
};
use vibe_core::{PackageKind, layout};
use vibe_spec::source_policy::{
    PackagePolicyObservation, PackageSourceMode, observe_package_policy,
};
use vibe_spec::{FileResolver, InstalledSourceExpectation};
use vibe_specdoc::{Vocabulary, doc::SpecDoc};
use vibe_workspace::vibedeps;

fn release(package: &PackageMeta) -> Release {
    Release {
        coordinate: format!("{}/{}", package.group, package.name),
        version: package.version.clone(),
        anchors: Default::default(),
    }
}

pub(super) fn insert_document(release: &mut Release, path: &str, doc: &SpecDoc) -> Result<()> {
    let prefix = vibe_facts::address_prefix(&release.coordinate, path)?;
    for unit in vibe_facts::units::collect_units(doc, &prefix, path) {
        match release.anchors.entry(unit.address) {
            Entry::Occupied(e) => bail!("duplicate public section: {}", e.key()),
            Entry::Vacant(e) => {
                e.insert(match unit.tombstone {
                    Some(tombstone) => AnchorState::Void(tombstone.heir),
                    None => AnchorState::Live(unit.kind),
                });
            }
        }
    }
    Ok(())
}

fn insert_bytes(
    release: &mut Release,
    kind: PackageKind,
    path: &str,
    media: &str,
    bytes: &[u8],
) -> Result<()> {
    let text = std::str::from_utf8(bytes).with_context(|| format!("reading {path}"))?;
    let doc = match media {
        "application/xml" => vibe_specdoc::from_xml_with(
            text,
            if kind == PackageKind::Doc {
                Vocabulary::Doc
            } else {
                Vocabulary::Spec
            },
        ),
        "text/markdown" => vibe_specdoc::from_markdown(text),
        _ => bail!("unsupported native media {media} at {path}"),
    }
    .with_context(|| format!("parsing {path}"))?;
    insert_document(release, path, &doc)
}

fn baseline(manifest: &Manifest, path: &Path) -> bool {
    if manifest
        .skills
        .iter()
        .any(|skill| skill.source.is_none() && path.starts_with(&skill.path))
    {
        return false;
    }
    let below = path
        .strip_prefix(layout::vibespecs_root())
        .or_else(|_| path.strip_prefix(layout::LEGACY_SPECS_DIR));
    if let Ok(rel) = below
        && layout::is_generated_boot_output(&layout::current_specs_root().join(rel))
    {
        return false;
    }
    let namespace = below.unwrap_or(path);
    ![
        vibe_core::manifest::change::CHANGES_DIR,
        "archive",
        "archives",
        "closed",
    ]
    .iter()
    .any(|dir| namespace.starts_with(dir))
        && !path
            .iter()
            .any(|component| component == layout::VIBEDEPS_DIR || component == ".git")
}

fn legacy(
    root: &Path,
    manifest: &Manifest,
    policy: &PackagePolicyObservation,
    release: &mut Release,
) -> Result<()> {
    let mut specs = root.join(layout::vibespecs_root());
    if !specs.try_exists()? {
        specs = root.join(layout::LEGACY_SPECS_DIR);
    }
    if !specs.try_exists()? {
        return Ok(());
    }
    ensure!(
        specs.symlink_metadata()?.is_dir(),
        "invalid specs directory: {}",
        specs.display()
    );
    let package = manifest.require_package()?;
    let rows = package.sources.as_deref().unwrap_or_default();
    let mut documents = BTreeSet::new();
    for entry in walkdir::WalkDir::new(&specs)
        .follow_root_links(false)
        .into_iter()
        .filter_entry(|e| {
            e.path().strip_prefix(root).is_ok_and(|rel| {
                baseline(manifest, rel)
                    && !in_mount_directory(rows, &vibe_core::machine_json_path(rel))
            })
        })
    {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type().is_dir() || !vibe_specdoc::is_spec_source(path) {
            continue;
        }
        let rel = path
            .strip_prefix(root)?
            .to_str()
            .context("non-UTF-8 spec path")?
            .replace(std::path::MAIN_SEPARATOR, "/");
        ensure!(
            documents.insert(vibe_spec::canonical_doc_path(&rel)),
            "ambiguous native document: {rel}"
        );
        let bytes = policy
            .read_source_bytes(&rel)?
            .with_context(|| format!("missing native document: {rel}"))?;
        let media = if rel.ends_with(".xml") {
            "application/xml"
        } else {
            "text/markdown"
        };
        insert_bytes(release, package.kind, &rel, media, &bytes)?;
    }
    Ok(())
}

fn package_at(root: &Path, policy: &PackagePolicyObservation) -> Result<Manifest> {
    let manifest = Manifest::read(root.join(Manifest::FILENAME))?;
    ensure!(
        policy.manifest() == Some(&manifest),
        "package manifest changed during inventory"
    );
    Ok(manifest)
}

/// Capture the original package's own baseline, respecting an explicit empty policy.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-CLASSIFICATIONS")]
pub fn inventory(root: &Path) -> Result<Release> {
    let policy = observe_package_policy(root)?;
    ensure!(
        !policy.materialized_record_present()?
            && !root
                .canonicalize()?
                .iter()
                .any(|part| part == layout::VIBEDEPS_DIR),
        "installed package requires independent slot selection"
    );
    let manifest = package_at(root, &policy)?;
    let package = manifest.require_package()?;
    let mut release = release(package);
    match policy.mode() {
        PackageSourceMode::MissingManifest => bail!("package manifest missing"),
        PackageSourceMode::Legacy => legacy(root, &manifest, &policy, &mut release)?,
        PackageSourceMode::ExplicitEmpty => (),
        PackageSourceMode::Explicit => {
            let captured = policy
                .capture_native_inventory(&release.coordinate, SourceInterpretation::VibeSpec)?;
            for row in captured.resources() {
                let path = row.relative();
                if !baseline(&manifest, Path::new(path)) {
                    continue;
                }
                let SelectedSource::Descriptor { descriptor, .. } = package
                    .select_source(path)
                    .map_err(|e| anyhow::anyhow!("invalid native path {path}: {e:?}"))?
                else {
                    bail!("missing native descriptor: {path}");
                };
                insert_bytes(
                    &mut release,
                    package.kind,
                    path,
                    descriptor.media(),
                    row.bytes(),
                )?;
            }
            policy.recheck_host_inventory(&captured)?;
        }
    }
    super::lowered::insert_baselines(&mut release, &manifest, |path| {
        policy
            .read_source_bytes(path)?
            .context("published file missing")
    })?;
    policy.recheck_unchanged()?;
    Ok(release)
}

/// Capture declared installed output using the independent lock row and bound resolver.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-CLASSIFICATIONS")]
pub fn inventory_installed(resolver: &FileResolver, locked: &LockedPackage) -> Result<Release> {
    let (group, name) = (locked.group.as_str(), locked.name.as_str());
    let binding = resolver.installed_source_binding(group, name)?;
    let expected = binding.expectation();
    ensure!(
        expected.group == locked.group
            && expected.name == name
            && expected.version == locked.version.to_string()
            && expected.source_hash == locked.content_hash
            && expected.kind == locked.kind,
        "installed binding differs from locked package"
    );
    let manifest = binding.manifest().context("missing bound manifest")?;
    let package = manifest.require_package()?;
    let mut release = release(package);
    for row in binding.outputs() {
        if row.interpretation != Some(SourceInterpretation::VibeSpec)
            || !baseline(manifest, Path::new(&row.source_path))
            || in_mount_directory(
                package.sources.as_deref().unwrap_or_default(),
                &row.source_path,
            )
        {
            continue;
        }
        let bytes = resolver.read_installed_source(group, name, &row.source_path, None)?;
        insert_bytes(
            &mut release,
            package.kind,
            &row.source_path,
            &row.media,
            &bytes,
        )?;
    }
    super::lowered::insert_baselines(&mut release, manifest, |path| {
        Ok(resolver.read_installed_source(group, name, path, None)?)
    })?;
    resolver.recheck_installed_package(group, name)?;
    Ok(release)
}

/// Capture a legacy versioned slot only after workspace validation confirms no declared binding is required.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-089#COMPAT-CLASSIFICATIONS")]
pub fn inventory_legacy_slot(workspace: &Path, locked: &LockedPackage) -> Result<Release> {
    ensure!(
        !locked.materialization.is_in_place(),
        "expected a versioned package slot"
    );
    let project = vibe_safefs::Project::open(workspace)?;
    let relative = vibedeps::slot_rel_path(&locked.group, locked.name.as_str(), &locked.version);
    let slot = project.dir(&relative.split('/').collect::<Vec<_>>(), false)?;
    let policy = observe_package_policy(slot.path())?;
    let manifest = package_at(slot.path(), &policy)?;
    let package = manifest.require_package()?;
    ensure!(
        policy.mode() == PackageSourceMode::Legacy
            && package.group == locked.group
            && package.name == locked.name.as_str()
            && package.version == locked.version
            && package.kind == locked.kind,
        "not the locked legacy package"
    );
    let expected = InstalledSourceExpectation {
        group: locked.group.clone(),
        name: locked.name.to_string(),
        version: locked.version.to_string(),
        kind: locked.kind,
        source_hash: locked.content_hash.clone(),
        materialized_format: Default::default(),
    };
    let check = || -> Result<()> {
        policy.recheck_in(&project, &slot)?;
        ensure!(
            vibedeps::prepare_declared_query_read(&project, &slot, &relative, &expected)?.is_none(),
            "declared slot requires installed binding"
        );
        Ok(())
    };
    check()?;
    let mut release = release(package);
    legacy(slot.path(), &manifest, &policy, &mut release)?;
    check()?;
    Ok(release)
}
