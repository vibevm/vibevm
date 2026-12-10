//! Apply a resolution to the workspace — the install half of the loading
//! model (PROP-009 §2.7).
//!
//! [`apply_resolution_with_spec_format_and_slot_lifecycle_traced`] takes a
//! discovered [`Workspace`] and a resolved, fetched dependency set, and:
//!
//! 1. materialises each resolved package into its dependency slot
//!    ([`crate::vibedeps`]);
//! 2. computes every node's effective boot ([`crate::boot`]) and writes
//!    its boot artifacts ([`crate::boot_artifacts`]).
//!
//! It is decoupled from the depsolver and the registry: the caller —
//! workspace-aware `vibe install` — runs `Workspace::discover` and the
//! unified resolution, then hands the result here as [`ResolvedDep`]s.
//! This keeps the orchestration unit-testable without the registry stack,
//! the same decoupling [`crate::boot`] uses.

specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-workspace/PROP-009#install");

use std::path::Path;

// The child test cells reach this through `use super::*`; the lib itself
// stopped needing it when the prune split moved its last production users
// out of this file.
#[cfg(test)]
use std::fs;

#[cfg(test)]
use vibe_core::manifest::Manifest;
use vibe_core::manifest::SpecFormat;
use vibe_core::user_config::SlotIntegrity;

use crate::{Workspace, WorkspaceError, vibedeps};

/// Stale-slot pruning — removing every dependency slot the current
/// resolution no longer names, out of line per the file-length budget.
mod source_admission;

mod dialect_mirror;
pub use dialect_mirror::{
    MirrorSyncReport, MirrorSyncStatus, sync_node_dialect_mirrors,
    sync_node_dialect_mirrors_anchored, write_host_mirrors_for_target,
};
pub use source_admission::{validate_declared_source_operation, validate_source_admission};
mod prune;
use prune::prune_stale_slots;

mod checked_placement;
mod checked_removal;
pub use checked_removal::{
    CheckedRemovalPlan, PreparedRetirementSlot, RetainedRetirementBackup, RetirementBackupState,
};
mod placement;
use placement::{copy_mode_for, is_in_place, required_source_hash};
mod path_budget;

mod lifecycle_apply;
pub mod model;
mod rollback;
mod slot_lifecycle;
mod subtree;
pub use rollback::InstallRollback;
pub use subtree::{SubtreeOutcome, materialise_subtree_with_spec_format_and_slot_lifecycle};

pub(crate) mod bootgen;
/// B-006 (lane dedup) — de-substitute covered unit-STATIC entries. Public so
/// the once-each topology is exercisable at the unit level (no full install).
pub use bootgen::desubstitute_covered_units;
pub(crate) use bootgen::node_own_boot;
pub(crate) use bootgen::read_durable_resolution;
use bootgen::validate_redirect_blocks;
/// The boot-graph integrity check (PROP-038 §3) — public API for `vibe check`.
pub use model::{
    ConversionFallback, InstallOutcome, PostInstallPlan, ResolvedDep, SlotCheck, SlotVerifier,
};
pub use placement::PreparedSlotPlacement;

pub use lifecycle_apply::{
    apply_native_with_slot_placement, apply_resolution_with_spec_format_and_slot_lifecycle_traced,
    apply_resolution_with_spec_format_and_slot_lifecycle_traced_native,
    apply_resolution_with_spec_format_and_slot_lifecycle_traced_native_progress,
    apply_resolution_with_spec_format_and_slot_lifecycle_traced_native_progress_placements,
    apply_resolution_with_spec_format_and_slot_lifecycle_traced_placements,
    apply_with_slot_placement,
};
use slot_lifecycle::PreInstallPlan;
pub use slot_lifecycle::{
    SlotLifecycle, SlotLifecycleContext, SlotLifecycleMode, SlotLifecycleTarget,
    run_post_install_slot_lifecycle,
};

