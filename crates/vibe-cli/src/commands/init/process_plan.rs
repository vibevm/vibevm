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
    let boot = if seeded {
        Boot::Deferred(preset.as_ref())
    } else {
        preset.as_ref().map_or(Boot::Generate, Boot::WithDialect)
    };
    super::write_project(ctx, path, config, plan, boot, no_commit)?.report(ctx)
}
