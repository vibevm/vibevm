//! Check planned OpenSpec patches in memory before retaining their edits.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#PATCH-POST-VERIFY");
use super::fold::patch_fold;
use super::*;
use std::fs;

const MANIFEST: &str = concat!(
    "[project]\n",
    "group = \"org.acme\"\n",
    "name = \"auth\"\n",
    "version = \"1.0.0\"\n",
    "\n",
    "[[project.sources]]\n",
    "directory = \"openspec\"\n",
    "media = \"text/markdown\"\n",
    "interpretation = \"dialect\"\n",
    "role = \"spec\"\n",
    "loading = \"scan\"\n",
    "dialect = \"openspec\"\n",
    "edition = \"2.2\"\n",
    "mount = \"openspec\"\n",
);
const SESSION: &str = concat!(
    "# Session\n",
    "\n",
    "## Purpose\n",
    "\n",
    "Sessions keep a user signed in between requests and end when the user is away.\n",
    "\n",
    "## Requirements\n",
    "\n",
    "### Requirement: Idle timeout\n",
    "\n",
    "The system SHALL end a session after 15 minutes without activity.\n",
    "\n",
    "#### Scenario: Active session is kept\n",
    "\n",
    "- **WHEN** a request arrives within 15 minutes\n",
    "- **THEN** the session stays open\n",
    "\n",
    "#### Scenario: Session ends when idle\n",
    "\n",
    "- **WHEN** no request arrives for 15 minutes\n",
    "- **THEN** the session is closed\n",
);
const SHORTEN: &str = concat!(
    "## MODIFIED Requirements\n",
    "\n",
    "### Requirement: Idle timeout\n",
    "\n",
    "The system SHALL end a session after 10 minutes without activity.\n",
    "\n",
    "#### Scenario: Active session is kept\n",
    "\n",
    "- **WHEN** a request arrives within 10 minutes\n",
    "- **THEN** the session stays open\n",
    "\n",
    "#### Scenario: Session ends when idle\n",
    "\n",
    "- **WHEN** no request arrives for 10 minutes\n",
    "- **THEN** the session is closed\n",
);
const RETIRE: &str =
    "## REMOVED Requirements\n\n### Requirement: Idle timeout\n**Reason**: No timeout any more.\n";
const TODAY: &str = "2026-11-30";

fn read(files: &[(&str, &str)]) -> DialectChanges {
    let root = tempfile::tempdir().unwrap();
    for (path, text) in [("vibe.toml", MANIFEST)].iter().chain(files) {
        let file = root.path().join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }
    read_dialect_changes(&vibe_workspace::Workspace::discover_selected(root.path()).unwrap())
        .unwrap()
}

fn first(fold: &DialectFold) -> (OperationOutcome, Option<&'static str>) {
    let row = &fold.evaluation.plan.operations[0];
    (row.outcome, row.code)
}