#[cfg(test)]
pub(crate) use bootgen::analyze_effective_bound_native;
/// The R4.3 lane analyzer's write-free entry (packages-2026-09 §9): one
/// selected node's lane composed and compiled under the analyzer
/// observer — the same composition regeneration runs, minus every write.
pub use bootgen::{
    AnalyzedBoundLane, AnalyzedLane, analyze_node_lane, analyze_node_lane_bound_native,
    analyze_node_lane_bound_native_with_source_format, analyze_node_lane_with_source_format,
    compile_node_backend, compile_node_backend_with_source_format,
};
pub use bootgen::{
    BootRegeneration, regenerate_boot, regenerate_boot_from, regenerate_boot_from_traced,
    regenerate_boot_from_traced_prepared, regenerate_boot_from_with_spec_format,
    regenerate_boot_traced, regenerate_boot_with_spec_format,
};
pub use bootgen::{verify_boot_graph, verify_boot_graph_with_spec_format};
mod slot_placement_policy;
pub use slot_placement_policy::SlotPlacementPolicy;
mod native;
pub use native::{
    NativeInstallCarriage, NativeInstallOutcome, NativeInstallReplayError,
    regenerate_boot_from_traced_native,
};

/// Internal materialisation, integrity, and slot-event bookkeeping. Public
/// outcome reporting stays separate from slot-event eligibility.
#[derive(Debug)]
struct Materialised {
    materialised: Vec<String>,
    skipped: Vec<String>,
    integrity_warnings: Vec<String>,
    conversion_fallbacks: Vec<ConversionFallback>,
    post_install_deps: Vec<ResolvedDep>,
}

struct MaterialiseOptions<'a> {
    slot_integrity: SlotIntegrity,
    spec_format: SpecFormat,
    slot_verifier: Option<&'a dyn SlotVerifier>,
    lifecycle: SlotLifecycleMode<'a>,
    progress: vibe_core::progress::Progress,
    /// The apply's undo log, when the caller can still undo the slots it
    /// places; a scoped update hands in the log its prune already wrote to.
    rollback: Option<&'a mut InstallRollback>,
}

/// Materialise a resolution and raise the pre-install event of every slot
/// with a nonempty payload diff (PROP-009 §2.7, PROP-020
/// `#MODERN-SLOT-EXECUTION`). The lifecycle mode and the PROP-011 integrity
/// check are injected. Identity-current slots may be skipped; verification
/// divergence reconciles and warns. Reconciliation reporting is independent:
/// identity-only work is materialised but raises no slot event. A failed
/// pre-install callback removes the offending slot and aborts.
fn materialise_resolution_with_spec_format(
    workspace_root: &Path,
    resolution: &[ResolvedDep],
    options: MaterialiseOptions<'_>,
) -> Result<Materialised, WorkspaceError> {
    materialise_resolution_with_prepared(workspace_root, resolution, options, &[], None)
}

