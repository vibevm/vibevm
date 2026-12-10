//! Overlay changes use the selected checkout, not the external Vibe project.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#STEALTH-DIALECTS-AND-WORKTREES");

use super::dialect_change_cases::{FEATURE, MANIFEST, SESSION, SHORTEN, write};
use super::*;
use crate::coverage::provider::{CoverageError, MapObservation, TraceCoverageProvider};
use crate::process::process_status_selected;
use std::{fs, path::Path};
use tempfile::{TempDir, tempdir};
use vibe_workspace::{SelectedWorkspace, Workspace};

const CAP: &str = "openspec/specs/session/spec.md";
const DELTA: &str = "openspec/changes/shorten/specs/session/spec.md";
const TODAY: &str = "2026-12-11";

fn overlay() -> (TempDir, TempDir, SelectedWorkspace) {
    let host = tempdir().unwrap();
    let target = tempdir().unwrap();
    write(
        host.path(),
        "vibe.toml",
        &MANIFEST.replace("interpretation =", "anchor = \"target\"\ninterpretation ="),
    );
    write(target.path(), CAP, SESSION);
    write(target.path(), DELTA, SHORTEN);
    let selected = Workspace::discover_selected_with_stealth(
        target.path(),
        Some(host.path()),
        Some(target.path()),
    )
    .unwrap();
    (host, target, selected)
}

fn pin(selected: &SelectedWorkspace) {
    let read = read_dialect_changes(selected).unwrap();
    let plan = plan_dialect_pins(&read, &read.changes[0], false).unwrap();
    assert_eq!(Some(&plan.source_root), selected.bound_target.as_ref());
    vibe_safefs::Project::open(&plan.source_root)
        .unwrap()
        .write_atomic(&plan.path, plan.text.unwrap().as_bytes())
        .unwrap();
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-074#STEALTH-DIALECTS-AND-WORKTREES"
)]
fn overlay_pin_apply_close_write_only_selected_target() {
    let (host, a, selected) = overlay();
    let b = tempdir().unwrap();
    write(b.path(), CAP, SESSION);
    write(b.path(), DELTA, SHORTEN);
    pin(&selected);
    assert!(
        a.path()
            .join("openspec/changes/shorten/vibe-change.toml")
            .is_file()
    );
    let read = read_dialect_changes(&selected).unwrap();
    let change = &read.changes[0];
    let fold = plan_dialect_fold(&read, change, false, TODAY).unwrap();
    let mut other = selected.clone();
    other.bound_target = Some(b.path().to_owned());
    assert!(apply_dialect_fold(&other, &read, change, fold.clone()).is_err());
    assert_eq!(
        apply_dialect_fold(&selected, &read, change, fold)
            .unwrap()
            .outcome,
        FoldOutcome::Applied
    );
    assert!(
        fs::read_to_string(a.path().join(CAP))
            .unwrap()
            .contains("after 10 minutes")
    );
    assert!(!a.path().join("openspec/changes/shorten").exists());
    assert!(
        a.path()
            .join("openspec/changes/archive/2026-12-11-shorten/closure.toml")
            .is_file()
    );

    // Close a second change whose operation is already applied in A.
    write(
        a.path(),
        "openspec/changes/already/specs/session/spec.md",
        SHORTEN,
    );
    let read = read_dialect_changes(&selected).unwrap();
    let result = close_dialect_change(&selected, &read, &read.changes[0], TODAY).unwrap();
    assert_eq!(result.outcome, CloseOutcome::Closed);
    assert!(a.path().join(result.path.unwrap()).is_file());
    assert!(!host.path().join("openspec").exists());
    assert_eq!(fs::read_to_string(b.path().join(CAP)).unwrap(), SESSION);
    assert_eq!(fs::read_to_string(b.path().join(DELTA)).unwrap(), SHORTEN);
    assert!(
        !b.path()
            .join("openspec/changes/shorten/vibe-change.toml")
            .exists()
    );
    assert!(!b.path().join("openspec/changes/archive").exists());
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-074#STEALTH-DIALECTS-AND-WORKTREES"
)]
fn overlay_target_anchor_refuses_without_bound_target() {
    let (host, _, mut selected) = overlay();
    selected.bound_target = None;
    assert!(
        read_dialect_changes(&selected)
            .unwrap_err()
            .to_string()
            .contains("--source-dir")
    );
    assert!(
        process_status_selected(&selected, "openspec:shorten", false)
            .unwrap_err()
            .to_string()
            .contains("--source-dir")
    );
    selected.bound_target = Some(host.path().to_owned());
    assert!(
        read_dialect_changes(&selected)
            .unwrap_err()
            .to_string()
            .contains("disjoint")
    );
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-074#STEALTH-DIALECTS-AND-WORKTREES"
)]
fn overlay_process_candidates_use_checkout_config_and_artifacts() {
    let (host, a, selected) = overlay();
    write(a.path(), "specs/007-remember/spec.md", FEATURE);
    write(host.path(), "openspec/config.yaml", "schema: unrelated\n");
    for id in ["openspec:shorten", "speckit:007-remember"] {
        assert!(process_status_selected(&selected, id, true).is_ok());
    }
    write(a.path(), "openspec/config.yaml", "schema: not-supported\n");
    assert!(
        process_status_selected(&selected, "openspec:shorten", false)
            .unwrap_err()
            .to_string()
            .contains("not-supported")
    );
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-074#STEALTH-DIALECTS-AND-WORKTREES"
)]
fn overlay_history_reports_explicit_unavailable_provenance() {
    struct NoCoverage;
    impl TraceCoverageProvider for NoCoverage {
        fn snapshot(&self, _: &Path) -> Result<MapObservation, CoverageError> {
            panic!("coverage not requested")
        }
    }
    let (_host, target, selected) = overlay();
    for args in [
        vec!["init", "-q"],
        vec!["add", "openspec"],
        vec![
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "-qm",
            "team dialect",
        ],
    ] {
        assert!(
            std::process::Command::new("git")
                .current_dir(target.path())
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    }
    assert!(!target.path().join("vibe.toml").exists());
    pin(&selected);
    let report = review::review_change(
        &selected,
        "openspec:shorten",
        None,
        false,
        TODAY,
        &NoCoverage,
    )
    .unwrap();
    assert_eq!(report.operations.len(), 1);
    assert_eq!(
        report.operations[0].pinned_base_status.as_deref(),
        Some("unavailable-target-anchored")
    );
    assert!(report.operations[0].pinned_base_text.is_none());
}
