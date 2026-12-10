specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use super::ProjectReport;
use anyhow::{Context as _, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
};
use vibe_core::{
    manifest::{LockedPackage, Lockfile, Manifest, Materialization, SpecFormat},
    storage::StorageConfig,
    user_config::{LinkingConfig, UserConfig, resolve_linking_mode},
};
use vibe_reflink::{
    CapabilityCache, LinkMode, LinkOptions, ensure_path_within_root, is_symlink_or_junction,
    link_file,
};
use vibe_workspace::{
    Workspace,
    boot_artifacts::build_node_prompt,
    system_prompt::hydrate::{PrefixHydrationReport, hydrate_boot_prefix},
    vibedeps::{self, cas},
};
use vibe_wt::{
    CliLinkMode,
    hydrate::{ProtectionManifest, collides},
};
// Validate the parent even for an absent leaf; a checkout may contain a
// tracked symlink where the adapter expects a writable local directory.
fn path(root: &Path, rel: &Path) -> Result<PathBuf> {
    let target = root.join(rel);
    ensure!(
        ensure_path_within_root(root, rel)? == target,
        "refusing redirected worktree path: {}",
        target.display()
    );
    Ok(target)
}
fn optional(path: &Path) -> Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(x) => Ok(Some(x)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| path.display().to_string()),
    }
}
pub(super) fn hydrate(
    src: Option<&Path>,
    dst: &Path,
    cli: Option<CliLinkMode>,
) -> Result<Option<ProjectReport>> {
    hydrate_protected(src, dst, cli, &ProtectionManifest::default())
}
pub(super) fn hydrate_protected(
    src: Option<&Path>,
    dst: &Path,
    cli: Option<CliLinkMode>,
    protected: &ProtectionManifest,
) -> Result<Option<ProjectReport>> {
    let manifest_path = path(dst, Path::new(Manifest::FILENAME))?;
    if !manifest_path.try_exists()? {
        use vibe_workspace::user_project::stealth;
        if src.is_some_and(stealth::has_managed_redirects)
            && let Some(settings) = vibe_core::settings::settings_dir().filter(|s| s.is_dir())
            && let Some(root) = stealth::resolve_stealth_override_for_path(&settings, dst)?
        {
            let names: Vec<_> = protected
                .iter()
                .filter_map(|p| p.iter().next()?.to_str())
                .collect();
            stealth::materialize_protected(
                &stealth::Repository::discover(dst)?,
                &root,
                false,
                &names,
            )?;
        }
        return Ok(None);
    }
    let manifest = Manifest::read(manifest_path)?;
    let mut cache = CapabilityCache::new();
    let local = Path::new(".vibe/settings.local.toml");
    let to = path(dst, local)?;
    if !collides(protected, local)
        && !to.try_exists()?
        && let Some(src) = src
    {
        let from = path(src, local)?;
        if from.try_exists()? {
            link_file(
                &from,
                &to,
                LinkOptions::with_link_mode(LinkMode::Copy),
                &cache,
            )?;
        }
    }
    #[derive(Deserialize, Default)]
    struct Settings {
        #[serde(default)]
        linking: LinkingConfig,
    }
    let settings: Settings = optional(&to)?
        .map(|b| Ok::<_, anyhow::Error>(toml::from_str(std::str::from_utf8(&b)?)?))
        .transpose()?
        .unwrap_or_default();
    let user = UserConfig::load_own()?;
    let mode = cas::linking_mode_from_choice(resolve_linking_mode(
        cli.map(|v| LinkMode::from(v).as_str().parse())
            .transpose()?,
        settings.linking.mode,
        manifest.linking.mode,
        user.linking.mode,
    ));
    let format = vibe_orchestrator::resolve_spec_format(&manifest, user.install.spec_format);
    let dependencies = hydrate_deps(src, dst, format, mode, &mut cache, protected)?;
    let complete = dependencies.unresolved.is_empty();
    use vibe_core::layout;
    let boot = layout::current_boot_dir();
    let blocked = |name: &str| collides(protected, &boot.join(name));
    let prefix_blocked = [
        layout::SYSTEM_MD,
        layout::SYSTEM_META_JSON,
        layout::AGENT_LANE_MD,
        "local",
    ]
    .into_iter()
    .any(blocked);
    let rebuild_blocked = prefix_blocked
        || [
            "INDEX.md",
            "STATIC.md",
            "STATIC.xml",
            layout::BOOT_GITIGNORE,
            layout::BOOT_ARTIFACTS_LOCK,
            ".vibe-boot-artifacts.transaction.toml",
            ".vibe-boot-artifacts.rollback.toml",
        ]
        .into_iter()
        .any(blocked)
        || ["CLAUDE.md", "AGENTS.md", "GEMINI.md"]
            .into_iter()
            .any(|f| collides(protected, Path::new(f)));
    let prefix = match src.filter(|_| complete && !prefix_blocked) {
        Some(src) => hydrate_boot_prefix(src, dst, mode, &mut cache)?,
        None => PrefixHydrationReport {
            needs_rebuild: true,
            ..Default::default()
        },
    };
    let mut rebuilt = false;
    if complete
        && !rebuild_blocked
        && prefix.needs_rebuild
        && path(dst, &vibe_core::layout::current_boot_system_template())?.is_file()
    {
        let ws = Workspace::discover(dst)?;
        ensure!(ws.root == dst, "worktree is not its own workspace root");
        build_node_prompt(&ws, ".")?;
        rebuilt = true;
    }
    Ok(Some(ProjectReport {
        prefix,
        rebuilt,
        dependencies,
    }))
}