fn plan(read: &DialectChanges, id: &str) -> DialectFold {
    let Ok(Named::Dialect(change)) = resolve(read, id) else {
        panic!("{id} names no dialect change");
    };
    plan_dialect_fold(read, change, true, TODAY).unwrap()
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-081#PATCH-POST-VERIFY")]
fn a_valid_change_is_patched_in_memory() {
    let read = read(&[
        ("openspec/specs/session/spec.md", SESSION),
        ("openspec/changes/shorten/specs/session/spec.md", SHORTEN),
    ]);
    let fold = plan(&read, "openspec:shorten");
    assert_eq!(first(&fold), (OperationOutcome::Apply, None));
    let expected = SESSION.replace("15 minutes", "10 minutes").into_bytes();
    assert_eq!(
        fold.edits,
        [vibe_dialect::TextEdit {
            path: "specs/session/spec.md".into(),
            start: 0,
            end: SESSION.len(),
            replacement: expected.clone()
        }]
    );
    let file = fold
        .edited
        .as_ref()
        .unwrap()
        .files
        .iter()
        .find(|f| f.path == "specs/session/spec.md")
        .unwrap();
    assert_eq!(file.bytes, expected);
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#STEP7-PREVIEW")]
fn dialect_preview_distinguishes_patch_from_prior_refusal() {
    let inputs = [
        ("openspec/specs/session/spec.md", SESSION),
        ("openspec/changes/shorten/specs/session/spec.md", SHORTEN),
    ];
    let held = read(&inputs);
    let fold = plan(&held, "openspec:shorten");
    assert_eq!(fold.evaluation.writable_preview, WritablePreview::CheckedOk);
    assert!(fold.edited.is_some());

    let Ok(Named::Dialect(change)) = resolve(&held, "openspec:shorten") else {
        panic!("openspec:shorten names no dialect change");
    };
    let unpinned = plan_dialect_fold(&held, change, false, TODAY).unwrap();
    assert_eq!(
        unpinned.evaluation.writable_preview,
        WritablePreview::UncheckedRefusedPlan
    );
    assert_eq!(
        first(&unpinned),
        (OperationOutcome::Refused, Some("unpinned-base"))
    );
    assert!(unpinned.edits.is_empty() && unpinned.edited.is_none());

    let retired = read(&[
        ("openspec/specs/session/spec.md", SESSION),
        ("openspec/changes/retire/specs/session/spec.md", RETIRE),
    ]);
    let fold = plan(&retired, "openspec:retire");
    assert_eq!(
        fold.evaluation.writable_preview,
        WritablePreview::CheckedRefused
    );
    assert_eq!(
        first(&fold),
        (OperationOutcome::Refused, Some("unit-rule-violated"))
    );
    assert!(fold.edits.is_empty() && fold.edited.is_none());
    let Ok(Named::Dialect(change)) = resolve(&retired, "openspec:retire") else {
        panic!("openspec:retire names no dialect change");
    };
    let source = retired.source_of(change).unwrap();
    let original = source
        .tree
        .files
        .iter()
        .find(|f| f.path == "specs/session/spec.md")
        .unwrap();
    assert_eq!(original.bytes, SESSION.as_bytes());
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#FOLD-PLANNED-RULES")]
fn the_editions_rules_refuse_the_planned_text() {
    let retired = read(&[
        ("openspec/specs/session/spec.md", SESSION),
        ("openspec/changes/retire/specs/session/spec.md", RETIRE),
    ]);
    let fold = plan(&retired, "openspec:retire");
    assert_eq!(
        first(&fold),
        (OperationOutcome::Refused, Some("unit-rule-violated"))
    );
    assert!(fold.evaluation.plan.diagnostics.iter().any(|d| d.message
        == "the Requirements section of this capability spec holds no requirement"
        && d.file.as_deref() == Some("openspec/specs/session/spec.md")));
    assert!(fold.edits.is_empty() && fold.edited.is_none());
    let duplicate = format!(
        "{SESSION}\n### Requirement: Idle timeout\n\nThe system SHALL keep a second copy.\n\n#### Scenario: Copy\n\n- a copy\n"
    );
    let repeated = read(&[
        ("openspec/specs/session/spec.md", &duplicate),
        ("openspec/changes/shorten/specs/session/spec.md", SHORTEN),
    ]);
    assert_eq!(
        first(&plan(&repeated, "openspec:shorten")),
        (OperationOutcome::Refused, Some("duplicate-key"))
    );
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-081#PATCH-POST-VERIFY")]
fn a_patch_that_misses_its_plan_is_refused() {
    let read = read(&[
        ("openspec/specs/session/spec.md", SESSION),
        ("openspec/changes/shorten/specs/session/spec.md", SHORTEN),
    ]);
    let Ok(Named::Dialect(change)) = resolve(&read, "openspec:shorten") else {
        panic!("openspec:shorten names no dialect change")
    };
    let mut fold = plan_dialect_fold(&read, change, true, TODAY).unwrap();
    assert!(fold.edited.is_some());
    for unit in &mut fold.evaluation.touched {
        unit.digest = format!("sha256:{}", "0".repeat(64));
    }
    patch_fold(&read, change, &mut fold);
    assert_eq!(
        first(&fold),
        (OperationOutcome::Refused, Some("post-verify-mismatch"))
    );
    assert!(fold.evaluation.plan.diagnostics.iter().any(|d| d.code=="post-verify-mismatch" && d.message=="the unit `Idle_timeout` of `session` does not have the planned digest after the edits" && d.file.as_deref()==Some("openspec/specs/session/spec.md")));
    assert!(fold.edits.is_empty() && fold.edited.is_none());
}
