//! `vibe app runner <convert|inspect|create>` command handlers
//! (`PROP-059#launcher-runtime`).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime");

use std::path::Path;

use anyhow::{Result, bail};
use specmark::spec;
use vibe_app::{
    ConvertOptions, ConvertReport, ConvertTarget, CreatedLauncher, InspectedLauncher, LauncherMode,
    RunnerSpec,
};

use super::{boundary, global, home};
use crate::cli::{AppRunnerArgs, RunnerCommand};
use crate::output;

#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
pub(super) fn run(
    ctx: &output::Context,
    args: AppRunnerArgs,
    path: Option<&Path>,
    global_flag: bool,
) -> Result<()> {
    match args.command {
        RunnerCommand::Inspect { file } => {
            let inspected = vibe_app::inspect_path(&file)?;
            render_inspect(ctx, &inspected)
        }
        RunnerCommand::Create {
            target,
            out,
            args,
            env,
            unset_env,
            path_prepend,
            cwd,
            icon,
            gui,
            relative,
            format,
        } => {
            let mut spec = RunnerSpec::new(target);
            spec.args = args;
            for (key, value) in env {
                spec.env_set.insert(key, value);
            }
            spec.env_unset = unset_env;
            spec.path_prepend = path_prepend;
            spec.working_directory = cwd;
            spec.gui = gui;
            spec.target_relative = relative;
            spec.cwd_relative = relative
                && spec
                    .working_directory
                    .as_deref()
                    .is_some_and(|dir| !Path::new(dir).is_absolute());
            spec.icon_hint = icon.as_ref().map(|p| p.display().to_string());
            let created = vibe_app::create_standalone(&spec, &out, format.into(), icon.as_deref())?;
            render_create(ctx, &created)
        }
        RunnerCommand::Convert {
            package,
            all,
            to,
            force,
            dry_run,
        } => {
            let to_mode: LauncherMode = to.into();
            let report = match (all, package) {
                (false, None) => {
                    let Some(file) = path else {
                        bail!(
                            "`vibe app runner convert` requires <PACKAGE>, --all, or --path <FILE>"
                        );
                    };
                    let settings = global::settings_root()?;
                    vibe_app::convert(
                        &settings,
                        &ConvertOptions {
                            target: ConvertTarget::Path(file.to_path_buf()),
                            to: to_mode,
                            force,
                            dry_run,
                        },
                        None,
                    )?
                }
                (all_flag, pkg) => {
                    if let Some(p) = path
                        && p.is_file()
                    {
                        bail!("--path <FILE> cannot be combined with a package or --all");
                    }
                    let project_root = home::selected_project(path)?;
                    let app_home = home::select(global_flag, project_root.as_deref())?;
                    let target = match (all_flag, pkg) {
                        (true, _) => ConvertTarget::All,
                        (false, Some(name)) => ConvertTarget::Package(boundary::from_home(
                            ctx,
                            "vibe app runner convert",
                            &app_home,
                            &name,
                        )?),
                        (false, None) => {
                            bail!(
                                "`vibe app runner convert` requires <PACKAGE>, --all, or --path <FILE>"
                            );
                        }
                    };
                    let proxy_image = global::proxy_image().ok();
                    vibe_app::convert(
                        app_home.settings(),
                        &ConvertOptions {
                            target,
                            to: to_mode,
                            force,
                            dry_run,
                        },
                        proxy_image.as_deref(),
                    )?
                }
            };
            render_convert(ctx, &report)
        }
    }
}

fn mode_label(mode: LauncherMode) -> &'static str {
    match mode {
        LauncherMode::Binary => "binary",
        LauncherMode::Script => "script",
    }
}

fn render_inspect(ctx: &output::Context, info: &InspectedLauncher) -> Result<()> {
    if ctx.is_json() {
        return ctx.emit_json(info);
    }
    println!("format: {}", mode_label(info.format));
    println!("target: {}", info.spec.target);
    if !info.spec.args.is_empty() {
        println!("args: {:?}", info.spec.args);
    }
    if !info.spec.env_set.is_empty() {
        for (key, value) in &info.spec.env_set {
            println!("env: {key}={value}");
        }
    }
    if !info.spec.env_unset.is_empty() {
        println!("unset-env: {}", info.spec.env_unset.join(", "));
    }
    if !info.spec.path_prepend.is_empty() {
        println!("path-prepend: {}", info.spec.path_prepend.join(", "));
    }
    if let Some(cwd) = &info.spec.working_directory {
        println!("cwd: {cwd}");
    }
    if info.spec.gui {
        println!("gui: true");
    }
    if let Some(bin_fmt) = info.binary_format {
        println!("binary-format: {bin_fmt:?}");
    }
    if !ctx.is_quiet() {
        println!("sha256: {}", info.sha256);
    }
    Ok(())
}

fn render_create(ctx: &output::Context, created: &CreatedLauncher) -> Result<()> {
    if ctx.is_json() {
        return ctx.emit_json(created);
    }
    if ctx.is_quiet() {
        println!("{}", created.path.display());
    } else {
        println!(
            "created {} ({}, sha256={})",
            created.path.display(),
            mode_label(created.mode),
            created.sha256
        );
    }
    Ok(())
}

fn render_convert(ctx: &output::Context, report: &ConvertReport) -> Result<()> {
    if ctx.is_json() {
        return ctx.emit_json(report);
    }
    let verb = if report.dry_run {
        "would convert"
    } else {
        "converted"
    };
    let mut changed = 0usize;
    for action in &report.actions {
        if action.changed {
            changed += 1;
            println!(
                "{verb} {} -> {} ({} -> {})",
                action.from_path.display(),
                action.to_path.display(),
                mode_label(action.from_mode),
                mode_label(action.to_mode),
            );
        } else if !ctx.is_quiet() {
            println!(
                "unchanged {} ({})",
                action.from_path.display(),
                mode_label(action.from_mode),
            );
        }
    }
    ctx.summary(&format!(
        "{changed} of {} launcher(s) targeting {}",
        report.actions.len(),
        mode_label(report.to),
    ));
    Ok(())
}
