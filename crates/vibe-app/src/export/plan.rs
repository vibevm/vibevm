//! What one export writes, per platform (`PROP-059#launcher-runtime`):
//! direct `exe-runner` binaries (or lossless managed scripts), menu metadata,
//! icons, and system-wide CLI commands — planned in memory before any disk
//! write so `--dry-run` and fail-closed preflight operate on exact paths.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime");

use std::collections::BTreeSet;
use std::path::PathBuf;

use vibe_exe_runner_kit::{LauncherMode, RunnerSpec};
use vibe_wire::generated::application_exported as wire;
use vibe_wire::generated::application_launchers_all as all_wire;

use super::entries::{self, EntryText, file_name, slug, unversioned};
use super::runner_emit::{self, EmittedArtifact, SpecInputs};
use super::system_paths::{self, ExportOptions};
use super::{ExportRequest, SystemPlatform};
use crate::error::AppError;
use crate::index::{Index, Installation};
use crate::runners::receipts::ExportedRunnerReceipt;
use crate::storage::Storage;

/// The content of one written file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Body {
    Text { text: String, executable: bool },
    Binary { bytes: Vec<u8>, executable: bool },
    Copy(PathBuf),
}

/// One launcher's files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Planned {
    key: String,
    name: String,
    pub(super) record: PathBuf,
    pub(super) bundle: bool,
    pub(super) files: Vec<(PathBuf, Body)>,
    pub(super) extra: Vec<PathBuf>,
}

impl Planned {
    pub(super) fn entry(&self) -> wire::Entry {
        let mut paths = vec![self.record.display().to_string()];
        paths.extend(self.extra.iter().map(|path| path.display().to_string()));
        wire::Entry {
            key: self.key.clone(),
            name: self.name.clone(),
            paths,
        }
    }
}

/// Complete in-memory export plan before any disk mutation.
pub(super) struct ExportPlan {
    pub(super) entries: Vec<Planned>,
    pub(super) cli_files: Vec<(PathBuf, Vec<u8>)>,
    pub(super) receipts: Vec<ExportedRunnerReceipt>,
    pub(super) target_dirs: Vec<PathBuf>,
}

struct PlanContext<'a> {
    request: &'a ExportRequest<'a>,
    options: &'a ExportOptions,
    storage: &'a Storage,
}