#[derive(Default, Serialize)]
pub(super) struct DependencyReport {
    existing: usize,
    from_cas: usize,
    from_donor: usize,
    skipped_in_place: usize,
    pub unresolved: Vec<String>,
    pub hint: Option<&'static str>,
}

fn lock(root: &Path) -> Result<Option<Lockfile>> {
    let file = path(root, Path::new(Lockfile::FILENAME))?;
    if file.try_exists()? {
        Ok(Some(Lockfile::read(file)?))
    } else {
        Ok(None)
    }
}

struct Image<'a> {
    pkg: &'a LockedPackage,
    format: SpecFormat,
    overlay: Option<String>,
}
impl Image<'_> {
    fn recipe(&self) -> Option<&'static str> {
        self.format
            .is_transformed()
            .then_some(vibedeps::CONVERTER_RECIPE)
    }
    fn verify(&self, slot: &Path) -> Result<vibedeps::SlotRecord> {
        let meta = fs::symlink_metadata(slot)?;
        ensure!(
            !is_symlink_or_junction(&meta) && meta.is_dir(),
            "not a private directory"
        );
        let record_meta = fs::symlink_metadata(slot.join(vibedeps::SLOT_RECORD_FILENAME))?;
        ensure!(
            !is_symlink_or_junction(&record_meta) && record_meta.is_file(),
            "expected regular slot record"
        );
        let record = vibedeps::read_slot_record(slot).map_err(anyhow::Error::msg)?;
        ensure!(
            record.source_hash == self.pkg.content_hash
                && record.spec_format == self.format
                && record.converter_recipe.as_deref() == self.recipe()
                && record.overlay_hash.as_ref().map(|h| h.as_str()) == self.overlay.as_deref(),
            "slot representation does not match target"
        );
        for file in &record.files {
            let rel = Path::new(&file.path);
            ensure!(
                !rel.components()
                    .any(|c| c.as_os_str().eq_ignore_ascii_case(".git")),
                "git metadata in slot record"
            );
            path(slot, rel)?;
        }
        vibedeps::verify_recorded_files(slot, &record).map_err(anyhow::Error::msg)?;
        if let Some(expected) = &record.derived_hash {
            ensure!(
                &vibedeps::compute_recorded_payload_hash(slot, &record.files)
                    .map_err(anyhow::Error::msg)?
                    == expected,
                "derived hash differs"
            );
        }
        Ok(record)
    }
}

