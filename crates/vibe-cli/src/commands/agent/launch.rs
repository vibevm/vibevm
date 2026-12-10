//! Resolve launchers and compose PROP-076 delivery independently of the child working directory.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-076#SYS-SOFT-LAUNCH");

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use vibe_app::{AgentsConfig, AppError};
use vibe_core::manifest::TargetOs;
use vibe_workspace::boot_artifacts::build_node_prompt;
use vibe_workspace::system_prompt::{
    CodexProfile, HarnessKind, build_remedy, host_mismatch_warning, worker_prefix_flags,
};

use crate::commands::app::global;
use crate::commands::prompt;
use crate::output;

use super::launchers;

#[path = "launch/agent_types.rs"]
mod agent_types;
#[path = "launch/prefix_flags.rs"]
pub(crate) mod prefix_flags;
#[path = "launch/route.rs"]
mod route;
#[path = "launch/soft.rs"]
mod soft;
#[path = "launch/worker_prefix.rs"]
mod worker_prefix;
use route::admit_route_kind;
#[path = "launch/preview.rs"]
mod preview;
#[path = "launch/process.rs"]
pub(crate) mod process;
#[path = "launch/request.rs"]
mod request;
#[path = "launch/stealth_boot.rs"]
mod stealth_boot;
#[path = "launch/store_access.rs"]
mod store_access;
pub(crate) use process::{ChildOutcome, LaunchDisposition};
pub(crate) use request::Request;
#[path = "launch/worktree_exit.rs"]
pub(crate) mod worktree_exit;
#[path = "launch/worktree_mods.rs"]
pub(crate) mod worktree_mods;
use store_access::StoreAccess;

pub(crate) fn resolve_explicit_dir(base: &Path, raw: &Path, flag: &str) -> Result<PathBuf> {
    let candidate = if raw.is_absolute() {
        raw.to_path_buf()
    } else {
        base.join(raw)
    };
    let canonical = candidate
        .canonicalize()
        .with_context(|| format!("{flag} directory does not exist: {}", candidate.display()))?;
    anyhow::ensure!(
        canonical.is_dir(),
        "{flag} must be a directory: {}",
        canonical.display()
    );
    Ok(canonical)
}

