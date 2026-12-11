//! `vibe facts` — CRUD and host-spec synchronization for adoption facts.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-046#cli");

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use clap::{Args, Subcommand};
use vibe_core::Group;
use vibe_core::manifest::Lockfile;
use vibe_facts::{
    FactEntry, FactOrigin, FactStatus, Registry, adoption_counts, host_package, orphans,
    remove_package_file, sync,
};
use vibe_workspace::{Workspace, vibedeps};

use crate::{cli::ProgressCheckArgs, output};

mod host;
mod selected;

#[derive(Debug, Args)]
pub struct FactsArgs {
    #[command(flatten)]
    pub target_pair: crate::cli::TargetPairArgs,
    #[command(subcommand)]
    pub command: FactsSubcommand,
}

#[derive(Debug, Subcommand)]
pub enum FactsSubcommand {
    /// Validate facts markup. This is the durable spelling of the markup
    /// lint also available through the transitional `progress check` alias.
    Check(ProgressCheckArgs),
    /// List registry entries in address order.
    List {
        /// Keep entries from this `<group>/<name>` source only.
        #[arg(long)]
        package: Option<String>,
        /// Keep entries at this progress-core `<stage>/<state>` only.
        #[arg(long, conflicts_with = "indeterminate")]
        status: Option<String>,
        /// Keep entries with no adoption status only.
        #[arg(long)]
        indeterminate: bool,
    },
    /// Show one entry, or report that it is not registered.
    Get { address: String },
    /// Create or update an entry.
    Set {
        address: String,
        status: String,
        #[arg(long)]
        comment: Option<String>,
    },
    /// Remove one entry.
    Rm { address: String },
    /// Compare host entries with spec markers; optionally reconcile them.
    Sync {
        #[arg(long)]
        write: bool,
    },
    /// Copy authored package statuses into absent consumer records.
    Adopt {
        /// Source package in `<group>/<name>` form.
        #[arg(long)]
        package: String,
        /// Keep full fact addresses beginning with this prefix only.
        #[arg(long)]
        prefix: Option<String>,
    },
    /// Remove registry files whose source packages are no longer installed.
    Clean {
        /// Name orphaned files without deleting them.
        #[arg(long)]
        dry_run: bool,
    },
    /// Summarise consumer adoption against facts authored by each package.
    Report {
        /// Report only this `<group>/<name>` source package.
        #[arg(long)]
        package: Option<String>,
    },
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-046#CLI-FACTS")]
pub fn run(ctx: &output::Context, args: FactsArgs) -> Result<()> {
    let cwd = std::env::current_dir()?;
    let node = || super::stealth_select::selected(&cwd, &args.target_pair);
    match args.command {
        FactsSubcommand::Check(check) => host::check(ctx, check, &args.target_pair),
        FactsSubcommand::List {
            package,
            status,
            indeterminate,
        } => list(
            &node()?.selected_root,
            package.as_deref(),
            status.as_deref(),
            indeterminate,
        ),
        FactsSubcommand::Get { address } => get(&node()?.selected_root, &address),
        FactsSubcommand::Set {
            address,
            status,
            comment,
        } => set(&node()?.selected_root, address, &status, comment),
        FactsSubcommand::Rm { address } => rm(&node()?.selected_root, &address),
        FactsSubcommand::Sync { write } => {
            let selected = node()?;
            sync_command(
                &selected.selected_root,
                selected.bound_target.as_deref(),
                write,
            )
        }
        FactsSubcommand::Adopt { package, prefix } => {
            adopt(&node()?.selected_root, &package, prefix.as_deref())
        }
        FactsSubcommand::Clean { dry_run } => clean(&node()?.selected_root, dry_run),
        FactsSubcommand::Report { package } => report(&node()?.selected_root, package.as_deref()),
    }
}

fn list(
    root: &Path,
    package: Option<&str>,
    status: Option<&str>,
    indeterminate: bool,
) -> Result<()> {
    let registry = Registry::load(root)?;
    let wanted_status = status.map(FactStatus::parse).transpose()?;
    for entry in registry.entries() {
        if let Some(package) = package
            && entry.source_package()? != package
        {
            continue;
        }
        if let Some(status) = wanted_status
            && entry.status != Some(status)
        {
            continue;
        }
        if indeterminate && entry.status.is_some() {
            continue;
        }
        print_entry(entry);
    }
    Ok(())
}

fn get(root: &Path, address: &str) -> Result<()> {
    let registry = Registry::load(root)?;
    match registry.get(address) {
        Some(entry) => print_entry(entry),
        None => println!("not in registry: {address}"),
    }
    Ok(())
}

fn set(root: &Path, address: String, status: &str, comment: Option<String>) -> Result<()> {
    let host = host_package(root)?;
    let status = FactStatus::parse(status)?;
    let entry = FactEntry::for_host(address, &host, Some(status), comment)?;
    let mut registry = Registry::load(root)?;
    registry.upsert(root, entry.clone())?;
    println!("set {} {}", entry.address, status);
    if entry.origin == FactOrigin::Package {
        rederive_or_defer(root, entry.package.as_deref())?;
    }
    Ok(())
}

fn rm(root: &Path, address: &str) -> Result<()> {
    let mut registry = Registry::load(root)?;
    let package = registry.get(address).and_then(|entry| {
        (entry.origin == FactOrigin::Package)
            .then(|| entry.package.clone())
            .flatten()
    });
    if registry.remove(root, address)? {
        println!("removed {address}");
        rederive_or_defer(root, package.as_deref())?;
    } else {
        println!("not in registry: {address}");
    }
    Ok(())
}

fn rederive_or_defer(root: &Path, package: Option<&str>) -> Result<()> {
    let Some(package) = package else {
        return Ok(());
    };
    if !super::reinstall::rederive_package(root, package)? {
        println!("{package}: not installed; will apply at install");
    }
    Ok(())
}

#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-FACT-COMMANDS",
    r = 1
)]
fn adopt(root: &Path, package: &str, prefix: Option<&str>) -> Result<()> {
    const ADMISSION: &str = "violates REQ spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-FACT-COMMANDS: facts source admission refused; fix surface: selected package declarations, slot record and workspace configuration";
    let selected = selected::Adoption::prepare(root, package).context(ADMISSION)?;
    let authored = selected.facts();

    let mut registry = Registry::load(root)?;
    let mut additions = Vec::new();
    let mut kept = 0usize;
    selected.recheck().context(ADMISSION)?;
    for authored in authored {
        if prefix.is_some_and(|prefix| !authored.address.starts_with(prefix)) {
            continue;
        }
        let Some(status) = authored.status else {
            continue;
        };
        if registry.get(&authored.address).is_some() {
            kept += 1;
            continue;
        }
        let entry = FactEntry {
            address: authored.address.clone(),
            origin: FactOrigin::Package,
            package: Some(package.to_string()),
            status: Some(status),
            comment: None,
        };
        entry.validate()?;
        additions.push(entry);
    }
    let prepared = if selected.is_declared() && !selected.mixed_noop() {
        match super::reinstall::prepare_rederive_package(root, package).context(ADMISSION)? {
            super::reinstall::PreparedRederive::Transform(prepared) => Some(prepared),
            _ => bail!(
                "selected transformed facts source lost its rederive selection before adoption"
            ),
        }
    } else {
        None
    };
    let preflight = prepared
        .as_ref()
        .map(|prepared| prepared.preflight_adoption(root, &registry, &additions))
        .transpose()
        .context(ADMISSION)?;
    selected.recheck().context(ADMISSION)?;
    for entry in &additions {
        selected.recheck().context(
            "facts adoption publication phase failed; earlier additions may already be persisted",
        )?;
        if let Some(preflight) = &preflight {
            preflight.recheck().context("facts adoption publication phase failed; earlier additions may already be persisted")?;
        }
        registry.upsert(root, entry.clone()).context(
            "facts adoption publication failed; earlier additions may already be persisted",
        )?;
    }
    let added = additions.len();
    if let Some(prepared) = prepared {
        selected
            .recheck()
            .context("facts adoption entries persisted; selected input changed before rederive")?;
        if let Some(preflight) = &preflight {
            preflight.recheck().context(
                "facts adoption entries persisted; original source changed before rederive",
            )?;
        }
        prepared.execute().context("facts adoption entries persisted but slot rederive failed; repair the cause and repeat adoption")?;
    } else if !selected.mixed_noop() {
        rederive_or_defer(root, Some(package))?;
    }
    println!("facts adopt {package}: added={added} kept={kept}");
    Ok(())
}

