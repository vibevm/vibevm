//! The `vibe install` command boundary: prepare, execute under one borrowed
//! recorder, finalise, render.
//!
//! This is one of exactly TWO places in the binary that may call the command
//! core's `prepare`/`finalize` (the other is `lifecycle::execute`). Everything
//! below only ever borrows `Option<&TraceRun>`.
//!
//! ## Why preparation is its own cell
//!
//! Compile-trace activation needs the selected manifest, and the run identity
//! needs the activation, and the metadata needs the identity — while the
//! existing order (config, then identity, then manifest) is characterised, and
//! `vibe install --git` REWRITES the manifest a few lines later. Doing this
//! inline meant either moving the manifest read (changing which error a
//! malformed manifest produces and when a run directory is allocated) or
//! reading the file twice (racing the command's own rewrite).
//!
//! So preparation takes one snapshot, answers activation from it, selects one
//! identity, opens at most one recorder, and hands the snapshot on. The
//! execution below consumes it at the original boundary. `main` reads no
//! config, no manifest, no workspace and no clock.
//!
//! ## Why nothing may escape between `prepare` and `finalize`
//!
//! An open recorder holds the project's cooperative lock and leaves its index
//! `running` on disk. A `?` that jumped out between the two would release the
//! lock by dropping the handle while leaving a run that claims, forever, to be
//! in progress. So the whole executed region is one function returning
//! [`CommandExit`] — a value, not a `Result` — and every error inside it is
//! classified into that value.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-054#OBS-TRACE");

use specmark::spec;
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result};
use vibe_core::user_config::UserConfig;
use vibe_lifecycle::{LifecycleLease, RunMetadata};

use crate::cli::InstallArgs;
use crate::commands::compile_trace::{self, CommandExit, RegisteredReportDraft, TracePreparation};
use crate::output;

use super::confirm::{ConfirmationScope, UserProjectAction};
use super::{
    InstallDisposition, InstallDraft, InstallExecution, InstallRun, PreparedSelection,
    SelectedManifest, acquire_lease, resolve_project_root,
};

/// Everything `vibe install` reads before it may compile.
///
/// One config load, one manifest snapshot, one workspace. Execution below
/// consumes exactly these — it re-reads none of them, so the tree the trace
/// was locked against is the tree the install works on.
struct PreparedInstall {
    /// The workspace mutation lease, acquired BEFORE the config/manifest/
    /// workspace reads below: the locator epoch discovers the root, the
    /// lease pins it, and only then may execution read the tree.
    lease: Arc<LifecycleLease>,
    user_config: UserConfig,
    metadata: RunMetadata,
    /// The ONE selected-world provenance bundle: root, snapshot and tree, as a
    /// single value execution cannot be handed piecemeal.
    selection: PreparedSelection,
    trace: TracePreparation,
}

/// Read once, select one identity, open at most one recorder.
fn prepare_direct_install(
    ctx: &output::Context,
    args: &InstallArgs,
    root_offline: bool,
) -> Result<PreparedInstall> {
    let project_root = resolve_project_root(&args.path)?;
    // The OUTERMOST lock, before the config, manifest, workspace and identity
    // reads below: everything execution consumes is a post-acquisition
    // snapshot. A contended workspace refuses here, typed, having allocated
    // nothing but the infrastructure lock file itself.
    let lease = acquire_lease(&project_root)?;
    // Before the identity, and before anything is allocated: a malformed user
    // config must still fail ahead of the run-directory allocation.
    let user_config = UserConfig::load().context("loading the user config")?;
    let offline = output::resolve_offline(root_offline || args.offline, user_config.net.offline);
    // The ONE read of this command's selected `vibe.toml`, and the ONE tree
    // built from it. A malformed manifest yields no workspace here and no
    // trace storage below, and its stored error is consumed at the boundary
    // that has always reported it — after the identity is selected.
    let selection = SelectedManifest::read(&project_root).prepare();
    let requested = "install";
    let chain = vec!["validate".to_string(), "install".to_string()];
    let trace_request = selection.request(args.trace_compile);
    let prelude = crate::commands::lifecycle::run_prelude(
        ctx,
        selection,
        lease.clone(),
        requested,
        &chain,
        args.force,
        trace_request,
    )
    .context("selecting the install lifecycle run identity")?;
    let metadata = RunMetadata {
        requested: requested.to_string(),
        chain,
        offline,
        assume_yes: ctx.explicit_consent(args.assume_yes),
        agent_mode: ctx.agent_mode(),
        force: args.force,
        // The EFFECTIVE bit the selector computed — an adopted run's sticky
        // trace bit, not the raw request, so a resume cannot rewrite a traced
        // run's header back to untraced.
        trace_compile: prelude.identity.compile_trace,
        run_id: prelude.identity.run_id.clone(),
        started: prelude.identity.started.clone(),
        selected: prelude.selected.clone(),
    };
    let trace = prelude.prepare_trace(&now);
    Ok(PreparedInstall {
        lease: prelude.lease,
        user_config,
        metadata,
        selection: prelude.selection,
        trace,
    })
}

