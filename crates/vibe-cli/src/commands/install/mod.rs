//! `vibe install <group>/<name>[@version] …` — the CLI's share of the install
//! transaction (VIBEVM-SPEC §5.6, §9.1, §11.1).
//!
//! The pipeline itself is `vibe-install`; the whole-command algorithm above it
//! — the empty/fresh/ready decision, the Ready apply, the slot continuation and
//! the post-durability world — is the shared application service in
//! `vibe-orchestrator`. What remains here is exactly the CLI's own share:
//! argument grammar and input normalisation (pkgref parsing, PROP-008 §2.6
//! short-name qualification), the package-source composition behind the
//! [`vibe_install::InstallSource`] seam (R-001 — built by the shared
//! `vibe-package-source` crate from this surface's projected options), the
//! interactive confirmation, terminal/JSON rendering, and the
//! registered report family every failure is classified into.
//!
//! ## Where the compile trace enters
//!
//! The shared core BORROWS `Option<&TraceRun>` and hands it to the traced
//! sibling of every API that compiles. It never opens, finishes or clones a
//! recorder — the owner is the command boundary here ([`direct::run`] for
//! `vibe install`, `lifecycle::execute` for a phase verb), and a second owner of
//! the project's cooperative lock would be a second answer to "is this
//! workspace being traced right now".

specmark::scope!("spec://org.vibevm.core/vibevm/VIBEVM-SPEC#install-workflow-in-detail");

mod boot_delta;
mod closure_diff;
mod confirm;
mod direct;
mod draft;
mod events;
/// The step evidence of an ordinary package's installation contributions
/// (PROP-065 `#ordinary-plan`): the record directory, its rows and its logs.
mod evidence;
mod global_mcp;
mod observer;
mod ordinary_answers;
pub(crate) mod refresh;
mod stealth_mirror;
pub(crate) use stealth_mirror::prepare_ordinary_answers;
mod preview;
mod project_mcp;
mod sdd_projection;
pub(crate) use sdd_projection::run_direct_from_flow;
pub(crate) mod trust;
pub(crate) use preview::{run as run_preview, run_selected as run_preview_selected};
pub(crate) mod report;
pub(crate) mod resolver;

pub(crate) use closure_diff::{emit_closure_diff, lane_sizes};
pub(crate) use confirm::CliConfirmGate;
use confirm::UserProjectAction;
use direct::run_user_project;
pub(crate) use direct::{
    SelectedRouting, run as run_direct, run_project_applications, run_selected,
};
pub(crate) use draft::InstallDraft;
pub(crate) use global_mcp::{
    preflight_uninstall as preflight_global_mcp_uninstall, run as run_global_mcp,
    uninstall as run_global_mcp_uninstall, update as run_global_mcp_update, user_project_root,
};
pub(crate) use observer::{CliInstallObserver, CliRegistryEnvironment, LifecycleSlotObserver};
pub(crate) use report::LifecycleHookView;
pub(crate) use report::candidate_rows as source_candidate_rows;
pub(crate) use resolver::{
    CliGitSourceMutation, CliPackageSourceFactory, CliQualifier, InstallResolver,
    any_package_source, build_install_resolver, build_install_resolver_deferred,
};
pub(crate) use vibe_install::exact_pinned_pkgref;

/// The shared application service's own names, re-exported at the seam every
/// CLI command already imports. One definition, one crate: nothing here
/// re-implements a moved algorithm.
pub(crate) use vibe_orchestrator::failure::{
    MeasuredFailure, Measurement, take as take_measured_failure,
};
pub(crate) use vibe_orchestrator::ports::{NoAfterDurableWorld, NoManifestMutation};
pub(crate) use vibe_orchestrator::{
    InstallDisposition, InstallExecution, InstallRun, InstallRunContext, PreparedSelection,
    ResumeOutcome, ResumeRequest, SelectedManifest, WorldCallbackOutcome, WorldCallbackSummary,
    acquire_lease, execute_prepared, own_resume, resolve_project_root, resolve_spec_format,
    resume_slot_continuation,
};