fn clean(root: &Path, dry_run: bool) -> Result<()> {
    let installed = installed_packages(root)?;
    let registry = Registry::load(root)?;
    let package_files: BTreeSet<String> = registry
        .entries()
        .filter(|entry| entry.origin == FactOrigin::Package)
        .filter_map(|entry| entry.package.clone())
        .collect();
    let orphaned = orphans(root, &installed)?;
    let mut removed = 0usize;
    for orphan in &orphaned {
        let file = project_relative(root, &orphan.file);
        if dry_run {
            println!(
                "would remove {file} ({} entries; package {})",
                orphan.entries, orphan.package
            );
        } else if remove_package_file(root, &orphan.package)? {
            removed += 1;
            println!(
                "removed {file} ({} entries; package {})",
                orphan.entries, orphan.package
            );
        }
    }
    let kept = package_files.len().saturating_sub(removed);
    if dry_run {
        println!(
            "facts clean --dry-run: removed=0 kept={} orphaned={}",
            package_files.len(),
            orphaned.len()
        );
    } else {
        println!("facts clean: removed={removed} kept={kept}");
    }
    Ok(())
}

#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-072#SOURCE-FACT-COMMANDS",
    r = 1
)]
fn report(root: &Path, selected: Option<&str>) -> Result<()> {
    let registry = Registry::load(root)?;
    let installed = installed_packages(root)?;
    let packages: BTreeSet<String> = match selected {
        Some(package) => [package.to_string()].into_iter().collect(),
        None => registry
            .entries()
            .filter(|entry| entry.origin == FactOrigin::Package)
            .filter_map(|entry| entry.package.clone())
            .collect(),
    };
    let mut adopted = 0usize;
    let mut indeterminate = 0usize;
    let mut total_authored = 0usize;
    let mut unavailable = 0usize;
    for package in &packages {
        let (authored, reason) = if installed.contains(package) {
            if materialised_slot(root, package)?.is_none() {
                (None, Some("package has no materialised slot".to_owned()))
            } else {
                match selected::Adoption::prepare(root, package) {
                    Ok(observed) => (Some(observed.facts().to_vec()), None),
                    Err(error) => (
                        None,
                        Some(
                            format!("selected source invalid or unavailable: {error:#}")
                                .chars()
                                .map(|character| {
                                    if character.is_control() {
                                        ' '
                                    } else {
                                        character
                                    }
                                })
                                .take(512)
                                .collect(),
                        ),
                    ),
                }
            }
        } else {
            (None, Some("package has no materialised slot".to_owned()))
        };
        let counts = adoption_counts(&registry, package, authored.as_deref().unwrap_or_default());
        adopted += counts.adopted;
        indeterminate += counts.indeterminate;
        if authored.is_some() {
            total_authored += counts.total_authored;
            println!(
                "{package}  {}/{} (indeterminate {})",
                counts.adopted, counts.total_authored, counts.indeterminate
            );
        } else {
            unavailable += 1;
            println!(
                "{package}  {}/? (indeterminate {}) — total unavailable: {}",
                counts.adopted,
                counts.indeterminate,
                reason.as_deref().unwrap_or("selected source unavailable")
            );
        }
    }
    let total_authored = if unavailable == 0 {
        total_authored.to_string()
    } else {
        "?".to_owned()
    };
    println!(
        "TOTAL  adopted={adopted} authored={total_authored} indeterminate={indeterminate} packages={} unavailable={unavailable}",
        packages.len()
    );
    Ok(())
}

