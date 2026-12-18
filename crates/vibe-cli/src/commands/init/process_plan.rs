//! Resolve the project process after storage selection, before creating files or reserving a binding.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#STEALTH-DIALECTS-AND-WORKTREES");
use super::{
    Boot,
    dialect::Preset,
    help::{InitField, article, label, ui_lang},
    root_role,
};
use crate::{
    cli::{
        InitArgs, InitDialect, InitProcessMode as Mode, InitStealthSpecs as Placement, InitType,
    },
    output::{self, prompts},
};
use anyhow::{Result, ensure};
use std::path::Path;
use vibe_core::{manifest::ProcessMode, user_config::UserConfig};

impl From<Mode> for ProcessMode {
    fn from(mode: Mode) -> Self {
        match mode {
            Mode::Vibesdd => Self::VibeSdd,
            Mode::Classic => Self::Classic,
            Mode::Openspec => Self::OpenSpec,
            Mode::Speckit => Self::SpecKit,
        }
    }
}
fn dialect(mode: Mode) -> Option<InitDialect> {
    match mode {
        Mode::Openspec => Some(InitDialect::Openspec),
        Mode::Speckit => Some(InitDialect::Speckit),
        _ => None,
    }
}
pub(super) fn mode(args: &InitArgs) -> Mode {
    args.process_mode.unwrap_or(match args.dialect {
        Some(InitDialect::Openspec) => Mode::Openspec,
        Some(InitDialect::Speckit) => Mode::Speckit,
        None => Mode::Vibesdd,
    })
}
pub(super) fn validate_flags(args: &InitArgs) -> Result<()> {
    ensure!(
        args.dialect.is_none() || args.dialect == dialect(mode(args)),
        "--dialect conflicts with --process-mode"
    );
    ensure!(
        !args.plan_only || args.detect_stack || dialect(mode(args)).is_some(),
        "--plan-only requires --detect-stack or a dialect process"
    );
    ensure!(
        !(super::stealth::has_stealth_flags(args)
            && (args.detect_stack || args.from_flow.is_some())),
        "stealth storage cannot be combined with --detect-stack or --from-flow"
    );
    Ok(())
}
pub(super) fn choose(
    ctx: &output::Context,
    args: &InitArgs,
    source: Option<&Path>,
    interactive: bool,
) -> Result<InitArgs> {
    let mut args = args.clone();
    let lang = ui_lang();
    if interactive
        && args.process_mode.is_none()
        && args.dialect.is_none()
        && args.init_type != Some(InitType::Package)
    {
        let modes = [Mode::Vibesdd, Mode::Classic, Mode::Openspec, Mode::Speckit];
        let choices = prompts::named(&[
            "VibeSDD",
            "VibeVM Classic",
            "OpenSpec + VibeVM Extensions",
            "SpecKit + VibeVM Extensions",
        ]);
        let i = ctx.suspend_progress(|| {
            prompts::choose_with_help(
                label(InitField::ProcessMode, false, lang),
                &choices,
                0,
                article(InitField::ProcessMode, lang),
            )
        })?;
        args.process_mode = Some(modes[i]);
    }
    if args.dialect.is_some() {
        args.process_mode = Some(mode(&args));
    }
    args.dialect = dialect(mode(&args));
    if let (Some(source), Some(d)) = (source, args.dialect) {
        if args.stealth_specs.is_none() {
            let marker = match d {
                InitDialect::Openspec => "openspec",
                InitDialect::Speckit => ".specify",
            };
            let default = usize::from(source.join(marker).is_dir());
            let i = if interactive {
                let choices = prompts::named(&[
                    lang.tr("Isolated Stealth", "Полный стелс"),
                    lang.tr("Overlay Stealth", "Стелс-надстройка"),
                ]);
                ctx.suspend_progress(|| {
                    prompts::choose_with_help(
                        label(InitField::StealthSpecs, false, lang),
                        &choices,
                        default,
                        article(InitField::StealthSpecs, lang),
                    )
                })?
            } else {
                default
            };
            args.stealth_specs = Some(if i == 0 {
                Placement::Isolated
            } else {
                Placement::Overlay
            });
        }
    } else {
        ensure!(
            args.stealth_specs.is_none(),
            "--stealth-specs requires stealth storage and an OpenSpec or SpecKit process"
        );
    }
    Ok(args)
}
pub(super) fn create(
    ctx: &output::Context,
    args: &InitArgs,
    path: &Path,
    source: Option<&Path>,
    external: bool,
    config: &mut UserConfig,
    interactive: bool,
) -> Result<()> {
    let root = std::path::absolute(path)?;
    let target = source.filter(|_| args.stealth_specs == Some(Placement::Overlay));
    let preset = args.dialect.map(|d| Preset::new(d, target));
    let existed = root.join(vibe_core::manifest::Manifest::FILENAME).exists();
    let mut plan = match &preset {
        Some(preset) => preset.plan(ctx, args, &root, config, interactive)?,
        None => root_role::plan(ctx, args, &root, config, interactive)?,
    };
    let seeded =
        super::sdd_onboarding::seed_manifest(args, &mut plan, !existed && source.is_none())?;
    if let Some(preset) = &preset
        && args.plan_only
    {
        return preset.preview(ctx, path);
    }
    let no_commit = super::stealth::resolve_no_commit_deps(
        ctx,
        args,
        path,
        interactive && (source.is_none() || external),
    )?;
    let boot = if seeded || (existed && pending_onboarding(&root, &plan.manifest)?) {
        Boot::Deferred(preset.as_ref())
    } else {
        preset.as_ref().map_or(Boot::Generate, Boot::WithDialect)
    };
    super::write_project(ctx, path, config, plan, boot, no_commit)?.report(ctx)
}

