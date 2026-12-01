//! The hosted ports one `lifecycle_run` execution goes through — the
//! stdout-safe, credential-free adapters of every surface capability the
//! shared command cell asks for (R7.4 A15c3).
//!
//! Load-bearing invariants, each structural:
//!
//! * **Capture/quiet everywhere.** This surface's stdout IS the JSON-RPC
//!   channel: an `Inherit` stream or an unquiet binary build would splice
//!   handler and `cargo` bytes into the transport and corrupt every later
//!   frame. Every observation adapter answers `StreamMode::Capture` and
//!   suppresses machine-failure emission; rows travel as structured
//!   values, never as printed bytes.
//! * **No payment, by construction.** The package source is the A15a
//!   shared composition under the hosted default options — REAL manifest
//!   dependencies, registry auth inside `vibe-registry` as part of real
//!   resolution — while qualification is the named refusing canary (the
//!   MCP grammar carries no package inputs, so there is nothing to
//!   qualify). The agent backend is A15c1's no-spend hosted backend.
//! * **No environment reads.** Seeding and the embedded root arrive as
//!   decided facts on the [`ServerContext`](crate::ServerContext); this
//!   crate reads no ambient variable and loads no user configuration.

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-mcp/PROP-015#lifecycle");

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::tools::CallControl;
use vibe_core::cancellation::CancellationToken;
use vibe_core::progress::{Progress, ProgressTask};

use anyhow::Result;
use vibe_lifecycle::RunMetadata;
use vibe_lifecycle::process::StreamMode;
use vibe_orchestrator::RitualPlan;
use vibe_orchestrator::ports::PackageSource;
use vibe_orchestrator::ports::PackageSourceBuild;
use vibe_orchestrator::ports::{
    ConfirmGate, InstallObserver, PackageSourceFactory, RegistryEnvironment,
    RegistryEnvironmentSnapshot, RunObserver,
};
use vibe_wire::generated::lifecycle_report::LifecycleContributionReport;

use crate::ServerContext;

/// Tracks progress for one hosted call without writing to the transport.
pub(crate) struct HostedRunObserver {
    progress: Progress,
    cancellation: CancellationToken,
    observed: Mutex<ObservedTasks>,
}

#[derive(Default)]
struct ObservedTasks {
    phases: BTreeMap<String, ProgressTask>,
    contributions: BTreeMap<String, ProgressTask>,
    completed_phases: BTreeSet<String>,
}

impl HostedRunObserver {
    pub(crate) fn new(control: &CallControl) -> Self {
        Self {
            progress: control.progress().clone(),
            cancellation: control.cancellation().clone(),
            observed: Mutex::default(),
        }
    }

    fn phase_task(&self, phase: &str) -> ProgressTask {
        self.progress
            .task(format!("Running {phase} lifecycle phase"))
    }
}

impl RunObserver for HostedRunObserver {
    fn cancellation(&self) -> CancellationToken {
        self.cancellation.clone()
    }

    fn observe_phase_started(&self, phase: &str) {
        let Ok(mut observed) = self.observed.lock() else {
            return;
        };
        if !observed.phases.contains_key(phase) && !observed.completed_phases.contains(phase) {
            observed
                .phases
                .insert(phase.to_owned(), self.phase_task(phase));
        }
    }

    fn observe_phase_finished(&self, phase: &str, status: &str) {
        let task = self.observed.lock().ok().and_then(|mut observed| {
            if !observed.completed_phases.insert(phase.to_owned()) {
                return None;
            }
            Some(
                observed
                    .phases
                    .remove(phase)
                    .unwrap_or_else(|| self.phase_task(phase)),
            )
        });
        let Some(task) = task else { return };
        match status {
            "ok" => task.finish(),
            "fresh" => task.skip("phase inputs are fresh"),
            "no-op" => task.skip("phase selected no work"),
            "fail" => task.fail("lifecycle phase failed"),
            other => task.skip(format!("phase ended with {other}")),
        }
    }

    fn observe_contribution_started(&self, phase: &str, key: &str) {
        self.observe_phase_started(phase);
        let Ok(mut observed) = self.observed.lock() else {
            return;
        };
        if !observed.contributions.contains_key(key) {
            let progress = observed
                .phases
                .get(phase)
                .map(ProgressTask::progress)
                .unwrap_or_else(|| self.progress.clone());
            observed.contributions.insert(
                key.to_owned(),
                progress.task(format!("Running contribution {key}")),
            );
        }
    }

    fn observe_contribution_terminal(&self, report: &LifecycleContributionReport) {
        let Some(task) = self
            .observed
            .lock()
            .ok()
            .and_then(|mut observed| observed.contributions.remove(&report.key))
        else {
            return;
        };
        match report.status.as_str() {
            "ok" => task.finish(),
            "fresh" => task.skip("contribution inputs are fresh"),
            "skip" => task.skip("contribution skipped"),
            "delegated" => task.skip("waiting for the hosting agent"),
            "cancelled" => task.skip("parked contribution was cancelled"),
            "fail" => task.fail(
                report
                    .message
                    .as_deref()
                    .unwrap_or("lifecycle contribution failed"),
            ),
            other => task.skip(format!("contribution ended with {other}")),
        }
    }