fn materialise_resolution_with_prepared(
    workspace_root: &Path,
    resolution: &[ResolvedDep],
    options: MaterialiseOptions<'_>,
    prepared: &[&dyn PreparedSlotPlacement],
    placement: Option<&SlotPlacementPolicy>,
) -> Result<Materialised, WorkspaceError> {
    source_admission::validate_source_resolution(workspace_root, resolution, options.spec_format)?;
    placement::validate_prepared(workspace_root, resolution, prepared)?;
    path_budget::check_fresh_slots(workspace_root, resolution, path_budget::host_limit())?;
    let MaterialiseOptions {
        slot_integrity,
        spec_format,
        slot_verifier,
        lifecycle,
        progress,
        mut rollback,
    } = options;
    let mut materialised = Vec::new();
    let mut skipped = Vec::new();
    let mut integrity_warnings = Vec::new();
    let mut conversion_fallbacks = Vec::new();
    let mut post_install_deps = Vec::new();
    let mut pre_install = PreInstallPlan::new_checked(
        &lifecycle,
        workspace_root,
        prepared
            .iter()
            .map(|p| p.destination().to_owned())
            .collect(),
    );
    let task = progress.task("Materialising dependency slots");
    task.set_progress(0, Some(resolution.len() as u64), "packages");
    for dep in resolution {
        let package_task = task.progress().task(format!(
            "Materialising {}/{}@{}",
            dep.group, dep.name, dep.version
        ));
        // PROP-022 §2.4 — an in-place package is a project-local git working
        // tree in an unversioned slot. Move the fetched clone (with its
        // `.git`) into the slot instead of the per-file `copy`, and
        // `.gitignore` it (not vendored, §2.7).
        if is_in_place(dep) {
            if spec_format.is_transformed() {
                return Err(WorkspaceError::SpecMaterialization {
                    path: dep.content_dir.clone(),
                    reason: "transformed spec formats are unavailable for in-place packages"
                        .to_string(),
                });
            }
            let rel = vibedeps::in_place_slot_rel_path(&dep.group, &dep.name);
            let slot_abs = vibedeps::in_place_slot_abs_path(workspace_root, &dep.group, &dep.name);
            let checked = prepared
                .iter()
                .find(|p| p.coordinate() == (&dep.group, dep.name.as_str(), &dep.version));
            if let Some(checked) = checked {
                let undo =
                    rollback
                        .as_deref_mut()
                        .ok_or_else(|| WorkspaceError::SpecMaterialization {
                            path: slot_abs.clone(),
                            reason: "prepared native placement requires an undo owner".into(),
                        })?;
                checked
                    .validate()
                    .map_err(|reason| WorkspaceError::SpecMaterialization {
                        path: slot_abs.clone(),
                        reason,
                    })?;
                if !checked.changed() {
                    undo.ignore_checked(workspace_root, &rel)?;
                    skipped.push(rel);
                    package_task.skip("in-place source unchanged");
                    continue;
                }
                undo.place_checked(&slot_abs, checked.staged_path(), || checked.validate())?;
                undo.ignore_checked(workspace_root, &rel)?;
                if checked.changed() {
                    post_install_deps.push(dep.clone());
                    pre_install.defer(dep);
                    materialised.push(rel);
                } else {
                    skipped.push(rel);
                }
                package_task.finish();
                continue;
            }
            // The install layer may have already placed the slot directly — an
            // incremental in-place update (PROP-022 §2.4), `git fetch`-ed onto
            // the existing `.git` rather than re-cloned — signalled by the
            // dep's `content_dir` BEING the slot. Then there is no clone to
            // move; the slot is already current and only its slot event remains.
            let already_placed = dep.content_dir == slot_abs;
            if !already_placed
                && vibedeps::is_in_place_slot(workspace_root, &dep.group, &dep.name)
                && slot_integrity == SlotIntegrity::TrustPresence
            {
                skipped.push(rel);
                package_task.skip("slot already current");
                task.set_progress(
                    (materialised.len() + skipped.len()) as u64,
                    Some(resolution.len() as u64),
                    "packages",
                );
                continue;
            }
            if !already_placed {
                required_source_hash(dep)?;
                if let Some(rollback) = rollback.as_deref_mut() {
                    rollback.before_replace(&slot_abs)?;
                    if prepared.is_empty() {
                        rollback.before_rewrite(&workspace_root.join(".gitignore"))?;
                    }
                }
                vibedeps::materialise_in_place(
                    workspace_root,
                    &dep.group,
                    &dep.name,
                    &dep.content_dir,
                )?;
                if !prepared.is_empty() {
                    if let Some(undo) = rollback.as_deref_mut() {
                        undo.ignore_checked(workspace_root, &rel)?;
                    }
                } else {
                    vibedeps::ensure_gitignored(workspace_root, &rel)?;
                }
            }
            let changed = if already_placed {
                dep.in_place_changed.unwrap_or(true)
            } else {
                true
            };
            if !changed {
                skipped.push(rel);
                package_task.skip("in-place source unchanged");
                task.set_progress(
                    (materialised.len() + skipped.len()) as u64,
                    Some(resolution.len() as u64),
                    "packages",
                );
                continue;
            }
            // In-place keeps its git-native reset/eligibility semantics.
            post_install_deps.push(dep.clone());
            pre_install.defer(dep);
            materialised.push(rel);
            package_task.finish();
            task.set_progress(
                (materialised.len() + skipped.len()) as u64,
                Some(resolution.len() as u64),
                "packages",
            );
            continue;
        }
        let slot = vibedeps::slot_rel_path(&dep.group, &dep.name, &dep.version);
        let slot_abs = vibedeps::slot_abs_path(workspace_root, &dep.group, &dep.name, &dep.version);
        let slot_meta = match std::fs::symlink_metadata(&slot_abs) {
            Ok(m) => Some(m),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(io_err(&slot_abs, e)),
        };
        let linked = slot_meta
            .as_ref()
            .is_some_and(vibe_reflink::is_symlink_or_junction);
        let present = slot_meta.as_ref().is_some_and(|m| !linked && m.is_dir());
        // PROP-045: representation freshness precedes every presence-based
        // trust decision. A changed project/user setting always re-materialises.
        let format_current = present && vibedeps::format_is_current(&slot_abs, spec_format);
        // Mutable local `file://` sources (PROP-011 §2.6) cannot use version
        // presence as identity: the author may edit the source in place. The
        // fresh LocalRegistry fetch already put the current tree hash on the
        // resolution, so a valid record carrying that same hash earns
        // eligibility without another tree walk here. Missing, malformed, or
        // mismatched records fall through to reconciliation; its strict record
        // reader turns malformed state into a hard error instead of wiping it.
        let source_identity_current = present
            && (!dep.source_mutable
                || (format_current
                    && vibedeps::read_slot_record(&slot_abs).is_ok_and(|record| {
                        required_source_hash(dep).is_ok_and(|hash| record.source_hash == *hash)
                    })));

        // Every identity-current slot follows the configured integrity
        // strategy (§2.3/§5.2): `trust-presence` accepts it outright; `verify`
        // still spot-checks payload through the caller's seam, so local drift
        // heals even when the mutable source itself is unchanged. No verifier
        // (or an unverifiable slot) keeps the shipped rematerialise discipline.
        let trusted = source_identity_current
            && match slot_integrity {
                SlotIntegrity::TrustPresence => format_current,
                SlotIntegrity::Verify => match slot_verifier {
                    None => false,
                    Some(verifier) => {
                        match verifier.verify_slot_for_format(dep, &slot_abs, spec_format) {
                            SlotCheck::Verified => true,
                            SlotCheck::Diverged { expected, actual } => {
                                integrity_warnings.push(format!(
                                    "{}/{}@{}: vibedeps slot hashes {actual}, locked hash is \
                                     {expected} — re-materialising",
                                    dep.group, dep.name, dep.version
                                ));
                                false
                            }
                            SlotCheck::DivergedDetail { reason } => {
                                integrity_warnings.push(format!(
                                    "{}/{}@{}: {reason} — re-materialising",
                                    dep.group, dep.name, dep.version
                                ));
                                false
                            }
                            SlotCheck::Unverifiable => false,
                        }
                    }
                },
            };
        if trusted {
            skipped.push(slot);
            package_task.skip("slot already current");
            task.set_progress(
                (materialised.len() + skipped.len()) as u64,
                Some(resolution.len() as u64),
                "packages",
            );
            continue;
        }
        let source_hash = required_source_hash(dep)?;
        let cas =
            placement.filter(|_| placement::cas_eligible(dep) && (slot_meta.is_none() || linked));
        if linked && cas.is_none() {
            return Err(WorkspaceError::SpecMaterialization {
                path: slot_abs,
                reason: "refusing to reconcile through a linked slot".into(),
            });
        }
        let fresh_cas = cas.is_some() && slot_meta.is_none();
        let ancestors = fresh_cas.then(|| rollback::missing_ancestors(&slot_abs));
        if let Some(rollback) = rollback.as_deref_mut().filter(|_| !fresh_cas) {
            if linked {
                rollback.before_replace(&slot_abs)?;
            } else {
                rollback.before_reconcile(&slot_abs)?;
            }
        }
        let materialise_report = vibedeps::materialise_for_placement(
            workspace_root,
            &dep.group,
            &dep.name,
            &dep.version,
            &dep.content_dir,
            if cas.is_some() {
                vibedeps::CopyMode::Copy
            } else {
                copy_mode_for(&dep.manifest)
            },
            spec_format,
            source_hash,
            Some(&dep.manifest),
            cas.map(|policy| {
                (
                    policy.store_root.as_path(),
                    match placement::link_mode_for_dep(dep, policy.mode) {
                        vibe_reflink::LinkMode::Auto
                        | vibe_reflink::LinkMode::Hardlink
                        | vibe_reflink::LinkMode::Symlink
                            if placement::may_generate_unit_lane(dep, resolution)
                                || lifecycle
                                    .callback()
                                    .is_some_and(|cb| cb.needs_private_slot(dep)) =>
                        {
                            vibe_reflink::LinkMode::Copy
                        }
                        mode => mode,
                    },
                )
            }),
        )?;
        if let (Some(rollback), Some(ancestors)) = (rollback.as_deref_mut(), ancestors) {
            rollback.record_created(&slot_abs, ancestors);
        }
        if materialise_report.payload_changed() {
            post_install_deps.push(dep.clone());
            pre_install.defer(dep);
        }
        conversion_fallbacks.extend(materialise_report.conversion_fallbacks);
        materialised.push(slot);
        package_task.finish();
        task.set_progress(
            (materialised.len() + skipped.len()) as u64,
            Some(resolution.len() as u64),
            "packages",
        );
    }
    pre_install.dispatch(&materialised, &skipped)?;
    task.finish();
    Ok(Materialised {
        materialised,
        skipped,
        integrity_warnings,
        conversion_fallbacks,
        post_install_deps,
    })
}