// Only the seeded pair and an unpopulated lock identify minute-zero onboarding.
// A populated lock with missing files is a broken install, not a reason to skip boot.
fn pending_onboarding(root: &Path, manifest: &vibe_core::manifest::Manifest) -> Result<bool> {
    use vibe_core::manifest::Lockfile;
    let Some(project) = &manifest.project else {
        return Ok(false);
    };
    let flow = match project.process_mode {
        Some(ProcessMode::VibeSdd) => "vibesdd",
        Some(ProcessMode::OpenSpec) => "vibeopenspec",
        Some(ProcessMode::SpecKit) => "vibespeckit",
        _ => return Ok(false),
    };
    let packages = &manifest.requires.packages;
    if packages.len() != 2
        || !manifest.requires.git_packages.is_empty()
        || ![flow, "bounded"].iter().all(|name| {
            packages.iter().any(|p| {
                p.kind == Some(vibe_core::PackageKind::Flow)
                    && p.group
                        .as_ref()
                        .is_some_and(|g| g.as_str() == "org.vibevm.sdd")
                    && p.name.as_str() == *name
            })
        })
    {
        return Ok(false);
    }
    let lock = root.join(Lockfile::FILENAME);
    Ok(!lock.try_exists()? || Lockfile::read(lock)?.packages.is_empty())
}

#[test]
fn repeat_init_defers_only_pending_onboarding() {
    use clap::Parser;
    use rust_ai_native_env_audit::EnvGuard;

    let mut _env = EnvGuard::lock();
    _env.unset("VIBE_NO_DEFAULT_REGISTRY");
    for (mode, generate) in [("vibesdd", false), ("classic", true)] {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().to_str().unwrap();
        let marker = dir.path().join("CLAUDE.md");
        for _ in 0..2 {
            let crate::cli::Command::Init(args) =
                crate::cli::Cli::try_parse_from(["vibe", "init", target, "--process-mode", mode])
                    .unwrap()
                    .command
            else {
                unreachable!()
            };
            let ctx = output::Context::from_flags(
                true,
                false,
                None,
                true,
                crate::cli::AgentModeArg::Auto,
            );
            super::run(&ctx, args, None, true).unwrap();
            assert_eq!(marker.exists(), generate, "{mode}");
            if generate {
                std::fs::remove_file(&marker).unwrap();
            }
        }
    }
}