    fn stream_mode(&self) -> StreamMode {
        StreamMode::Capture
    }

    fn binary_quiet(&self) -> bool {
        true
    }

    fn emit_machine_failure(&self) -> bool {
        false
    }

    fn observe_plan(
        &self,
        _plan: &RitualPlan,
        _metadata: &RunMetadata,
        _emit_empty: bool,
    ) -> Result<()> {
        Ok(())
    }

    fn observe_contribution(&self, _report: &LifecycleContributionReport) {}

    /// Unreachable by construction: this surface never composes the clean
    /// epoch (the tool grammar refuses `clean` before anything executes),
    /// so the untracked-clean failure arm has no caller. Refuse as the
    /// internal break it is rather than guessing.
    fn observe_untracked_failure(
        &self,
        _metadata: &RunMetadata,
        _phase: &str,
        _contributions: &[LifecycleContributionReport],
    ) -> Result<()> {
        anyhow::bail!(
            "internal: the hosted lifecycle surface never composes a clean epoch, so an \
             untracked clean failure cannot be observed"
        )
    }
}

/// The CHILD install observation policy: capture, silence, no narration,
/// no plan events, no slot observation — the install's outcome reaches
/// the caller through the same structured report.
pub(crate) struct HostedInstallObserver {
    progress: Progress,
}

impl HostedInstallObserver {
    pub(crate) fn new(control: &CallControl) -> Self {
        Self {
            progress: control.progress().clone(),
        }
    }
}

impl InstallObserver for HostedInstallObserver {
    fn progress(&self) -> Progress {
        self.progress.clone()
    }

    fn stream_mode(&self) -> StreamMode {
        StreamMode::Capture
    }

    fn emit_machine_failure(&self) -> bool {
        false
    }

    fn narrate(&self, _event: vibe_orchestrator::ports::InstallNarration<'_>) {}

    fn lane_sizes(&self, _root: &Path) -> Vec<(String, Option<u64>)> {
        Vec::new()
    }

    fn plan_events(&self) -> &dyn vibe_install::PlanObserver {
        &vibe_install::NullObserver
    }

    fn slot_observer(
        &self,
        _metadata: &RunMetadata,
    ) -> Arc<dyn vibe_install::SlotLifecycleObserver> {
        Arc::new(vibe_install::NoSlotLifecycleObserver)
    }
}

/// Confirmation is pinned, never asked: the tool executes with
/// `assume_yes = true`, and no MCP argument can change that.
pub(crate) struct HostedConfirmGate;

impl ConfirmGate for HostedConfirmGate {
    fn confirm_install(&self, _packages: usize) -> Result<()> {
        Ok(())
    }
}

/// The hosted package-source factory: the A15a shared composition under
/// the DEFAULT hosted options — real resolution for real manifest
/// dependencies — wrapped as the orchestrator source with the named
/// refusing qualifier. The MCP grammar admits no package input, so
/// qualification has nothing to qualify; the canary makes that
/// unreachability loud instead of silent.
pub(crate) struct HostedPackageSourceFactory;

impl PackageSourceFactory for HostedPackageSourceFactory {
    fn build(&self, input: PackageSourceBuild<'_>) -> Result<Box<dyn PackageSource>> {
        let resolver = vibe_package_source::build_install_resolver_with_sources(
            vibe_package_source::InstallResolverRequest {
                options: &vibe_package_source::PackageSourceOptions::default(),
                manifest: input.manifest,
                embedded_root: input.embedded_root,
                project_root: input.project_root,
                offline: input.offline,
                locked: input.locked,
                progress: input.progress,
            },
            input.global.clone(),
        )?
        .with_locked_checkouts(vibe_install::locked_checkout_paths(
            input.workspace_root,
            input.locked,
        ));
        Ok(Box::new(vibe_package_source::RegistryPackageSource::new(
            resolver,
            Box::new(vibe_package_source::RefusesQualification),
        )))
    }
}

/// Capture the hosted context's default catalog choice without reading or
/// writing a registry document. The shared source owner observes policy/catalog
/// only when selected contact or new-name discovery actually demands it.
pub(crate) struct HostedRegistryEnvironment {
    embedded_root: Option<PathBuf>,
    seed: bool,
}

impl HostedRegistryEnvironment {
    pub(crate) fn new(ctx: &ServerContext) -> Self {
        Self {
            embedded_root: ctx.embedded_registry_root.clone(),
            seed: ctx.seed_default_registry,
        }
    }
}

impl RegistryEnvironment for HostedRegistryEnvironment {
    fn prepare(&self) -> Result<RegistryEnvironmentSnapshot> {
        Ok(RegistryEnvironmentSnapshot {
            embedded_root: self.embedded_root.clone(),
            global: vibe_core::GlobalRegistrySource::deferred_with_site(
                vibe_core::settings::registry_config_path(),
                vibe_core::settings::site_profile_path(),
                if self.seed {
                    vibe_core::GlobalRegistryConfig {
                        registries: vibe_core::default_registries(),
                        ..Default::default()
                    }
                } else {
                    Default::default()
                },
            ),
        })
    }
}