/// `vibe install`, end to end.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-054#OBS-TRACE")]
pub(crate) fn run(
    ctx: &output::Context,
    args: InstallArgs,
    embedded_root: Option<PathBuf>,
    root_offline: bool,
) -> Result<()> {
    run_with_scope(
        ctx,
        args,
        embedded_root,
        root_offline,
        ConfirmationScope::Project,
        true,
    )
}

/// Opt-in only from the actual post-install project application dispatcher.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-054#OBS-TRACE")]
pub(crate) fn run_project_applications(
    ctx: &output::Context,
    args: InstallArgs,
    embedded_root: Option<PathBuf>,
    root_offline: bool,
) -> Result<Option<super::report::FinalOutput>> {
    let output = (!ctx.is_json()).then(Default::default);
    run_with_scope_selected(
        ctx,
        args,
        embedded_root,
        root_offline,
        ConfirmationScope::ProjectApplications,
        Completion {
            selected: None,
            output: output.clone(),
            project_sdd: true,
        },
    )?;
    Ok(output
        .and_then(std::sync::Arc::into_inner)
        .and_then(std::sync::OnceLock::into_inner))
}

#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-054#OBS-TRACE")]
pub(crate) fn run_user_project(
    ctx: &output::Context,
    args: InstallArgs,
    embedded_root: Option<PathBuf>,
    root_offline: bool,
    action: UserProjectAction,
) -> Result<()> {
    run_with_scope(
        &ctx.progress_child(),
        args,
        embedded_root,
        root_offline,
        ConfirmationScope::UserProject {
            notice: ctx,
            action,
        },
        false,
    )
}

pub(crate) struct SelectedRouting {
    pub source: vibe_package_source::RegistryPackageSource,
    pub roots: Vec<vibe_registry::source_candidates::RetainedSourceCandidate>,
}
struct SelectedSource<'a> {
    original: std::sync::Mutex<Option<vibe_package_source::RegistryPackageSource>>,
    roots: Vec<vibe_registry::source_candidates::RetainedSourceCandidate>,
    ordinary: &'a super::CliPackageSourceFactory<'a>,
}
impl vibe_orchestrator::ports::PackageSourceFactory for SelectedSource<'_> {
    fn build(
        &self,
        input: vibe_orchestrator::ports::PackageSourceBuild<'_>,
    ) -> Result<Box<dyn vibe_orchestrator::ports::PackageSource>> {
        let source = self
            .original
            .lock()
            .map_err(|_| anyhow::anyhow!("routing source unavailable"))?
            .take()
            .ok_or_else(|| anyhow::anyhow!("routing source was already consumed"))?;
        let ordinary = self.ordinary.build_source(input)?;
        Ok(Box::new(
            ordinary.with_selected_continuation(source, self.roots.clone()),
        ))
    }
}
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-054#OBS-TRACE")]
pub(crate) fn run_selected(
    ctx: &output::Context,
    args: InstallArgs,
    embedded_root: Option<PathBuf>,
    root_offline: bool,
    selected: SelectedRouting,
) -> Result<()> {
    run_with_scope_selected(
        ctx,
        args,
        embedded_root,
        root_offline,
        ConfirmationScope::Project,
        Completion {
            selected: Some(selected),
            output: None,
            project_sdd: true,
        },
    )
}

