//! Step 6 refuses unaccounted children and newly broken unit rules.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-UNIT-RULES");

use super::documents_cases::{ADDR, SESSION, load, project};
use super::freshness_cases::REPLACE_15;
use super::*;

fn evaluate(delta: &str, payloads: &[(&str, &str)]) -> FoldEvaluation {
    let (model, docs) = load(&project(delta, payloads, SESSION));
    plan_fold(&model, &docs, true)
}

fn operation(n: u8, class: &str, target: &str, fields: &str) -> String {
    format!("\n[[operation]]\nid='op-{n}'\nclass='{class}'\ntarget='{ADDR}#{target}'\n{fields}\n")
}

fn add(n: u8, id: &str, parent_fragment: &str) -> String {
    operation(
        n,
        "add",
        id,
        &format!("parent='{ADDR}{parent_fragment}'\npayload='payload/op-{n}.xml'"),
    )
}

fn unit(id: &str, attrs: &str, body: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<spec xmlns=\"https://vibevm.org/spec/1\">\n  <{id} {attrs}>\n{body}  </{id}>\n</spec>\n"
    )
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#EXAMPLE-DROPPED-CHILD")]
fn replace_that_drops_a_scenario_is_refused() {
    let payload = REPLACE_15.replace("    <ACTIVE-SESSION-IS-KEPT title=\"Active session is kept\" kind=\"scenario\" key=\"Active session is kept\">\n      <p>WHEN a request arrives within 15 minutes THEN the session stays open.</p>\n    </ACTIVE-SESSION-IS-KEPT>\n", "");
    let delta = String::from("schema=1\n")
        + &operation(1, "replace", "IDLE-TIMEOUT", "payload='payload/op-1.xml'");
    let e = evaluate(&delta, &[("op-1.xml", &payload)]);
    let row = &e.plan.operations[0];
    assert_eq!(
        (row.outcome, row.code, &row.planned),
        (OperationOutcome::Refused, Some("child-unaccounted"), &None)
    );
    assert_eq!(
        e.plan.would_drop,
        [WouldDrop {
            operation: "op-1".into(),
            target: format!("{ADDR}#IDLE-TIMEOUT"),
            missing: vec!["Active session is kept".into()]
        }]
    );
    assert_eq!(
        e.plan.diagnostics[0].message,
        "the replacement drops child units: Active session is kept"
    );
    let e = evaluate(
        &(delta + &operation(2, "remove", "ACTIVE-SESSION-IS-KEPT", "")),
        &[("op-1.xml", &payload)],
    );
    assert!(
        e.plan
            .operations
            .iter()
            .all(|row| row.outcome == OperationOutcome::Apply)
    );
    assert!(e.plan.would_drop.is_empty());
    let idle =
        model::find_section(&e.documents["common/SESSION"].sections, "IDLE-TIMEOUT").unwrap();
    let [live, dead] = &idle.sections[..] else {
        panic!("expected one live unit and one tombstone")
    };
    assert_eq!(live.id.as_deref(), Some("SESSION-ENDS-WHEN-IDLE"));
    assert_eq!(dead.id.as_deref(), Some("ACTIVE-SESSION-IS-KEPT"));
    assert!(model::is_tombstone(dead));
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#CHILD-ACCOUNTING")]
fn a_child_of_a_child_cannot_be_dropped() {
    let payload = SESSION.replace("  <title>Session</title>\n", "").replace("      <SESSION-ENDS-WHEN-IDLE title=\"Session ends when idle\" kind=\"scenario\" key=\"Session ends when idle\">\n        <p>WHEN no request arrives for 30 minutes THEN the session ends.</p>\n      </SESSION-ENDS-WHEN-IDLE>\n", "");
    let delta = String::from("schema=1\n")
        + &operation(1, "replace", "REQUIREMENTS", "payload='payload/op-1.xml'");
    let e = evaluate(&delta, &[("op-1.xml", &payload)]);
    assert_eq!(e.plan.operations[0].code, Some("child-unaccounted"));
    assert_eq!(e.plan.would_drop[0].missing, ["Session ends when idle"]);
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-UNIT-RULES")]
fn results_that_break_unit_rules_are_refused() {
    let delta = String::from("schema=1\n")
        + &add(1, "STRAY", "")
        + &add(2, "SECOND-LOGOUT", "#REQUIREMENTS")
        + &add(3, "RULE-ONE", "#IDLE-TIMEOUT")
        + &add(4, "INNER-REQ", "#ACTIVE-SESSION-IS-KEPT")
        + &operation(5, "replace", "LOGOUT", "payload='payload/op-5.xml'");
    let e = evaluate(
        &delta,
        &[
            (
                "op-1.xml",
                &unit(
                    "STRAY",
                    r#"title="Stray" kind="scenario" key="Stray""#,
                    "    <p>A stray scenario.</p>\n",
                ),
            ),
            (
                "op-2.xml",
                &unit(
                    "SECOND-LOGOUT",
                    r#"title="Second logout" kind="req" key="Logout""#,
                    "    <p>The system SHALL log out twice.</p>\n",
                ),
            ),
            (
                "op-3.xml",
                &unit(
                    "RULE-ONE",
                    r#"title="Rule one" kind="principle" key="Rule one""#,
                    "    <p>Keep it simple.</p>\n",
                ),
            ),
            (
                "op-4.xml",
                &unit(
                    "INNER-REQ",
                    r#"title="Inner" kind="req" key="Inner""#,
                    "    <p>The system SHALL nest.</p>\n",
                ),
            ),
            (
                "op-5.xml",
                &unit(
                    "LOGOUT",
                    r#"title="Logout" kind="req" key="Logout""#,
                    "    <p>The system SHALL end a session on request.</p>\n    <ACTIVE-SESSION-IS-KEPT title=\"Copy\" kind=\"scenario\" key=\"Copy\">\n      <p>A copied scenario.</p>\n    </ACTIVE-SESSION-IS-KEPT>\n",
                ),
            ),
        ],
    );
    assert!(e.plan.would_drop.is_empty());
    assert!(e.documents.is_empty() && e.touched.is_empty());
    for (id, code, message) in [
        ("op-1", "unit-rule-violated", "scenario-parent"),
        ("op-2", "duplicate-key", "two sibling units with one key"),
        ("op-3", "unit-rule-violated", "principle-not-in-req"),
        ("op-4", "unit-rule-violated", "scenario-has-no-kinded-unit"),
        ("op-5", "unit-rule-violated", "ids-unique"),
    ] {
        let row = e.plan.operations.iter().find(|r| r.id == id).unwrap();
        assert_eq!(
            (row.outcome, row.code, &row.planned),
            (OperationOutcome::Refused, Some(code), &None)
        );
        let diag = e
            .plan
            .diagnostics
            .iter()
            .find(|d| d.address.as_ref() == Some(&row.target))
            .unwrap();
        assert!(diag.message.contains(message), "{}", diag.message);
    }
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-UNIT-RULES")]
fn refused_rename_restores_the_original_parent_address() {
    // Valid new id, but its key would duplicate the adjacent tombstone's key.
    let delta = String::from("schema=1\n")
        + &operation(1, "rename", "LOGOUT", "to_key='Logout'")
        + &add(2, "CONFIRMED", "#LOGOUT");
    let e = evaluate(
        &delta,
        &[(
            "op-2.xml",
            &unit(
                "CONFIRMED",
                r#"title="Confirmed" kind="scenario""#,
                "    <p>Logout is confirmed.</p>\n",
            ),
        )],
    );
    assert_eq!(e.plan.operations[0].code, Some("duplicate-key"));
    assert_eq!(e.plan.operations[1].outcome, OperationOutcome::Apply);
    let sections = &e.documents["common/SESSION"].sections;
    assert!(model::find_section(sections, "Logout").is_none());
    let parent = model::find_section(sections, "LOGOUT").unwrap();
    assert_eq!(
        parent.sections.last().unwrap().id.as_deref(),
        Some("CONFIRMED")
    );
}
