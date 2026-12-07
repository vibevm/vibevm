//! Vibe-specific post-init work; Git, slots and approvals stay in `vibe-wt`.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

use crate::{cli::wt::WtArgs, output::Context};
use anyhow::{Context as _, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, IsTerminal},
    path::{Path, PathBuf},
};
use vibe_core::{
    manifest::{Lockfile, Manifest, Materialization, SpecFormat},
    storage::StorageConfig,
    user_config::{LinkingConfig, UserConfig, resolve_linking_mode},
};
use vibe_reflink::{
    CapabilityCache, LinkMode, LinkOptions, ensure_path_within_root, link_file, link_tree,
};
use vibe_workspace::{
    Workspace,
    boot_artifacts::build_node_prompt,
    system_prompt::hydrate::{PrefixHydrationReport, hydrate_boot_prefix},
    vibedeps::{self, cas},
};
use vibe_wt::{CliLinkMode, InitOptions, RepoContext, SwitchOptions, WtCli, WtCommand, WtEnv};

pub(crate) fn run(ctx: &Context, args: WtArgs) -> Result<()> {
    let mut env = WtEnv::from_process();
    if args.config.is_some() {
        env.config_path.clone_from(&args.config);
    }
    let cwd = args
        .chdir
        .clone()
        .unwrap_or_else(|| PathBuf::from("."))
        .canonicalize()?;
    let plain = ctx.is_plain() || ctx.is_unattended() || env.plain;
    let is_tty = !plain
        && !ctx.is_json()
        && !ctx.is_quiet()
        && io::stdin().is_terminal()
        && io::stdout().is_terminal()
        && io::stderr().is_terminal();
    let command = match args.command {
        crate::cli::wt::WtCommand::Exec(cmd) => return super::wt_exec::run(ctx, &cwd, cmd),
        crate::cli::wt::WtCommand::Standalone(command) => command,
    };
    match command {
        WtCommand::Init(cmd) if !cmd.hooks.requested() => {
            let report = vibe_wt::run_init(
                &cwd,
                &env,
                &InitOptions {
                    link_mode: cmd.link_mode.map(Into::into),
                    from: cmd.from.map(|p| cwd.join(p)),
                    dry_run: cmd.dry_run,
                    yes: args.yes,
                    is_tty,
                },
            )?;
            let project = if cmd.dry_run {
                None
            } else {
                hydrate(
                    report.hydrated_from.as_deref(),
                    &report.worktree_path,
                    cmd.link_mode,
                )?
            };
            output(
                ctx,
                &report,
                project,
                format!(
                    "{} {} (slot {})",
                    if cmd.dry_run {
                        "Would initialize"
                    } else {
                        "Initialized"
                    },
                    report.worktree_path.display(),
                    report.slot
                ),
            )
        }
        WtCommand::Switch(cmd) if cmd.create && !cmd.no_init && !cmd.hooks.requested() => {
            let target = SwitchOptions::require_target(cmd.target)?;
            let source = RepoContext::discover(&cwd)?.worktree_root;
            let execute: Vec<_> = cmd.execute.into_iter().chain(cmd.execute_args).collect();
            let report = vibe_wt::run_switch(
                &cwd,
                &env,
                &SwitchOptions {
                    target,
                    create: true,
                    base: cmd.base,
                    path: cmd.path,
                    clobber: cmd.clobber,
                    link_mode: cmd.link_mode.map(Into::into),
                    no_init: false,
                    execute,
                    no_cd: cmd.no_cd,
                    yes: args.yes,
                    is_tty,
                },
            )?;
            let project = if report.created {
                hydrate(source.as_deref(), &report.target_path, cmd.link_mode)?
            } else {
                None
            };
            if let Some(code) = report.executed_exit_code {
                ensure!(code == 0, "worktree command exited with status {code}");
            }
            let msg = format!("Switched to {}", report.target_path.display());
            output(ctx, &report, project, msg)
        }
        command => Ok(vibe_wt::run_from_args(
            WtCli {
                chdir: Some(cwd),
                config: args.config,
                yes: args.yes,
                json: ctx.is_json(),
                verbose: ctx.verbose_requested(),
                plain,
                quiet: ctx.is_quiet(),
                // No transport is injected by this adapter yet. Fail closed.
                offline: true,
                command,
            },
            &env,
        )?),
    }
}