pub(super) fn run_with_scope(
    ctx: &output::Context,
    args: InstallArgs,
    embedded_root: Option<PathBuf>,
    root_offline: bool,
    scope: ConfirmationScope<'_>,
    project_sdd: bool,
) -> Result<()> {
    run_with_scope_selected(
        ctx,
        args,
        embedded_root,
        root_offline,
        scope,
        Completion {
            selected: None,
            output: None,
            project_sdd,
        },
    )
}
/// This invocation's selected source and optional final-presentation handoff.
struct Completion {
    project_sdd: bool,
    selected: Option<SelectedRouting>,
    output: Option<super::report::OutputSlot>,
}

fn run_with_scope_selected(
    ctx: &output::Context,
    args: InstallArgs,
    embedded_root: Option<PathBuf>,
    root_offline: bool,
    scope: ConfirmationScope<'_>,
    completion: Completion,
) -> Result<()> {
    super::project_mcp::validate_syntax(&args.register_mcp)?;
    let _input_display = args
        .packages
        .iter()
        .any(|raw| {
            vibe_core::PackageRef::parse(raw).is_ok_and(|reference| !reference.is_qualified())
        })
        .then(|| ctx.defer_input_progress());
    let overall = ctx.progress().task("Installing packages");
    let scoped = ctx.with_progress_scope(overall.progress());
    let display = crate::commands::app::display::StepDisplay::open(&scoped, &args.steps);
    let mut args = args;
    args.steps.log = Some(match display.log_mode() {
        crate::commands::app::display::LogMode::Live => crate::cli::AppLogArg::Live,
        crate::commands::app::display::LogMode::Tail => crate::cli::AppLogArg::Tail,
        crate::commands::app::display::LogMode::Quiet => crate::cli::AppLogArg::Quiet,
    });
    display.around(&scoped, || {
        run_observed(
            &scoped,
            args,
            embedded_root,
            root_offline,
            &overall,
            scope,
            completion,
        )
    })
}

const LEGACY_FEATURES_NOTE: &str = "note: legacy feature flags are recorded only in vibe.lock; declare durable choices under [requires.configurations] in vibe.toml";

fn run_observed(
    ctx: &output::Context,
    args: InstallArgs,
    embedded_root: Option<PathBuf>,
    root_offline: bool,
    overall: &vibe_core::progress::ProgressTask,
    scope: ConfirmationScope<'_>,
    completion: Completion,
) -> Result<()> {
    let PreparedInstall {
        lease,
        user_config,
        metadata,
        selection,
        trace,
    } = match prepare_direct_install(ctx, &args, root_offline) {
        Ok(prepared) => prepared,
        Err(error) => {
            if error
                .chain()
                .any(|cause| cause.is::<vibe_core::cancellation::Cancelled>())
                || crate::exit_code::is_cancelled(&error)
            {
                overall.stop();
            } else {
                overall.fail("package installation failed");
            }
            return Err(error);
        }
    };
    // The boundary's OWNER share: the executed region consumes its own clones
    // into the run and the callback, while this one lives to the end of the
    // command — through the final report and the trace finalisation.
    let lease_owner = lease.clone();
    let legacy_flags = !args.features.is_empty() || args.no_default_features || args.all_features;
    let mut exit = execute_after_open(
        ctx,
        Execution {
            args,
            embedded_root,
            root_offline,
            lease,
            user_config,
            selection,
            metadata,
            scope,
            selected: completion.selected,
            project_sdd: completion.project_sdd,
        },
        trace.recorder(),
    );
    // Only successful ordinary presentation travels outward. JSON, handoffs
    // and errors retain the adapter's original emission and exit policies.
    if let CommandExit::Success(RegisteredReportDraft::Install(draft)) = &mut exit {
        draft.output = completion.output;
    }
    // Consumes the owner: finishes the index, drops the last handle (and with
    // it the cooperative lock), and returns the member to attach.
    let show_legacy_note = legacy_flags && matches!(exit, CommandExit::Success(_));
    let finalized = compile_trace::finalize(trace, exit, &now);
    // The adapter chooses one terminal event from its real result, then
    // prints the deferred human trailer. Keep the lease through both.
    let rendered = RegisteredReportDraft::render_install_finalized(ctx, finalized, overall);
    if show_legacy_note && rendered.is_ok() {
        ctx.heading(LEGACY_FEATURES_NOTE);
    }
    drop(lease_owner);
    rendered
}

