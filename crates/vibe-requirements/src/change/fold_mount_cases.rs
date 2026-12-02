//! Native changes cannot write a dialect's declared mount.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-NATIVE-CHANGE-TARGETS-NATIVE-DOCUMENTS"
);

use super::documents_cases::{SESSION, load, project};
use super::freshness_cases::ADD_LOGOUT;
use super::*;
use std::fs;
use vibe_dialect::Severity;

const MANIFEST: &str = r#"[project]
group='org.fixture'
name='alpha'
version='1.0.0'

[[project.sources]]
directory = "openspec"
media = "text/markdown"
interpretation = "dialect"
role = "spec"
loading = "scan"
dialect = "openspec"
edition = "2.2"
mount = "os"
"#;
const DELTA: &str = r#"schema = 1

[[operation]]
id = "op-1"
class = "remove"
target = "spec://org.fixture/alpha/os/session#LEGACY-GRACE"

[[operation]]
id = "op-2"
class = "add"
target = "spec://org.fixture/alpha/os/session#REMEMBER-ME"
parent = "spec://org.fixture/alpha/os/session#REQUIREMENTS"
payload = "payload/op-2.xml"

[[operation]]
id = "op-3"
class = "remove"
target = "spec://org.fixture/alpha/common/SESSION#LOGOUT"
"#;
const MIRROR: &str = "vibevm/vibespecs/os/session.xml";
const MESSAGE: &str = "the operation names the lowered tree `os` of the dialect source `openspec`; a native change cannot change it";

fn fixture(with_dialect_row: bool, with_mirror: bool) -> tempfile::TempDir {
    let payload = ADD_LOGOUT
        .replace("LOGOUT", "REMEMBER-ME")
        .replace("Logout", "Remember me");
    let root = project(DELTA, &[("op-2.xml", &payload)], SESSION);
    if with_mirror {
        fs::create_dir_all(root.path().join("vibevm/vibespecs/os")).unwrap();
        fs::write(root.path().join(MIRROR), SESSION).unwrap();
    }
    if with_dialect_row {
        fs::write(root.path().join("vibe.toml"), MANIFEST).unwrap();
        fs::create_dir(root.path().join("openspec")).unwrap();
    }
    root
}

fn assert_row(plan: &FoldPlan, id: &str, outcome: OperationOutcome, code: Option<&str>) {
    let row = plan.operations.iter().find(|row| row.id == id).unwrap();
    assert_eq!((row.outcome, row.code), (outcome, code), "{id}");
}

fn assert_mounted(plan: &FoldPlan, file: Option<&str>) {
    assert!(plan.refused());
    assert_eq!(plan.diagnostics.len(), 2);
    for (diag, (id, unit)) in plan
        .diagnostics
        .iter()
        .zip([("op-1", "LEGACY-GRACE"), ("op-2", "REMEMBER-ME")])
    {
        assert_row(
            plan,
            id,
            OperationOutcome::Refused,
            Some("unsupported-target-format"),
        );
        assert_eq!(diag.code, "unsupported-target-format");
        assert_eq!(diag.severity, Severity::Error);
        assert_eq!(
            diag.address,
            Some(format!("spec://org.fixture/alpha/os/session#{unit}"))
        );
        assert_eq!(diag.file.as_deref(), file);
        assert_eq!(diag.message, MESSAGE);
        assert_eq!((diag.start_line, diag.end_line), (None, None));
        assert_eq!(
            diag.fix.as_deref(),
            Some("change these units through a change of that dialect")
        );
    }
    assert_row(plan, "op-3", OperationOutcome::Apply, None);
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-NATIVE-CHANGE-TARGETS-NATIVE-DOCUMENTS"
)]
fn operations_on_a_lowered_tree_are_refused() {
    let root = fixture(true, true);
    let (model, docs) = load(&root);
    assert_eq!(docs.mounts, [("os".to_owned(), "openspec".to_owned())]);
    assert_mounted(&plan_fold(&model, &docs, true).plan, Some(MIRROR));
    let strict = plan_fold(&model, &docs, false).plan;
    for id in ["op-1", "op-2"] {
        assert_row(
            &strict,
            id,
            OperationOutcome::Refused,
            Some("unsupported-target-format"),
        );
    }
    assert_row(
        &strict,
        "op-3",
        OperationOutcome::Refused,
        Some("unpinned-base"),
    );
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-NATIVE-CHANGE-TARGETS-NATIVE-DOCUMENTS"
)]
fn a_missing_mirror_file_is_still_a_lowered_document() {
    let root = fixture(true, false);
    let (model, docs) = load(&root);
    assert!(docs.get("os/session").is_none());
    assert_mounted(&plan_fold(&model, &docs, true).plan, None);
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-NATIVE-CHANGE-TARGETS-NATIVE-DOCUMENTS"
)]
fn the_same_documents_are_native_without_a_dialect_row() {
    let root = fixture(false, true);
    let (model, docs) = load(&root);
    assert!(docs.mounts.is_empty());
    let plan = plan_fold(&model, &docs, true).plan;
    for id in ["op-1", "op-2", "op-3"] {
        assert_row(&plan, id, OperationOutcome::Apply, None);
    }
}