/// Build a [`WorkspaceError::Io`] from a `std::io::Error` and its path.
pub(super) fn io_err(path: &Path, e: std::io::Error) -> WorkspaceError {
    WorkspaceError::Io {
        path: path.to_path_buf(),
        reason: e.to_string(),
    }
}

#[cfg(test)]
#[path = "install/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "install/tests_installed_fragments.rs"]
mod tests_installed_fragments;

#[cfg(test)]
#[path = "install/tests_target_gate.rs"]
mod tests_target_gate;

#[cfg(test)]
#[path = "install/test_helpers.rs"]
mod test_helpers;

#[cfg(test)]
#[path = "install/tests_analyze_parity.rs"]
mod tests_analyze_parity;

#[cfg(test)]
#[path = "install/tests_in_place.rs"]
mod tests_in_place;

#[cfg(test)]
#[path = "install/tests_slot_payload_events.rs"]
mod tests_slot_payload_events;

#[cfg(test)]
#[path = "install/tests_epoch_world.rs"]
mod tests_epoch_world;

#[cfg(test)]
#[path = "install/tests_hybrid.rs"]
mod tests_hybrid;

#[cfg(test)]
#[path = "install/tests_minify_activation.rs"]
mod tests_minify_activation;

#[cfg(test)]
#[path = "install/tests_minify_units.rs"]
mod tests_minify_units;

#[cfg(test)]
#[path = "install/tests_mutable.rs"]
mod tests_mutable;

#[cfg(test)]
#[path = "install/tests_slot_lifecycle.rs"]
mod tests_slot_lifecycle;

#[cfg(test)]
#[path = "install/tests_trace.rs"]
mod tests_trace;

#[cfg(test)]
#[path = "install/tests_rollback.rs"]
mod tests_rollback;

#[cfg(test)]
#[path = "install/tests_path_budget.rs"]
mod tests_path_budget;