/// The prepared inputs the executed region owns.
struct Execution<'a> {
    args: InstallArgs,
    embedded_root: Option<PathBuf>,
    root_offline: bool,
    lease: Arc<LifecycleLease>,
    user_config: UserConfig,
    selection: PreparedSelection,
    metadata: RunMetadata,
    scope: ConfirmationScope<'a>,
    selected: Option<SelectedRouting>,
    project_sdd: bool,
}

/// The one boundary: everything after `prepare` and before `finalize`.
///
/// No `?` and no `return Err` leaves this function — the inner `Result` is
/// classified into the typed exit instead.
fn execute_after_open(
    ctx: &output::Context,
    execution: Execution<'_>,
    trace: Option<&vibe_workspace::compile_trace::TraceRun>,
) -> CommandExit<RegisteredReportDraft> {
    let Execution {
        args,
        embedded_root,
        root_offline,
        lease,
        user_config,
        selection,
        metadata,
        scope,
        selected,
        project_sdd,
    } = execution;
    // The failure draft below names the same root the execution used, taken
    // from the bundle rather than re-resolved: two canonicalisations are two
    // answers to "which node did this command act on".
    let failed_root = selection.root().to_path_buf();
    let confirm_gate = super::CliConfirmGate::with_scope(ctx, args.assume_yes, &failed_root, scope)
        .with_ordinary_explicit(args.parsed_ordinary_submission.is_some());
    let install_observer = super::CliInstallObserver::new(ctx, None)
        .with_progress(ctx.progress())
        .with_log_mode(crate::commands::app::display::log_mode(
            args.steps.log,
            output::env_app_log().as_deref(),
            ctx.has_interactive_progress(),
        ));
    // `vibe update -g mcp:<pkg>` is an explicit version update of the held
    // user-project root: it selects a newer version at the locked endpoint
    // (PROP-073 `#LOCKED-SOURCE`), never a source reset. Every other route
    // through this executor replays the lock.
    let update_locked = matches!(
        scope,
        ConfirmationScope::UserProject {
            action: UserProjectAction::Update,
            ..
        }
    );
    let sources = super::CliPackageSourceFactory {
        install_context: (!update_locked).then_some(ctx),
        update_locked,
        reselect_sources: false,
        args: &args,
    };
    let manifest_mutation = super::CliGitSourceMutation { args: &args };
    let environment = super::CliRegistryEnvironment::new(move || embedded_root);
    // The ONE injected backend, from the snapshot this command already read
    // and the root its lease already pinned — no locator call.
    let agent: std::sync::Arc<dyn vibe_lifecycle::AgentBackend> =
        std::sync::Arc::new(crate::commands::lifecycle::install_agent_backend_from(
            lease.root(),
            selection.parsed_ref(),
        ));
    let policy = args.policy(root_offline, ctx.no_recommends(), &user_config);
    let run_observer = crate::commands::lifecycle::CliRunObserver::new(ctx);
    let ordinary_world = crate::commands::lifecycle::DirectInstallWorld::new(&run_observer, &agent);
    let mut world_stage =
        super::project_mcp::ProjectMcpWorld::new(ordinary_world, ctx, &args.register_mcp);
    let (selected_source, selected_roots) = match selected {
        Some(selected) => (
            Some(SelectedSource {
                original: std::sync::Mutex::new(Some(selected.source)),
                roots: selected.roots.clone(),
                ordinary: &sources,
            }),
            selected.roots,
        ),
        None => (None, Vec::new()),
    };
    let source_factory: &dyn vibe_orchestrator::ports::PackageSourceFactory = match &selected_source
    {
        Some(source) => source,
        None => &sources,
    };
    let offline = metadata.offline;
    let outcome = InstallExecution {
        args: args.inputs(),
        environment: &environment,
        policy,
        lease,
        manifest_mutation: &manifest_mutation,
        selection,
        metadata,
        sources: source_factory,
        confirm_gate: &confirm_gate,
        observer: &install_observer,
        agent: agent.clone(),
        trace,
    }
    .with_slot_linking(
        &mut world_stage,
        &selected_roots,
        args.link_mode.map(crate::cli::link_choice),
        user_config.linking.mode,
    )
    .and_then(|run| super::sdd_projection::after_install(run, &failed_root, project_sdd, offline))
    .and_then(|run| {
        super::stealth_mirror::reconcile(run, &failed_root, args.target_pair.source_dir.as_deref())
    });
    match outcome {
        Ok(run) => {
            let mut exit = classify_success(run);
            if let CommandExit::Success(RegisteredReportDraft::Install(draft))
            | CommandExit::Parked(RegisteredReportDraft::Install(draft)) = &mut exit
                && let Ok(human) = install_observer.trailer().lock()
            {
                draft.human = human.clone();
            }
            exit
        }
        // A failure the substrate MEASURED arrives carried: the slot rows and
        // progress it froze, plus its own emission policy. Anything else is a
        // generic stage failure and takes the default install draft — the same
        // registered family this command has always reported, with the
        // historical silence of stages that never emitted one.
        Err(error) => compile_trace::classify(absorb_resume_failure(error, &failed_root), || {
            RegisteredReportDraft::Install(Box::new(InstallDraft::failed(
                &failed_root,
                vibe_install::InstallProgress::default(),
                Vec::new(),
            )))
        }),
    }
}

