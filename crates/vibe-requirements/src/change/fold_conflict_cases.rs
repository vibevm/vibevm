//! Fold contradictions are judged before freshness and target state.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-CONFLICTS");

use super::documents_cases::{ADDR, SESSION, load, project};
use super::freshness_cases::ADD_LOGOUT;
use super::*;
use vibe_dialect::Severity;

fn plan(rows: &str, payloads: &[(&str, &str)]) -> FoldPlan {
    let delta = format!("schema=1\n{}", rows.replace("@#", &format!("{ADDR}#")));
    let (model, docs) = load(&project(&delta, payloads, SESSION));
    plan_fold(&model, &docs, true).plan
}

fn check(plan: &FoldPlan, id: &str, outcome: OperationOutcome) {
    let row = plan.operations.iter().find(|r| r.id == id).unwrap();
    let code = (outcome == OperationOutcome::Refused).then_some("conflicting-operations");
    assert_eq!((row.outcome, row.code), (outcome, code), "{id}");
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-CONFLICTS")]
fn contradicting_operations_are_refused_together() {
    let remember = ADD_LOGOUT
        .replace("LOGOUT", "REMEMBER-ME")
        .replace("Logout", "Remember me");
    let renamed = ADD_LOGOUT.replace("LOGOUT", "EXPLICIT-LOGOUT");
    let retext = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<spec xmlns=\"https://vibevm.org/spec/1\">\n  <ACTIVE-SESSION-IS-KEPT title=\"Active session is kept\">\n    <p>WHEN a request arrives THEN the session stays open.</p>\n  </ACTIVE-SESSION-IS-KEPT>\n</spec>\n";
    let p = plan(
        r#"[[operation]]
id='op-1'
class='remove'
target='@#IDLE-TIMEOUT'
[[operation]]
id='op-2'
class='retext'
target='@#ACTIVE-SESSION-IS-KEPT'
payload='payload/op-2.xml'
[[operation]]
id='op-3'
class='add'
target='@#REMEMBER-ME'
parent='@#IDLE-TIMEOUT'
payload='payload/op-3.xml'
[[operation]]
id='op-4'
class='rename'
target='@#LOGOUT'
to_key='EXPLICIT-LOGOUT'
[[operation]]
id='op-5'
class='add'
target='@#EXPLICIT-LOGOUT'
parent='@#REQUIREMENTS'
payload='payload/op-5.xml'
[[operation]]
id='op-6'
class='move'
target='@#LEGACY-GRACE'
parent='@#LEGACY-GRACE'
[[operation]]
id='op-7'
class='remove'
target='@#GONE'
"#,
        &[
            ("op-2.xml", retext),
            ("op-3.xml", &remember),
            ("op-5.xml", &renamed),
        ],
    );
    assert_eq!(p.operations.len(), 7);
    assert_eq!(p.diagnostics.len(), 7);
    for (row, diagnostic) in p.operations.iter().zip(&p.diagnostics) {
        if row.id == "op-7" {
            check(&p, &row.id, OperationOutcome::AlreadyApplied);
        } else {
            check(&p, &row.id, OperationOutcome::Refused);
            assert_eq!(diagnostic.severity, Severity::Error);
            assert_eq!(diagnostic.code, "conflicting-operations");
        }
        assert_eq!(diagnostic.address.as_ref(), Some(&row.target));
    }
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-CONFLICTS")]
fn two_operations_on_one_target_conflict() {
    let p = plan(
        r#"[[operation]]
id='op-1'
class='remove'
target='@#LEGACY-GRACE'
[[operation]]
id='op-2'
class='rename'
target='@#LEGACY-GRACE'
to_key='GRACE'
[[operation]]
id='op-3'
class='remove'
target='@#LOGOUT'
"#,
        &[],
    );
    check(&p, "op-1", OperationOutcome::Refused);
    check(&p, "op-2", OperationOutcome::Refused);
    check(&p, "op-3", OperationOutcome::Apply);
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#OPERATION-CLASSES")]
fn move_into_its_own_subtree_conflicts() {
    for (parent, outcome) in [
        ("ACTIVE-SESSION-IS-KEPT", OperationOutcome::Refused),
        ("LEGACY-GRACE", OperationOutcome::Apply),
    ] {
        let p = plan(
            &format!(
                "[[operation]]\nid='op-1'\nclass='move'\ntarget='@#IDLE-TIMEOUT'\nparent='@#{parent}'\n"
            ),
            &[],
        );
        check(&p, "op-1", outcome);
    }
}
