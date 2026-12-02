//! Freshness in the read-only change check.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-CHECK-SHOWS-FRESHNESS");

use super::documents_cases::{ADDR, ID, SESSION, project};
use super::*;

fn check(root: &tempfile::TempDir) -> ChangeCheck {
    check_changes(
        &vibe_workspace::Workspace::discover_selected(root.path()).unwrap(),
        &[ID.to_string()],
    )
    .unwrap()
}

fn digest(id: &str) -> String {
    let doc = vibe_specdoc::from_xml(SESSION).unwrap();
    vibe_specdoc::unit_digest(model::find_section(&doc.sections, id).unwrap())
}

fn remove_delta(base: &str) -> String {
    format!(
        "schema = 1\n\n[[operation]]\nid = \"op-1\"\nclass = \"remove\"\ntarget = \"{ADDR}#LEGACY-GRACE\"\nbase = \"{base}\"\n"
    )
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-CHECK-SHOWS-FRESHNESS"
)]
fn check_reports_operation_freshness() {
    let delta = format!(
        "{}\n[[operation]]\nid = \"op-2\"\nclass = \"rename\"\ntarget = \"{ADDR}#LOGOUT\"\nto_key = \"EXPLICIT-LOGOUT\"\n",
        remove_delta(&digest("LEGACY-GRACE"))
    );
    let report = check(&project(&delta, &[], SESSION));
    let row = &report.changes[0];
    assert!(report.passed && row.passed, "{:?}", row.problems);
    assert_eq!(row.freshness, Some(Freshness::Unknown));
    let states: Vec<_> = row
        .operations
        .iter()
        .map(|op| (op.id.as_str(), op.freshness, op.already_applied))
        .collect();
    assert_eq!(
        states,
        [
            ("op-1", Freshness::Fresh, false),
            ("op-2", Freshness::Unknown, false)
        ]
    );
    let json = serde_json::to_value(&report).unwrap();
    assert_eq!(json["changes"][0]["freshness"], "unknown");
    assert_eq!(
        json["changes"][0]["operations"][0],
        serde_json::json!({"id":"op-1", "class":"remove", "target":format!("{ADDR}#LEGACY-GRACE"), "freshness":"fresh", "already_applied":false})
    );
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-CHECK-SHOWS-FRESHNESS"
)]
fn stale_change_fails_the_check() {
    let delta = remove_delta(&format!("sha256:{}", "a".repeat(64)));
    let report = check(&project(&delta, &[], SESSION));
    let row = &report.changes[0];
    assert!(!report.passed && !row.passed);
    assert_eq!(row.freshness, Some(Freshness::Stale));
    assert_eq!(row.problems, ["freshness is stale"]);
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-CHECK-SHOWS-FRESHNESS"
)]
fn empty_and_unreadable_deltas() {
    let empty = check(&project("schema = 1\n", &[], SESSION));
    let row = &empty.changes[0];
    assert!(empty.passed && row.passed);
    assert_eq!(row.freshness, None);
    assert!(row.operations.is_empty());
    assert_eq!(
        serde_json::to_value(&empty).unwrap()["changes"][0].get("freshness"),
        Some(&serde_json::Value::Null)
    );
    let invalid = check(&project("schema = 7\n", &[], SESSION));
    let row = &invalid.changes[0];
    assert!(!invalid.passed && !row.passed);
    assert_eq!(row.freshness, None);
    assert!(row.operations.is_empty());
    assert_eq!(row.problems.len(), 1);
    assert!(row.problems[0].starts_with(
        "violates REQ spec://org.vibevm.core/vibevm/common/PROP-080#DELTA-READ-REFUSALS"
    ));
}