// CAS placement shares the entire entry, not just its record. Admit exactly
// the record and its ancestor directories; no extras, links or special files.
fn exact_tree(slot: &Path, record: &vibedeps::SlotRecord) -> Result<()> {
    use std::collections::BTreeSet;
    let files: BTreeSet<_> = record
        .files
        .iter()
        .map(|f| Path::new(&f.path))
        .chain([Path::new(vibedeps::SLOT_RECORD_FILENAME)])
        .collect();
    let dirs: BTreeSet<_> = files.iter().flat_map(|f| f.ancestors().skip(1)).collect();
    let mut pending = vec![slot.to_owned()];
    while let Some(dir) = pending.pop() {
        for child in fs::read_dir(dir)? {
            let full = child?.path();
            let rel = full.strip_prefix(slot)?;
            let meta = fs::symlink_metadata(&full)?;
            ensure!(!is_symlink_or_junction(&meta), "link in CAS image");
            if meta.is_dir() && dirs.contains(rel) {
                pending.push(full);
            } else {
                ensure!(
                    meta.is_file() && files.contains(rel),
                    "unexpected CAS member"
                );
            }
        }
    }
    ensure!(
        vibedeps::lowered_trees_are_current(slot),
        "stale lowered trees"
    );
    Ok(())
}

fn donate(
    image: &Image<'_>,
    source: &Path,
    dest: &Path,
    mode: LinkMode,
    cache: &CapabilityCache,
) -> Result<()> {
    let record = image.verify(source)?;
    let parent = dest.parent().context("missing slot parent")?;
    fs::create_dir_all(parent)?;
    let stage = tempfile::Builder::new()
        .prefix(".vibe-slot-stage-")
        .tempdir_in(parent)?;
    let mode = match mode {
        LinkMode::Hardlink | LinkMode::Symlink => LinkMode::Copy,
        mode => mode,
    };
    for file in &record.files {
        let rel = Path::new(&file.path);
        link_file(
            &path(source, rel)?,
            &stage.path().join(rel),
            LinkOptions::with_link_mode(mode),
            cache,
        )?;
    }
    vibedeps::write_slot_record(stage.path(), &record).map_err(anyhow::Error::msg)?;
    let staged = image.verify(stage.path())?;
    ensure!(staged == record, "staged record changed");
    exact_tree(stage.path(), &record)?;
    tempfile::TempPath::try_from_path(stage.path())?
        .persist_noclobber(dest)
        .map_err(|e| e.error)?;
    Ok(())
}