fn installed_packages(root: &Path) -> Result<BTreeSet<String>> {
    let workspace = Workspace::discover(root)?;
    let lock_path = workspace.root.join(Lockfile::FILENAME);
    // Command startup may inspect only the member cwd. Installedness belongs
    // to this workspace lock; present nonregular inputs are never absence.
    let project = vibe_safefs::Project::open(&workspace.root)?;
    let Some(bytes) = project
        .read_source_bytes(Lockfile::FILENAME)
        .with_context(|| format!("reading `{}` as installedness source", lock_path.display()))?
    else {
        return Ok(BTreeSet::new());
    };
    let lock = Lockfile::parse_str(std::str::from_utf8(&bytes)?)
        .with_context(|| format!("parsing `{}` as installedness source", lock_path.display()))?;
    Ok(lock
        .packages
        .iter()
        .map(|package| format!("{}/{}", package.group, package.name))
        .collect())
}

fn project_relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn materialised_slot(root: &Path, package: &str) -> Result<Option<PathBuf>> {
    let Some((group, name)) = package.split_once('/') else {
        bail!("package must use the `<group>/<name>` form: {package}");
    };
    if name.is_empty() || name.contains('/') {
        bail!("package must use the `<group>/<name>` form: {package}");
    }
    let group = Group::parse(group)?;
    let workspace = Workspace::discover(root)?;
    let lock_path = workspace.root.join(Lockfile::FILENAME);
    let lock = Lockfile::read(&lock_path)
        .with_context(|| format!("reading `{}` to locate `{package}`", lock_path.display()))?;
    let locked = lock
        .packages
        .iter()
        .find(|locked| locked.group == group && locked.name == name);
    let Some(locked) = locked else {
        return Ok(None);
    };
    let slot = if locked.materialization.is_in_place() {
        vibedeps::in_place_slot_abs_path(&workspace.root, &locked.group, &locked.name)
    } else {
        vibedeps::slot_abs_path(
            &workspace.root,
            &locked.group,
            &locked.name,
            &locked.version,
        )
    };
    match std::fs::symlink_metadata(&slot) {
        Ok(_) => Ok(Some(slot)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn sync_command(root: &Path, bound_target: Option<&Path>, write: bool) -> Result<()> {
    let mut registry = Registry::load(root)?;
    if write {
        let applied = sync::reconcile_with_target(root, bound_target, &mut registry)?;
        if applied.is_empty() {
            println!("facts sync: clean");
        } else {
            for mismatch in &applied {
                print_mismatch(mismatch);
            }
            println!(
                "facts sync: reconciled {} entrie(s) from spec",
                applied.len()
            );
        }
        let remaining = sync::check_with_target(root, bound_target, &registry)?;
        if !remaining.is_empty() {
            bail!(
                "facts sync: {} mismatch(es) remain after write",
                remaining.len()
            );
        }
        return Ok(());
    }

    let mismatches = sync::check_with_target(root, bound_target, &registry)?;
    if mismatches.is_empty() {
        println!("facts sync: clean");
        return Ok(());
    }
    for mismatch in &mismatches {
        print_mismatch(mismatch);
    }
    bail!(
        "facts sync: {} mismatch(es); spec is authoritative — run `vibe facts sync --write`",
        mismatches.len()
    )
}

fn print_entry(entry: &FactEntry) {
    let status = entry
        .status
        .map(|status| status.to_string())
        .unwrap_or_else(|| "indeterminate".to_string());
    println!("{}\t{}\t{}", entry.address, entry.origin, status);
}

fn print_mismatch(mismatch: &sync::SyncMismatch) {
    let location = match (&mismatch.path, mismatch.line) {
        (Some(path), Some(line)) => format!("{}:{line}", path.display()),
        _ => "not found in spec".to_string(),
    };
    println!(
        "{}\tspec={}\tregistry={}\t{}",
        mismatch.address,
        mismatch.spec_status_text(),
        mismatch.registry_status_text(),
        location
    );
}
