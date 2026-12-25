#![deny(unsafe_code)]
//! The write half shared by every fold (PROP-080 FOLD-INPUT-DRIFT, FOLD-WRITE-ORDER, FOLD-POST-VERIFY).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-WRITE-ORDER");

use std::fs;
use std::path::Path;

use vibe_specdoc::doc::SpecDoc;

use super::apply::FoldOutcome;
use super::plan::TouchedUnit;
use super::report::{FOLD_PLAN_PROTOCOL, FoldPlan, OperationOutcome, PlannedOperation};
use super::write::*;
use crate::change::Freshness;

const DOC: &str = "spec://org.acme/auth/openspec/session";
const SPEC: &str = "openspec/specs/session/spec.md";
const NEW: &str = "openspec/specs/notifications/spec.md";

fn row(id: &str, target: &str, outcome: OperationOutcome) -> PlannedOperation {
    PlannedOperation {
        id: id.to_string(),
        class: "replace",
        target: target.to_string(),
        parent: None,
        freshness: Freshness::Fresh,
        outcome,
        code: None,
        base: None,
        current: "absent".to_string(),
        planned: Some(format!("sha256:{}", "a".repeat(64))),
        renamed_to: None,
    }
}

fn plan(operations: Vec<PlannedOperation>) -> FoldPlan {
    FoldPlan {
        protocol: FOLD_PLAN_PROTOCOL,
        change: "shorten".to_string(),
        freshness: Freshness::Fresh,
        operations,
        landing_map: Vec::new(),
        would_drop: Vec::new(),
        diagnostics: Vec::new(),
    }
}

/// A project holding `SPEC` = `old\n`, and the two files a fold writes: the
/// new `NEW` and the changed `SPEC`, in path order.
fn fixture() -> (tempfile::TempDir, Vec<FileWrite>) {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir_all(root.path().join("openspec/specs/session")).unwrap();
    fs::write(root.path().join(SPEC), "old\n").unwrap();
    let files = vec![
        FileWrite {
            document: "openspec/notifications".to_string(),
            path: NEW.to_string(),
            old: None,
            new: b"created\n".to_vec(),
        },
        FileWrite {
            document: "openspec/session".to_string(),
            path: SPEC.to_string(),
            old: Some(b"old\n".to_vec()),
            new: b"new\n".to_vec(),
        },
    ];
    (root, files)
}

fn text(root: &Path, path: &str) -> String {
    fs::read_to_string(root.join(path)).unwrap()
}

#[test]
fn a_created_file_is_written_and_removed_again() {
    let (root, files) = fixture();
    let project = vibe_safefs::Project::open(root.path()).unwrap();
    let plan = plan(vec![row(
        "op-1",
        &format!("{DOC}#Idle_timeout"),
        OperationOutcome::Apply,
    )]);
    let mut result = result_from_plan(&plan);
    assert_eq!(result.outcome, FoldOutcome::Refused);
    assert!(check_drift(&project, &files, &plan, &mut result));
    assert!(write_in_order(&project, &files).unwrap());
    assert_eq!(text(root.path(), NEW), "created\n");
    assert_eq!(text(root.path(), SPEC), "new\n");
    restore(&project, &files).unwrap();
    assert!(!root.path().join(NEW).exists());
    assert_eq!(text(root.path(), SPEC), "old\n");
}