fn hydrate_deps(
    src: Option<&Path>,
    dst: &Path,
    format: SpecFormat,
    mode: LinkMode,
    cache: &mut CapabilityCache,
    protected: &ProtectionManifest,
) -> Result<DependencyReport> {
    let mut report = DependencyReport::default();
    let target = lock(dst)?;
    let donor = src.map(lock).transpose()?.flatten();
    let donors: std::collections::BTreeMap<_, _> = donor
        .iter()
        .flat_map(|l| &l.packages)
        .map(|p| ((&p.group, &p.name), p))
        .collect();
    let project = vibe_safefs::Project::open(dst)?;
    let boundary = vibedeps::resolve_trusted_policy(&project)?;
    let deps_rel = vibe_core::layout::current_vibedeps_root();
    let root = dst.join(&deps_rel);
    let shared_root = fs::symlink_metadata(&root).is_ok_and(|m| is_symlink_or_junction(&m));
    if shared_root {
        let components: Vec<_> = deps_rel
            .iter()
            .map(|p| p.to_str().context("invalid dependency root"))
            .collect::<Result<_>>()?;
        boundary.open_vibedeps_root(&project, &components)?;
    } else {
        path(dst, &deps_rel)?;
    }
    let config = vibe_core::settings::settings_dir()
        .map(|dir| StorageConfig::load_from_path(&dir.join("storage.toml")))
        .transpose()?
        .unwrap_or_default();
    let store = cas::select_store_for_workspace(dst, &config);
    for pkg in target.iter().flat_map(|l| &l.packages) {
        if pkg.materialization == Materialization::InPlace {
            report.skipped_in_place += 1;
            continue;
        }
        let name = format!("{}.{}", pkg.group, pkg.name);
        let version = pkg.version.to_string();
        let dest = vibedeps::slot_abs_path(dst, &pkg.group, pkg.name.as_str(), &pkg.version);
        if !shared_root {
            path(dst, dest.parent().context("invalid slot path")?)?;
        }
        let overlay = if format.is_transformed() {
            let rel = vibe_core::layout::current_vibefacts_root().join(format!("{name}.toml"));
            optional(&path(dst, &rel)?)?
                .map(|bytes| format!("sha256:{}", vibedeps::sha256_bytes(&bytes)))
        } else {
            None
        };
        let image = Image {
            pkg,
            format,
            overlay,
        };
        let key = cas::cas_key(
            pkg.content_hash.as_str(),
            format.as_str(),
            image.recipe().unwrap_or(""),
            image.overlay.as_deref().unwrap_or(""),
        );
        let entry = cas::cas_entry_path(&store.store_root, &name, &version, &key);
        let verified_cas = || -> Result<()> {
            path(&store.store_root, &entry)?;
            exact_tree(&entry, &image.verify(&entry)?)
        };
        if shared_root {
            // A linked root belongs to multiple worktrees: verify existing slots but
            // never materialize, prune, or write hygiene files through it.
            let rel = vibedeps::slot_rel_path(&pkg.group, pkg.name.as_str(), &pkg.version);
            let valid = vibedeps::open_declared_slot_with_policy(&project, &rel, &boundary)
                .is_ok_and(|slot| {
                    image
                        .verify(slot.path())
                        .and_then(|record| exact_tree(slot.path(), &record))
                        .is_ok()
                });
            if valid {
                report.existing += 1;
            } else {
                report.unresolved.push(format!("{name}@{version}"));
            }
            continue;
        }
        match fs::symlink_metadata(&dest) {
            Ok(m) => {
                let valid = if is_symlink_or_junction(&m) {
                    let rel = vibedeps::slot_rel_path(&pkg.group, pkg.name.as_str(), &pkg.version);
                    vibedeps::open_declared_slot_with_policy(&project, &rel, &boundary).is_ok_and(
                        |slot| {
                            image
                                .verify(slot.path())
                                .and_then(|record| exact_tree(slot.path(), &record))
                                .is_ok()
                        },
                    )
                } else {
                    image.verify(&dest).is_ok() && vibedeps::lowered_trees_are_current(&dest)
                };
                if valid {
                    report.existing += 1;
                } else {
                    report.unresolved.push(format!("{name}@{version}"));
                }
                continue;
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
        if collides(protected, dest.strip_prefix(dst)?) {
            report.unresolved.push(format!("{name}@{version}"));
            continue;
        }
        if verified_cas().is_ok() {
            // Lock rows name children but not their static/dynamic link policy.
            // An owner may need a writable generated unit lane; auto shares only leaves.
            let placement = if mode == LinkMode::Auto && !pkg.dependencies.is_empty() {
                LinkMode::Copy
            } else {
                mode
            };
            cas::materialize_slot_from_cas(&entry, &dest, placement, cache)?;
            report.from_cas += 1;
        } else if let Some(src) = src
            && donors.get(&(&pkg.group, &pkg.name)).is_some_and(|d| {
                d.version == pkg.version
                    && d.content_hash == pkg.content_hash
                    && d.materialization != Materialization::InPlace
            })
            && let Ok(source) = path(src, dest.strip_prefix(dst)?)
            && donate(&image, &source, &dest, mode, cache).is_ok()
        {
            report.from_donor += 1;
        } else {
            report.unresolved.push(format!("{name}@{version}"));
        }
    }
    if !report.unresolved.is_empty() {
        report.hint = Some("run vibe install");
    }
    if !shared_root
        && ![".gitignore", ".gitattributes", ".editorconfig"]
            .into_iter()
            .any(|n| collides(protected, &deps_rel.join(n)))
    {
        fs::create_dir_all(&root)?;
        vibedeps::ensure_vibedeps_hygiene(&root)?;
    }
    Ok(report)
}