fn icon_files(
    installation: &all_wire::Installation,
    launcher: &all_wire::Launcher,
) -> Vec<all_wire::IconFile> {
    launcher
        .icon_set
        .as_ref()
        .or(installation.icon_set.as_ref())
        .map(|set| {
            set.files
                .iter()
                .filter(|file| file.path.is_some())
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

fn icon_of(files: &[all_wire::IconFile], slot: all_wire::IconSlot) -> Option<PathBuf> {
    files
        .iter()
        .filter(|file| file.slot == slot)
        .max_by_key(|file| file.size)
        .and_then(|file| file.path.as_ref().map(PathBuf::from))
}

fn user_icon(launcher: &all_wire::Launcher) -> Option<String> {
    launcher
        .display_icon
        .clone()
        .filter(|icon| Some(icon) != launcher.icon.resolved.as_ref())
}

fn pick_explicit_icon(
    platform: &SystemPlatform,
    installation: &all_wire::Installation,
    launcher: &all_wire::Launcher,
) -> Option<PathBuf> {
    if let Some(custom) = user_icon(launcher) {
        let path = PathBuf::from(&custom);
        if path.is_file() {
            return Some(path);
        }
    }
    let files = icon_files(installation, launcher);
    let preferred = match platform {
        SystemPlatform::Windows => icon_of(&files, all_wire::IconSlot::Ico)
            .or_else(|| icon_of(&files, all_wire::IconSlot::Png)),
        SystemPlatform::Macos => icon_of(&files, all_wire::IconSlot::Icns)
            .or_else(|| icon_of(&files, all_wire::IconSlot::Png)),
        SystemPlatform::Linux => icon_of(&files, all_wire::IconSlot::Png),
    };
    preferred.or_else(|| {
        launcher
            .display_icon
            .as_deref()
            .map(PathBuf::from)
            .filter(|path| path.is_file())
    })
}

fn emit_for_launcher(
    ctx: &PlanContext<'_>,
    platform: &SystemPlatform,
    inst_wire: &all_wire::Installation,
    inst_record: Option<&Installation>,
    launcher: &all_wire::Launcher,
    ident: &str,
) -> Result<(RunnerSpec, EmittedArtifact), AppError> {
    let explicit_icon = pick_explicit_icon(platform, inst_wire, launcher);
    let unv = unversioned(&launcher.key);
    let gui = matches!(launcher.kind, all_wire::LauncherKind::Gui);
    let spec = runner_emit::resolve_launcher_spec(&SpecInputs {
        settings: ctx.request.settings,
        installation: inst_record,
        storage: ctx.storage,
        launcher_id: &launcher.id,
        launcher_key: &launcher.key,
        unversioned_key: &unv,
        gui,
        scope: ctx.options.scope,
        project_root: ctx.request.project_root,
        fallback_start: &ctx.request.targets.start,
        explicit_icon: explicit_icon.as_deref(),
    });
    let artifact = runner_emit::build_runner_artifact(
        &spec,
        ctx.options.mode,
        platform,
        explicit_icon.as_deref(),
        ident,
        ctx.options.runner_stub.as_deref(),
    )?;
    Ok((spec, artifact))
}

fn make_receipt(
    options: &ExportOptions,
    inst_key: &str,
    launcher_key: &str,
    binary_path: &PathBuf,
    sha256: String,
    spec: RunnerSpec,
) -> ExportedRunnerReceipt {
    ExportedRunnerReceipt {
        key: launcher_key.to_owned(),
        installation_key: inst_key.to_owned(),
        scope: options.scope,
        format: options.mode,
        sha256,
        binary_path: binary_path.display().to_string(),
        cli_paths: Vec::new(),
        spec,
    }
}

/// Plan every launcher's files, system CLI commands, receipts, and target
/// directories for the request's platform and options.
pub(super) fn plan(
    listing: &all_wire::ApplicationLaunchersAll,
    index: &Index,
    storage: &Storage,
    request: &ExportRequest<'_>,
    options: &ExportOptions,
) -> Result<ExportPlan, AppError> {
    let ctx = PlanContext {
        request,
        options,
        storage,
    };
    let rows: Vec<_> = super::exported_rows(listing, request.collection).collect();
    let mut taken = BTreeSet::new();
    let mut entries = Vec::with_capacity(rows.len());
    let mut receipts = Vec::with_capacity(rows.len());
    let mut exported_installations = BTreeSet::new();

    for (inst_wire, launcher) in rows {
        exported_installations.insert(inst_wire.key.clone());
        let mut name = file_name(&launcher.display_name);
        if !taken.insert(name.to_lowercase()) {
            name = format!("{name} ({})", file_name(&launcher.id));
            taken.insert(name.to_lowercase());
        }
        let inst_record = index.installations.get(&inst_wire.key);
        let (planned, receipt) = match request.targets.platform {
            SystemPlatform::Linux => linux(&ctx, inst_wire, inst_record, launcher)?,
            SystemPlatform::Windows => windows(&ctx, inst_wire, inst_record, launcher, &name)?,
            SystemPlatform::Macos => macos(&ctx, inst_wire, inst_record, launcher, &name)?,
        };
        entries.push(planned);
        receipts.push(receipt);
    }

    let cli_files = plan_system_cli(
        index,
        &ctx,
        &exported_installations,
        &mut entries,
        &mut receipts,
    )?;
    let target_dirs = system_paths::collect_target_dirs(
        request.settings,
        request.targets,
        options,
        entries
            .iter()
            .flat_map(|e| e.files.iter().map(|(p, _)| p.as_path()))
            .chain(cli_files.iter().map(|(p, _)| p.as_path())),
    );

    Ok(ExportPlan {
        entries,
        cli_files,
        receipts,
        target_dirs,
    })
}

fn linux(
    ctx: &PlanContext<'_>,
    inst_wire: &all_wire::Installation,
    inst_record: Option<&Installation>,
    launcher: &all_wire::Launcher,
) -> Result<(Planned, ExportedRunnerReceipt), AppError> {
    let menu_root = system_paths::effective_menu_root(ctx.request.targets, ctx.options);
    let runner_dir = system_paths::effective_linux_runner_dir(
        ctx.request.settings,
        ctx.request.targets,
        ctx.options,
    );
    let slug = slug(&launcher.key);
    let theme_name = format!("vibe-{slug}");
    let mut copies: Vec<(PathBuf, Body)> = Vec::new();
    let custom = user_icon(launcher);
    if custom.is_none() {
        let hicolor = menu_root.join("icons").join("hicolor");
        for file in icon_files(inst_wire, launcher) {
            let Some(source) = file.path.as_ref().map(PathBuf::from) else {
                continue;
            };
            let target = match (&file.slot, file.size) {
                (all_wire::IconSlot::Png, Some(size)) => hicolor
                    .join(format!("{size}x{size}"))
                    .join("apps")
                    .join(format!("{theme_name}.png")),
                (all_wire::IconSlot::Svg, _) => hicolor
                    .join("scalable")
                    .join("apps")
                    .join(format!("{theme_name}.svg")),
                _ => continue,
            };
            if copies.iter().all(|(path, _)| *path != target) {
                copies.push((target, Body::Copy(source)));
            }
        }
    }
    let icon = match (&custom, copies.is_empty()) {
        (Some(path), _) => Some(path.clone()),
        (None, false) => Some(theme_name),
        (None, true) => launcher.display_icon.clone(),
    };
    let ident = format!("org.vibevm.launcher.{slug}");
    let (spec, artifact) = emit_for_launcher(
        ctx,
        &SystemPlatform::Linux,
        inst_wire,
        inst_record,
        launcher,
        &ident,
    )?;
    let runner_path = runner_dir.join(&slug);
    let desktop = menu_root
        .join("applications")
        .join(format!("vibe-{slug}.desktop"));
    let text = entries::desktop_entry(&EntryText::from_launcher(
        ctx.request.settings.path(),
        launcher,
        vec![runner_path.display().to_string()],
        icon,
    ));
    let mut extra = vec![runner_path.clone()];
    extra.extend(copies.iter().map(|(path, _)| path.clone()));
    let mut files = vec![
        (
            desktop.clone(),
            Body::Text {
                text,
                executable: false,
            },
        ),
        (
            runner_path.clone(),
            Body::Binary {
                bytes: artifact.bytes,
                executable: true,
            },
        ),
    ];
    files.extend(copies);
    let receipt = make_receipt(
        ctx.options,
        &inst_wire.key,
        &launcher.key,
        &runner_path,
        artifact.sha256,
        spec,
    );
    Ok((
        Planned {
            key: launcher.key.clone(),
            name: launcher.display_name.clone(),
            record: desktop,
            bundle: false,
            files,
            extra,
        },
        receipt,
    ))
}

fn windows(
    ctx: &PlanContext<'_>,
    inst_wire: &all_wire::Installation,
    inst_record: Option<&Installation>,
    launcher: &all_wire::Launcher,
    name: &str,
) -> Result<(Planned, ExportedRunnerReceipt), AppError> {
    let menu_root = system_paths::effective_menu_root(ctx.request.targets, ctx.options);
    let folder = ctx
        .request
        .collection
        .map(str::to_owned)
        .or_else(|| inst_wire.menu_group.clone())
        .map(|group| file_name(&group));
    let directory = match folder {
        Some(folder) => menu_root.join(folder),
        None => menu_root,
    };
    let ext = match ctx.options.mode {
        LauncherMode::Binary => "exe",
        LauncherMode::Script => "cmd",
    };
    let launcher_path = directory.join(format!("{name}.{ext}"));
    let ident = format!("org.vibevm.launcher.{}", slug(&launcher.key));
    let (spec, artifact) = emit_for_launcher(
        ctx,
        &SystemPlatform::Windows,
        inst_wire,
        inst_record,
        launcher,
        &ident,
    )?;
    let receipt = make_receipt(
        ctx.options,
        &inst_wire.key,
        &launcher.key,
        &launcher_path,
        artifact.sha256,
        spec,
    );
    Ok((
        Planned {
            key: launcher.key.clone(),
            name: launcher.display_name.clone(),
            record: launcher_path.clone(),
            bundle: false,
            files: vec![(
                launcher_path,
                Body::Binary {
                    bytes: artifact.bytes,
                    executable: true,
                },
            )],
            extra: Vec::new(),
        },
        receipt,
    ))
}

fn macos(
    ctx: &PlanContext<'_>,
    inst_wire: &all_wire::Installation,
    inst_record: Option<&Installation>,
    launcher: &all_wire::Launcher,
    name: &str,
) -> Result<(Planned, ExportedRunnerReceipt), AppError> {
    const EXECUTABLE: &str = "vibe-launcher";
    let menu_root = system_paths::effective_menu_root(ctx.request.targets, ctx.options);
    let bundle = menu_root.join(format!("{name}.app"));
    let contents = bundle.join("Contents");
    let executable_path = contents.join("MacOS").join(EXECUTABLE);
    let identifier = format!("org.vibevm.launcher.{}", slug(&launcher.key));
    let (spec, artifact) = emit_for_launcher(
        ctx,
        &SystemPlatform::Macos,
        inst_wire,
        inst_record,
        launcher,
        &identifier,
    )?;
    let text = EntryText::from_launcher(
        ctx.request.settings.path(),
        launcher,
        vec![spec.target.clone()],
        None,
    );
    let mut files = vec![
        (
            contents.join("Info.plist"),
            Body::Text {
                text: entries::info_plist(
                    &text,
                    &identifier,
                    EXECUTABLE,
                    artifact.icns_bytes.as_ref().map(|_| "icon.icns"),
                ),
                executable: false,
            },
        ),
        (
            executable_path.clone(),
            Body::Binary {
                bytes: artifact.bytes,
                executable: true,
            },
        ),
    ];
    if let Some(icns_bytes) = artifact.icns_bytes {
        files.push((
            contents.join("Resources").join("icon.icns"),
            Body::Binary {
                bytes: icns_bytes,
                executable: false,
            },
        ));
    }
    let receipt = make_receipt(
        ctx.options,
        &inst_wire.key,
        &launcher.key,
        &executable_path,
        artifact.sha256,
        spec,
    );
    Ok((
        Planned {
            key: launcher.key.clone(),
            name: launcher.display_name.clone(),
            record: bundle,
            bundle: true,
            files,
            extra: Vec::new(),
        },
        receipt,
    ))
}

fn plan_system_cli(
    index: &Index,
    ctx: &PlanContext<'_>,
    exported_installations: &BTreeSet<String>,
    entries: &mut [Planned],
    receipts: &mut Vec<ExportedRunnerReceipt>,
) -> Result<Vec<(PathBuf, Vec<u8>)>, AppError> {
    let Some(cli_dir) = system_paths::effective_cli_dir(ctx.options) else {
        return Ok(Vec::new());
    };
    let mut seen_cmds = BTreeSet::new();
    let mut cli_files = Vec::new();
    for (inst_key, inst) in &index.installations {
        if inst.lifecycle.hidden || inst.public_commands.is_empty() {
            continue;
        }
        if ctx.request.collection.is_some() && !exported_installations.contains(inst_key) {
            continue;
        }
        if let Some(default_key) = index.default_of(&inst.slot)
            && default_key != inst_key
        {
            continue;
        }
        for cmd in &inst.public_commands {
            if !seen_cmds.insert(cmd.name.clone()) {
                continue;
            }
            let launcher_key = crate::catalog::launcher_key(inst_key, &cmd.launcher);
            let unv = unversioned(&launcher_key);
            let spec = runner_emit::resolve_launcher_spec(&SpecInputs {
                settings: ctx.request.settings,
                installation: Some(inst),
                storage: ctx.storage,
                launcher_id: &cmd.launcher,
                launcher_key: &launcher_key,
                unversioned_key: &unv,
                gui: false,
                scope: ctx.options.scope,
                project_root: ctx.request.project_root,
                fallback_start: &ctx.request.targets.start,
                explicit_icon: None,
            });
            let ident = format!("org.vibevm.cli.{}", cmd.name);
            let artifact = runner_emit::build_runner_artifact(
                &spec,
                ctx.options.mode,
                &ctx.request.targets.platform,
                None,
                &ident,
                ctx.options.runner_stub.as_deref(),
            )?;
            let cli_path = system_paths::system_cli_path(
                &ctx.request.targets.platform,
                &cli_dir,
                &cmd.name,
                ctx.options.mode,
            );
            let cli_path_str = cli_path.display().to_string();
            cli_files.push((cli_path.clone(), artifact.bytes));
            if let Some(planned) = entries.iter_mut().find(|e| e.key == launcher_key) {
                planned.extra.push(cli_path);
            }
            if let Some(existing) = receipts.iter_mut().find(|r| r.key == launcher_key) {
                if !existing.cli_paths.contains(&cli_path_str) {
                    existing.cli_paths.push(cli_path_str);
                }
            } else {
                receipts.push(ExportedRunnerReceipt {
                    key: launcher_key,
                    installation_key: inst_key.clone(),
                    scope: ctx.options.scope,
                    format: ctx.options.mode,
                    sha256: artifact.sha256,
                    binary_path: cli_path_str.clone(),
                    cli_paths: vec![cli_path_str],
                    spec,
                });
            }
        }
    }
    Ok(cli_files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_slug_and_the_started_spelling_drop_the_version() {
        let key = "org.example/editor@1.0.0#edit";
        assert_eq!(unversioned(key), "org.example/editor#edit");
        assert_eq!(slug(key), "org.example-editor-edit");
        assert_eq!(file_name("A/B: \"c\"."), "A-B- -c-");
        assert_eq!(file_name("  "), "launcher");
    }
}