/// Resolve which VibeVM project supplies specs/boot/deps for a launch in `target`.
/// Priority: explicit `--vibe-dir` > in-repo `vibe.toml` > bound stealth override > fallback.
pub(crate) fn resolve_source_project(
    cwd: &Path,
    target: &Path,
    explicit_vibe_dir: Option<&Path>,
    fallback_kind: &'static str,
) -> Result<(PathBuf, &'static str)> {
    if let Some(raw) = explicit_vibe_dir {
        let dir = resolve_explicit_dir(cwd, raw, "--vibe-dir")?;
        anyhow::ensure!(
            dir.join("vibe.toml").is_file(),
            "--vibe-dir does not contain a `vibe.toml` manifest: {}",
            dir.display()
        );
        return Ok((dir, "explicit-vibe-dir"));
    }
    if target.join("vibe.toml").try_exists()? {
        return Ok((target.to_path_buf(), "in-repo"));
    }
    if vibe_workspace::user_project::stealth::Repository::discover(target).is_ok()
        && let Some(settings) = vibe_core::settings::settings_dir()
        && let Some(stealth_root) =
            vibe_workspace::user_project::stealth::resolve_stealth_override_for_path(
                &settings, target,
            )?
    {
        return Ok((stealth_root, "stealth-override"));
    }
    Ok((target.to_path_buf(), fallback_kind))
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-076#SYS-SOFT-LAUNCH")]
pub(crate) fn run(ctx: &output::Context, argv: Vec<String>, offline: bool) -> Result<i32> {
    let request = Request::parse(argv, false)?;
    let cwd = std::env::current_dir()?;
    if request.mods.target != worktree_mods::WorktreeTarget::Plain || request.pick {
        let mut env = vibe_wt::WtEnv::from_process();
        env.offline |= offline;
        return crate::commands::wt::agent::launch_request(ctx, &cwd, &env, false, request);
    }
    let target = match request.source_dir.as_deref() {
        Some(raw) => resolve_explicit_dir(&cwd, raw, "--source-dir")?,
        None => cwd.clone(),
    };
    let (source_root, source_kind) =
        resolve_source_project(&cwd, &target, request.vibe_dir.as_deref(), "in-repo")?;
    Ok(launch_at(
        ctx,
        &target,
        &source_root,
        source_kind,
        request,
        LaunchDisposition::Replace,
    )?
    .code)
}

pub(crate) fn launch_at(
    ctx: &output::Context,
    target_dir: &Path,
    source_root: &Path,
    source_kind: &str,
    request: Request,
    disposition: LaunchDisposition,
) -> Result<ChildOutcome> {
    let Request {
        name,
        prefix: options,
        worker: worker_prefix,
        mut native,
        no_store,
        dry_run,
        json,
        mods,
        ..
    } = request;
    let name = name.context("missing launcher name")?;
    launchers::refuse_project_launchers(source_root)?;
    let settings = global::settings_root()?;
    let config = AgentsConfig::load(&settings).map_err(AppError::from)?;
    let launcher = launchers::resolve(&settings, &config, &name)?;
    options.validate(launcher.kind)?;
    let store = StoreAccess::resolve(source_root, launcher.kind, no_store)?;
    let child_env = process::ChildEnv {
        cwd: target_dir,
        store: store.value.as_deref(),
    };
    let exec = |kind, command: &[String], env: &[_], scrub: &[&str]| {
        process::execute(disposition, target_dir, &store, kind, command, env, scrub)
    };
    let mut native_arguments = launcher.command[1..].to_vec();
    native_arguments.extend_from_slice(&native);
    if worker_prefix {
        worker_prefix::admit(launcher.kind, &native_arguments)?;
    }
    // Store grants and out-of-tree Vibe project read access precede user arguments.
    let mut rest = store.flags.clone();
    rest.extend(stealth_boot::access_flags(
        source_root,
        target_dir,
        launcher.kind,
        no_store,
    )?);
    rest.append(&mut native);
    if dry_run {
        return preview::Preview {
            launcher: &launcher,
            source: source_root,
            source_kind,
            target: (source_kind != "pending").then_some(target_dir),
            worktree_target: &mods.target,
            store: &store,
            args: &rest,
            options: &options,
        }
        .emit(ctx, json);
    }
    if let Some(note) = &store.note {
        ctx.diagnostic(note);
    }
    let soft =
        |launcher: &launchers::Launcher, rest: &[String], problem: &prompt::Undeliverable| {
            eprintln!(
                "{}",
                soft::soft_warning(&launcher.name, problem, crate::output::language::viewport())
            );
            let mut command = launcher.command.clone();
            command.extend_from_slice(rest);
            exec(launcher.kind, &command, &[], &scrub(launcher.kind))
        };
    if matches!(launcher.kind, HarnessKind::Pi | HarnessKind::Qwen) {
        let program = launcher.command.first().context("empty agent launcher")?;
        if let Err(error) = super::program::locate(program).and_then(|path| {
            if path.try_exists()? {
                Ok(path)
            } else {
                bail!("selected launcher executable is missing")
            }
        }) {
            // This is only a recommendation. Never install a wrapper, invoke setup,
            // or replace the user's command with the canonical executable.
            let alias = launcher.name.replace('\'', "'\"'\"'");
            return Err(error).context(format!(
                "selected launcher unavailable; optional metadata-only setup: vibe ai setup --from-agent-alias '{alias}' (does not install or retry the launcher)"
            ));
        }
    }

    if launcher.kind == HarnessKind::Hermes
        && let Some(request) = super::native::hermes_ready_session::parse(&native_arguments)?
    {
        let program =
            super::program::locate(launcher.command.first().context("empty Hermes launcher")?)?;
        // Explicit transport is not prompt delivery: never compose, bind a
        // plugin, or silently enter this route after a delivery failure.
        return super::native::hermes_ready_session::run(
            settings.path(),
            &program,
            request,
            &child_env,
        );
    }
    // READY above is local-only attachment. Every other unqualified harness
    // must refuse an explicitly selected corporate route before native effects.
    admit_route_kind(launcher.kind, &native_arguments)?;
    let native_selection = if launcher.kind == HarnessKind::Hermes
        && super::native::hermes_selected::requested(&native_arguments)
    {
        let program =
            super::program::locate(launcher.command.first().context("empty Hermes launcher")?)?;
        Some(super::native::hermes_selected::Selection::start(
            settings.path(),
            &program,
            &child_env,
            &native_arguments,
        )?)
    } else {
        None
    };
    let effective_cwd = native_selection
        .as_ref()
        .map(|selection| selection.cwd().to_path_buf())
        .unwrap_or_else(|| source_root.to_path_buf());

    // **The workspace is opened after the launcher is resolved, and a
    // directory that is not a project is a soft launch.** `vibe agent` is a
    // launcher before it is a delivery mechanism, so it has to work in a
    // scratch directory too; refusing there would be the same defect P9
    // found in the opted-out branch, one directory wider.
    let selected = match prompt::select(&effective_cwd, None) {
        Ok(selected) => selected,
        Err(error) => {
            if let Some(selection) = native_selection {
                ctx.diagnostic(&format!(
                    "selected Hermes project prefix unavailable; native read delivery only ({error})"
                ));
                return selection.launch(None);
            }
            return soft(
                &launcher,
                &rest,
                &prompt::Undeliverable::hard(
                    "this directory is not a vibe project".to_owned(),
                    "`vibe init`".to_owned(),
                ),
            );
        }
    };

    let policy = options.resolve(launcher.kind, Some(&selected.manifest))?;
    if let Some(note) = policy.read_note() {
        hints(ctx, &[note]);
        if let Some(selection) = native_selection {
            return selection.launch(None);
        }
        agent_types::withdraw(ctx, launcher.kind, &selected);
        return exec(
            launcher.kind,
            &[launcher.command.as_slice(), &rest].concat(),
            &[],
            &scrub(launcher.kind),
        );
    }
    // Recompose first, so the slot carries the files as they are now.
    let built = build_node_prompt(&selected.workspace, &selected.node_rel);
    if !ctx.is_quiet() {
        eprintln!("{}", prompt::summary_line(&built));
    }
    // **A failed build is a soft launch, and never an older lane.** The
    // file that happens to be on disk is the previous build's, or half of
    // this one's; delivering it would put bytes in the slot that are not
    // this project's boot lane, which is worse than delivering none.
    if let Err(error) = built {
        if let Some(selection) = native_selection {
            ctx.diagnostic(&format!(
                "selected Hermes project prefix could not be built; native read delivery only ({error})"
            ));
            return selection.launch(None);
        }
        agent_types::withdraw(ctx, launcher.kind, &selected);
        return soft(
            &launcher,
            &rest,
            &prompt::Undeliverable::hard(
                format!("the boot prefix could not be built ({error})"),
                format!("run `{}`", build_remedy(&selected.node_rel)),
            ),
        );
    }

    // A project that never opted in has no lane to put in the slot. That is
    // not a delivery failure but an absence of anything to deliver, so it
    // stays a note rather than a warning: the harness boots exactly as it
    // would without `vibe`, by reading the files its instruction file's
    // block names, and a launcher stays usable in every project.
    let opted_in = match prompt::opted_in(&selected) {
        Ok(opted_in) => opted_in,
        Err(error) => {
            if let Some(selection) = native_selection {
                ctx.diagnostic(&format!(
                    "selected Hermes project prefix unavailable; native read delivery only ({error})"
                ));
                return selection.launch(None);
            }
            agent_types::withdraw(ctx, launcher.kind, &selected);
            return soft(
                &launcher,
                &rest,
                &prompt::Undeliverable::hard(
                    format!("this node's prefix could not be read ({error:#})"),
                    format!("run `{}`", build_remedy(&selected.node_rel)),
                ),
            );
        }
    };
    if !opted_in {
        if source_root != target_dir {
            let (lane_path, lane_bytes) = stealth_boot::write_lane(source_root)?;
            if let Some(selection) = native_selection {
                return selection.launch(Some(&lane_path));
            }
            if matches!(launcher.kind, HarnessKind::Pi | HarnessKind::Hermes) {
                let (program, standing) = launcher
                    .command
                    .split_first()
                    .context("empty native Pi launcher")?;
                let program = super::program::locate(program)?;
                let mut arguments = standing.to_vec();
                arguments.extend(rest);
                let prepared = if launcher.kind == HarnessKind::Hermes {
                    super::native::prepare_hermes(
                        settings.path(),
                        &program,
                        &lane_path,
                        target_dir,
                        &arguments,
                    )?
                } else {
                    super::native::prepare_pi(
                        settings.path(),
                        &program,
                        &lane_path,
                        target_dir,
                        &arguments,
                    )?
                };
                return exec(launcher.kind, &prepared.command, &[], &[]);
            }
            let node_id = selected
                .manifest
                .consumer_node()
                .map(|n| n.name.to_owned())
                .unwrap_or_else(|| selected.node_rel.clone());
            let (composed, agy) = stealth_boot::compose_flags(
                launcher.kind,
                &node_id,
                &lane_path,
                &lane_bytes,
                policy.carrier,
                settings.path(),
            )?;
            if let Some(profile) = &composed.profile {
                write_profile(profile)?;
            }
            let mut command: Vec<String> = launcher.command.clone();
            command.extend(composed.flags.iter().cloned());
            command.extend(rest.iter().cloned());
            if let Some((plan, bytes)) = agy {
                vibe_workspace::system_prompt::agy::materialize_agy_carrier(
                    &plan,
                    &super::paths::agent_path(settings.path().into()),
                    &bytes,
                )?;
            }
            let scrub = if composed.env.is_empty() {
                scrub(launcher.kind)
            } else {
                Vec::new()
            };
            return exec(launcher.kind, &command, &composed.env, &scrub);
        }
        if let Some(selection) = native_selection {
            return selection.launch(None);
        }
        hints(
            ctx,
            &[format!(
                "{name} starts unchanged · vibe prompt init opts this project in"
            )],
        );
        let mut command: Vec<String> = launcher.command.clone();
        command.extend(rest);
        agent_types::withdraw(ctx, launcher.kind, &selected);
        return exec(launcher.kind, &command, &[], &scrub(launcher.kind));
    }

    if let Some(selection) = native_selection {
        let prefix = prompt::native_launch_lane(ctx, &selected)?;
        return selection.launch(Some(&prefix));
    }

    if matches!(launcher.kind, HarnessKind::Pi | HarnessKind::Hermes) {
        let prefix = prompt::native_launch_lane(ctx, &selected)?;
        let (program, standing) = launcher
            .command
            .split_first()
            .context("empty native Pi launcher")?;
        let program = super::program::locate(program)?;
        let mut arguments = standing.to_vec();
        arguments.extend(rest);
        let prepared = if launcher.kind == HarnessKind::Hermes {
            super::native::prepare_hermes(
                settings.path(),
                &program,
                &prefix,
                target_dir,
                &arguments,
            )?
        } else {
            super::native::prepare_pi(settings.path(), &program, &prefix, target_dir, &arguments)?
        };
        return exec(launcher.kind, &prepared.command, &[], &[]);
    }

    let mismatch = host_mismatch_warning(
        selected
            .manifest
            .system_prompt
            .as_ref()
            .map(|section| section.host)
            .unwrap_or_default(),
        TargetOs::current(),
    );
    if let Some(warning) = mismatch {
        hints(ctx, &[warning]);
    }

    // **Any answer but "deliver this" starts the harness bare.** The
    // composition's own refusals are reached only by the surface that
    // prints — `vibe agent` has already asked the opt-in question — so an
    // error here is a reason nobody foresaw, and a reason nobody foresaw is
    // still not a reason to leave a developer without a session.
    let composed = match prompt::compose_launch_flags(
        ctx,
        &selected,
        launcher.kind,
        Some(&launcher),
        &rest,
        policy,
    ) {
        Ok(composed) => composed,
        Err(error) => {
            agent_types::withdraw(ctx, launcher.kind, &selected);
            return soft(
                &launcher,
                &rest,
                &prompt::Undeliverable::hard(
                    format!("the launch flags could not be composed ({error:#})"),
                    format!("run `{}`", build_remedy(&selected.node_rel)),
                ),
            );
        }
    };
    if let Some(undeliverable) = &composed.undeliverable {
        agent_types::withdraw(ctx, launcher.kind, &selected);
        return soft(&launcher, &rest, undeliverable);
    }
    let lane = composed.lane.clone();
    let agy = composed.agy;
    let composed = composed.flags;
    // **C2 — `vibe agent` injects only for a harness in `launch` delivery**,
    // so the conflict question is asked only when vibe is about to pass the
    // slot flag itself. In `read` delivery it passes none, and a user's own
    // slot flag then conflicts with nothing — the same reasoning the
    // opted-out branch above already applies (`HARNESS-DELIVERY.md` §4).
    if agy.is_some() {
        prefix_flags::check_agy_conflict(policy.carrier, &native_arguments)?;
    } else if !composed.flags.is_empty() || !composed.env.is_empty() {
        refuse_conflicting(launcher.kind, &rest)?;
    }
    let mut notes = composed.notes.clone();
    if launcher.kind == HarnessKind::Claude && resumes(&rest) {
        notes.push(RESUME_NOTE.to_owned());
    }
    hints(ctx, &notes);
    if let Some(profile) = &composed.profile {
        write_profile(profile)?;
    }
    agent_types::refresh(ctx, launcher.kind, &selected, lane.as_deref());
    let mut command: Vec<String> = launcher.command.clone();
    command.extend(composed.flags.iter().cloned());
    if worker_prefix && let Some(lane) = &lane {
        command.extend(worker_prefix_flags(launcher.kind, lane));
    }
    command.extend(rest.iter().cloned());
    let scrub = if composed.env.is_empty() {
        scrub(launcher.kind)
    } else {
        Vec::new()
    };
    if let Some((plan, bytes)) = agy
        && let Err(error) = vibe_workspace::system_prompt::agy::materialize_agy_carrier(
            &plan,
            &super::paths::agent_path(settings.path().into()),
            &bytes,
        )
    {
        return soft(
            &launcher,
            &rest,
            &prompt::Undeliverable::hard(
                format!("cannot publish agy carrier: {error}"),
                "check your settings directory permissions".into(),
            ),
        );
    }
    exec(launcher.kind, &command, &composed.env, &scrub)
}

/// Variables of **vibe's own** that must not ride into a child this launch
/// delivers nothing to.
///
/// **One carrier needs this and the others cannot.** Codex's profile is
/// selected by a flag and OpenCode's document travels in a variable whose
/// value *is* the document, so a launch that passes neither delivers
/// nothing by construction. Qwen Code's carrier is a **path**, and a path
/// an outer vibe-launched session exported is still valid in this child —
/// so a session the warning just told the developer has no boot lane would
/// quietly have the outer session's one. Only a file inside vibe's own
/// carrier directory is removed; a `QWEN_SYSTEM_IDENTITY_MD` of the user's
/// own is theirs (`#SYS-QWEN`, `#SYS-SOFT-LAUNCH`).
fn scrub(kind: HarnessKind) -> Vec<&'static str> {
    if kind != HarnessKind::Qwen {
        return Vec::new();
    }
    global::settings_root()
        .ok()
        .and_then(|settings| prompt::inherited_carrier_to_scrub(&settings))
        .into_iter()
        .collect()
}