#[test]
fn drift_refuses_the_apply_rows_of_a_changed_document_in_fold_order() {
    let (root, files) = fixture();
    fs::write(root.path().join(SPEC), "edited\n").unwrap();
    fs::create_dir_all(root.path().join("openspec/specs/notifications")).unwrap();
    fs::write(root.path().join(NEW), "appeared\n").unwrap();
    let project = vibe_safefs::Project::open(root.path()).unwrap();
    let plan = plan(vec![
        row(
            "op-1",
            &format!("{DOC}#Idle_timeout"),
            OperationOutcome::Apply,
        ),
        row(
            "op-2",
            "spec://org.acme/auth/openspec/notifications#Daily_digest",
            OperationOutcome::Apply,
        ),
        row(
            "op-3",
            &format!("{DOC}#Gone"),
            OperationOutcome::AlreadyApplied,
        ),
    ]);
    let mut result = result_from_plan(&plan);
    assert!(!check_drift(&project, &files, &plan, &mut result));
    let rows: Vec<(OperationOutcome, Option<&str>)> = result
        .operations
        .iter()
        .map(|row| (row.outcome, row.code))
        .collect();
    assert_eq!(
        rows,
        [
            (OperationOutcome::Refused, Some("stale-base")),
            (OperationOutcome::Refused, Some("stale-base")),
            (OperationOutcome::AlreadyApplied, None),
        ]
    );
    let found: Vec<(Option<&str>, Option<&str>)> = result
        .diagnostics
        .iter()
        .map(|d| (d.file.as_deref(), d.address.as_deref()))
        .collect();
    let session = format!("{DOC}#Idle_timeout");
    assert_eq!(
        found,
        [
            (Some(SPEC), Some(session.as_str())),
            (
                Some(NEW),
                Some("spec://org.acme/auth/openspec/notifications#Daily_digest")
            ),
        ]
    );
    assert!(result.diagnostics.iter().all(|d| d.code == "stale-base"
        && d.message == "the file changed after the fold read it"
        && d.fix.as_deref() == Some("run vibe change apply again")));
    assert_eq!(text(root.path(), SPEC), "edited\n");
    assert_eq!(text(root.path(), NEW), "appeared\n");
}

#[test]
fn post_verify_names_the_first_differing_unit_and_an_applied_fold_lists_its_files() {
    let doc: SpecDoc = vibe_specdoc::from_xml(concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
        "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
        "  <title>Session</title>\n",
        "  <Idle_timeout title=\"Idle timeout\">\n",
        "    <p>Ends after 10 minutes.</p>\n",
        "  </Idle_timeout>\n",
        "</spec>\n",
    ))
    .unwrap();
    let digest = vibe_specdoc::unit_digest(&doc.sections[0]);
    let units = vec![
        TouchedUnit {
            document: "openspec/session".to_string(),
            id: "Idle_timeout".to_string(),
            digest: digest.clone(),
        },
        TouchedUnit {
            document: "openspec/session".to_string(),
            id: "Gone".to_string(),
            digest,
        },
    ];
    let read_back = |document: &str| (document == "openspec/session").then_some(&doc);
    assert!(first_mismatch(&units[..1], read_back).is_none());
    assert_eq!(
        first_mismatch(&units, read_back).map(|unit| unit.id.as_str()),
        Some("Gone")
    );
    assert_eq!(
        first_mismatch(&units, |_: &str| None).map(|unit| unit.id.as_str()),
        Some("Idle_timeout")
    );
    let (_root, files) = fixture();
    let diagnostic = mismatch("org.acme/auth", first_mismatch(&units, read_back), &files);
    assert_eq!(diagnostic.code, "post-verify-mismatch");
    assert_eq!(
        diagnostic.address.as_deref(),
        Some("spec://org.acme/auth/openspec/session#Gone")
    );
    assert_eq!(diagnostic.file.as_deref(), Some(SPEC));
    assert_eq!(
        diagnostic.fix.as_deref(),
        Some("report this as a defect; the files were restored")
    );
    assert_eq!(mismatch("org.acme/auth", None, &files).address, None);
    let plan = plan(vec![
        row(
            "op-1",
            &format!("{DOC}#Idle_timeout"),
            OperationOutcome::Apply,
        ),
        row(
            "op-2",
            &format!("{DOC}#Gone"),
            OperationOutcome::AlreadyApplied,
        ),
    ]);
    let mut result = result_from_plan(&plan);
    finish_applied(
        &mut result,
        &plan,
        vec![
            SPEC.to_string(),
            "openspec/changes/archive/x/closure.toml".to_string(),
        ],
    );
    assert_eq!(result.outcome, FoldOutcome::Applied);
    assert_eq!(
        result.files,
        ["openspec/changes/archive/x/closure.toml", SPEC]
    );
    assert_eq!(
        (
            result.operations[0].outcome,
            result.operations[0].result.clone()
        ),
        (
            OperationOutcome::Applied,
            plan.operations[0].planned.clone()
        )
    );
    assert_eq!(
        (
            result.operations[1].outcome,
            result.operations[1].result.clone()
        ),
        (OperationOutcome::AlreadyApplied, None)
    );
}