/// Give a NEUTRAL resume failure this command's registered family.
///
/// The substrate cannot pick one — the same code is a phase verb's prerequisite
/// and `vibe update --all`'s delegate — so it transports the measurement and
/// the outer command decides. For `vibe install` the answer is the install
/// root, with the emission policy a generic resume failure has always had:
/// silence while tracing is off. The error object is never formatted; it is
/// handed straight back to the carrier that returns it.
///
/// Total: an error that is not a transported resume failure is returned exactly
/// as it arrived, so the carried-draft classifier below still sees its own.
fn absorb_resume_failure(error: anyhow::Error, root: &std::path::Path) -> anyhow::Error {
    match crate::commands::install::take_measured_failure(error) {
        Ok(crate::commands::install::MeasuredFailure {
            original,
            evidence:
                crate::commands::install::Measurement::Slot {
                    progress, reports, ..
                }
                | crate::commands::install::Measurement::InstallBarrier {
                    progress, reports, ..
                },
            emit_machine_failure,
        }) => compile_trace::carry(
            RegisteredReportDraft::Install(Box::new(InstallDraft::failed(
                root, *progress, reports,
            ))),
            original,
            emit_machine_failure,
        ),
        // A LIFECYCLE measurement inside `vibe install` is the post-durability
        // stage's own failure, and it has always reported the lifecycle root
        // with no install root beside it.
        Ok(failure) => compile_trace::carry(
            crate::commands::lifecycle::lifecycle_family(failure.evidence),
            failure.original,
            failure.emit_machine_failure,
        ),
        Err(error) => error,
    }
}

/// Success, fresh and park all report the SAME registered root; only the
/// deferred-plan rule differs, and it is read from the typed handoff.
fn classify_success(run: InstallRun) -> CommandExit<RegisteredReportDraft> {
    let parked = matches!(run.disposition, InstallDisposition::Parked) || run.parked.is_some();
    let draft = RegisteredReportDraft::Install(Box::new(InstallDraft::from_run(run)));
    if parked {
        CommandExit::Parked(draft)
    } else {
        CommandExit::Success(draft)
    }
}

/// The injected instant. Both the supersession pass and the finish read time
/// through this one closure, so a test can count its calls and prove the
/// disabled path never asked.
fn now() -> vibe_wire::generated::shared::Timestamp {
    chrono::Utc::now()
}

#[cfg(test)]
#[path = "direct/tests.rs"]
mod tests;