/// Write Codex's launch-time profile file into `$CODEX_HOME`.
///
/// Written by `vibe agent` and by nothing else — never by an install, which
/// has no business writing outside the project, and never by `vibe prompt
/// flags`, which only prints. `$CODEX_HOME` defaults to `~/.codex`, as Codex
/// itself resolves it (decision D4).
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "ambient-env: `$CODEX_HOME` is the harness's OWN variable, and \
              the file must land where the Codex this launch is about to \
              exec will look for it. Resolving it at the composition root \
              and threading it in would hand the write a value captured \
              before the launch was decided — a different fact from \
              `where will this child read its profile`, and the one place \
              where reading it later than the root is the correctness \
              requirement rather than a convenience"
)]
fn write_profile(profile: &CodexProfile) -> Result<()> {
    let home = match std::env::var_os("CODEX_HOME") {
        Some(home) => PathBuf::from(home),
        None => dirs::home_dir()
            .context("resolving the home directory for `$CODEX_HOME`")?
            .join(".codex"),
    };
    std::fs::create_dir_all(&home).with_context(|| format!("creating `{}`", home.display()))?;
    let path = home.join(&profile.file_name);
    std::fs::write(&path, &profile.body).with_context(|| format!("writing `{}`", path.display()))
}

use soft::{RESUME_NOTE, hints, refuse_conflicting, resumes};