#[derive(Serialize)]
struct ProjectReport {
    prefix: PrefixHydrationReport,
    rebuilt: bool,
}
fn output(
    ctx: &Context,
    report: &impl Serialize,
    project: Option<ProjectReport>,
    msg: String,
) -> Result<()> {
    if ctx.is_json() {
        #[derive(Serialize)]
        struct Report<'a, T> {
            #[serde(flatten)]
            worktree: &'a T,
            project: Option<ProjectReport>,
        }
        return ctx.emit_json(&Report {
            worktree: report,
            project,
        });
    }
    if !ctx.is_quiet() {
        println!("{msg}");
        if let Some(p) = project {
            if p.rebuilt {
                println!("Rebuilt boot prefix");
            } else if p.prefix.needs_rebuild {
                println!("Boot prefix needs rebuild (vibe prompt build)");
            } else {
                println!("Hydrated {} boot files", p.prefix.hydrated_files);
            }
        }
    }
    Ok(())
}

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
fn hydrate(
    src: Option<&Path>,
    dst: &Path,
    cli: Option<CliLinkMode>,
) -> Result<Option<ProjectReport>> {
    let manifest_path = path(dst, Path::new(Manifest::FILENAME))?;
    if !manifest_path.try_exists()? {
        return Ok(None);
    }
    let manifest = Manifest::read(manifest_path)?;
    let mut cache = CapabilityCache::new();
    let local = Path::new(".vibe/settings.local.toml");
    let to = path(dst, local)?;
    if !to.try_exists()?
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
    let mode = cas::linking_mode_from_choice(resolve_linking_mode(
        cli.map(|v| LinkMode::from(v).as_str().parse())
            .transpose()?,
        settings.linking.mode,
        manifest.linking.mode,
        UserConfig::load_own()?.linking.mode,
    ));
    hydrate_deps(src, dst, &manifest, mode, &mut cache)?;
    let prefix = match src {
        Some(src) => hydrate_boot_prefix(src, dst, mode, &mut cache)?,
        None => PrefixHydrationReport {
            needs_rebuild: true,
            ..Default::default()
        },
    };
    let mut rebuilt = false;
    if prefix.needs_rebuild
        && path(dst, &vibe_core::layout::current_boot_system_template())?.is_file()
    {
        let ws = Workspace::discover(dst)?;
        ensure!(ws.root == dst, "worktree is not its own workspace root");
        build_node_prompt(&ws, ".")?;
        rebuilt = true;
    }
    Ok(Some(ProjectReport { prefix, rebuilt }))
}

fn hydrate_deps(
    src: Option<&Path>,
    dst: &Path,
    manifest: &Manifest,
    mode: LinkMode,
    cache: &mut CapabilityCache,
) -> Result<()> {
    let rel = Path::new("vibevm/vibedeps");
    let parent = path(dst, Path::new("vibevm"))?;
    let root = parent.join("vibedeps");
    // A linked root is already materialized. It is not ours to mutate.
    if fs::symlink_metadata(&root).is_ok_and(|m| m.is_symlink()) {
        ensure!(root.is_dir(), "dangling vibedeps root");
        return Ok(());
    }
    let lock = Path::new(Lockfile::FILENAME);
    let lock_bytes = optional(&path(dst, lock)?)?;
    let donor = if let Some(src) = src
        && optional(&path(src, lock)?)? == lock_bytes
    {
        Some(path(src, rel)?)
    } else {
        None
    };
    if let Some(donor) = donor.filter(|d| d.is_dir()) {
        // Install absent entries only: never replace an existing dependency or
        // write hygiene through a mutable hardlink/symlink into the donor.
        copy_missing(&donor, &root, mode, cache, true)?;
    }
    if let Some(bytes) = lock_bytes {
        let lockfile = Lockfile::parse_str(std::str::from_utf8(&bytes)?)?;
        let config = vibe_core::settings::settings_dir()
            .map(|dir| StorageConfig::load_from_path(&dir.join("storage.toml")))
            .transpose()?
            .unwrap_or_default();
        let store = cas::select_store_for_workspace(dst, &config);
        let format = manifest
            .consumer_node()
            .and_then(|n| n.spec_format)
            .unwrap_or_default();
        for pkg in lockfile.packages {
            let dest = vibedeps::slot_abs_path(dst, &pkg.group, pkg.name.as_str(), &pkg.version);
            let parent = dest.parent().context("invalid slot path")?;
            path(dst, parent.strip_prefix(dst)?)?;
            if dest.is_dir() && !dest.is_symlink() {
                continue;
            }
            ensure!(
                pkg.materialization != Materialization::InPlace,
                "{} requires an in-place install; run vibe install",
                pkg.name
            );
            let recipe = if format == SpecFormat::Mixed {
                ""
            } else {
                vibedeps::CONVERTER_RECIPE
            };
            let key = cas::cas_key(pkg.content_hash.as_str(), format.as_str(), recipe, "");
            let entry = cas::cas_entry_path(
                &store.store_root,
                &format!("{}.{}", pkg.group, pkg.name),
                &pkg.version.to_string(),
                &key,
            );
            ensure_path_within_root(&store.store_root, &entry)?;
            ensure!(
                entry.is_dir(),
                "no offline materialization for {} {}; run vibe install",
                pkg.name,
                pkg.version
            );
            if dest.is_symlink() {
                ensure!(
                    dest.canonicalize()? == entry.canonicalize()?,
                    "existing slot is not its locked CAS entry"
                );
                continue;
            }
            cas::materialize_slot_from_cas(&entry, &dest, mode, cache)?;
        }
    }
    fs::create_dir_all(&root)?;
    vibedeps::ensure_vibedeps_hygiene(&root)?;
    Ok(())
}

fn copy_missing(
    src: &Path,
    dst: &Path,
    mode: LinkMode,
    cache: &CapabilityCache,
    root: bool,
) -> Result<()> {
    fs::create_dir_all(dst)?;
    for child in fs::read_dir(src)? {
        let child = child?;
        let name = child.file_name();
        if root && vibedeps::is_managed_hygiene_dotfile(&name.to_string_lossy()) {
            continue;
        }
        let target = path(dst, Path::new(&name))?;
        if target.try_exists()? {
            if child.file_type()?.is_dir() && target.is_dir() {
                copy_missing(&child.path(), &target, mode, cache, false)?;
            }
            continue;
        }
        // Only a CAS entry may be shared by reference. Donor trees can be
        // changed or removed independently, so use private copies in that mode.
        let mode = if mode == LinkMode::Symlink {
            LinkMode::Copy
        } else {
            mode
        };
        link_tree(
            &child.path(),
            &target,
            LinkOptions::with_link_mode(mode),
            cache,
        )?;
    }
    Ok(())
}
