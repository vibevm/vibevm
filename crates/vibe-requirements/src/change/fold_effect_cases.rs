//! Native fold effects, canonical bytes and final digest reporting.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#OPERATION-CLASSES");

use super::documents_cases::{ADDR, SESSION, load, project};
use super::freshness_cases::{ADD_LOGOUT, REPLACE_15};
use super::*;
use vibe_specdoc::{from_xml, unit_digest};

fn evaluate(delta: &str, payloads: &[(&str, &str)]) -> FoldEvaluation {
    let (model, docs) = load(&project(delta, payloads, SESSION));
    plan_fold(&model, &docs, true)
}
fn written(e: &FoldEvaluation) -> String {
    vibe_specdoc::to_xml(&e.documents["common/SESSION"])
}
fn delta(rows: &str) -> String {
    format!("schema=1\n{}", rows.replace('@', ADDR))
}
fn remember_me() -> String {
    ADD_LOGOUT
        .replace("LOGOUT", "REMEMBER-ME")
        .replace("Logout", "Remember me")
}
fn expected_replacement(id: &str, new: &str) -> String {
    let (before, old) = SESSION.split_once(&format!("    <{id} title=")).unwrap();
    let (_, after) = old.split_once(&format!("    </{id}>\n")).unwrap();
    format!("{before}{new}{after}")
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#OPERATION-REMOVE")]
fn remove_turns_the_unit_and_its_children_into_tombstones() {
    let e = evaluate(
        &delta(
            "[[operation]]\nid='op-1'\nclass='remove'\ntarget='@#IDLE-TIMEOUT'\nreason='Superseded.'\nheir='@#LEGACY-GRACE'\n",
        ),
        &[],
    );
    assert_eq!(
        written(&e),
        expected_replacement(
            "IDLE-TIMEOUT",
            r#"    <IDLE-TIMEOUT title="Idle timeout" key="Idle timeout">
      <status stage="spec" state="void" comment="Superseded." ref="spec://org.fixture/alpha/common/SESSION#LEGACY-GRACE"/>
      <ACTIVE-SESSION-IS-KEPT title="Active session is kept" key="Active session is kept">
        <status stage="spec" state="void"/>
      </ACTIVE-SESSION-IS-KEPT>
      <SESSION-ENDS-WHEN-IDLE title="Session ends when idle" key="Session ends when idle">
        <status stage="spec" state="void"/>
      </SESSION-ENDS-WHEN-IDLE>
    </IDLE-TIMEOUT>
"#
        )
    );
    let digest = unit_digest(
        model::find_section(&e.documents["common/SESSION"].sections, "IDLE-TIMEOUT").unwrap(),
    );
    assert_eq!(e.plan.operations[0].planned.as_ref(), Some(&digest));
    assert_eq!(
        e.touched,
        [TouchedUnit {
            document: "common/SESSION".into(),
            id: "IDLE-TIMEOUT".into(),
            digest
        }]
    );
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#OPERATION-RENAME")]
fn rename_inserts_a_tombstone_and_maps_later_addresses() {
    let e = evaluate(
        &delta(
            "[[operation]]\nid='op-1'\nclass='rename'\ntarget='@#LOGOUT'\nto_key='EXPLICIT-LOGOUT'\n",
        ),
        &[],
    );
    assert_eq!(
        written(&e),
        expected_replacement(
            "LOGOUT",
            r#"    <EXPLICIT-LOGOUT title="Logout" kind="req" key="EXPLICIT-LOGOUT">
      <p>The system SHALL end a session on request.</p>
    </EXPLICIT-LOGOUT>
    <LOGOUT title="Logout" key="Logout">
      <status stage="spec" state="void" ref="spec://org.fixture/alpha/common/SESSION#EXPLICIT-LOGOUT"/>
    </LOGOUT>
"#
        )
    );
    assert_eq!(
        e.touched.iter().map(|u| u.id.as_str()).collect::<Vec<_>>(),
        ["EXPLICIT-LOGOUT", "LOGOUT"]
    );
    assert_eq!(
        e.plan.operations[0].planned.as_ref(),
        Some(&e.touched[1].digest)
    );
    let e = evaluate(
        &delta(
            "[[operation]]\nid='op-1'\nclass='rename'\ntarget='@#REQUIREMENTS'\nto_key='RULES'\n[[operation]]\nid='op-2'\nclass='add'\ntarget='@#REMEMBER-ME'\nparent='@#REQUIREMENTS'\npayload='payload/op-2.xml'\n",
        ),
        &[("op-2.xml", &remember_me())],
    );
    let doc = from_xml(&written(&e)).unwrap();
    let [rules, old] = &doc.sections[..] else {
        panic!("expected two top-level sections")
    };
    assert_eq!(rules.id.as_deref(), Some("RULES"));
    assert_eq!(old.id.as_deref(), Some("REQUIREMENTS"));
    assert!(model::is_tombstone(old));
    assert_eq!(
        rules.sections.last().unwrap().id.as_deref(),
        Some("REMEMBER-ME")
    );
    assert_eq!(e.touched[0].digest, unit_digest(rules));
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#OPERATION-ADD")]
fn add_move_replace_and_retext_give_the_expected_document() {
    let delta = delta(
        r#"[[operation]]
id='op-1'
class='replace'
target='@#IDLE-TIMEOUT'
payload='payload/op-1.xml'
[[operation]]
id='op-2'
class='retext'
target='@#LOGOUT'
payload='payload/op-2.xml'
[[operation]]
id='op-3'
class='move'
target='@#LEGACY-GRACE'
parent='@'
[[operation]]
id='op-4'
class='add'
target='@#REMEMBER-ME'
parent='@#REQUIREMENTS'
payload='payload/op-4.xml'
"#,
    );
    let retext = r#"<?xml version="1.0" encoding="UTF-8"?>
<spec xmlns="https://vibevm.org/spec/1">
  <LOGOUT title="Ignored" kind="principle" key="Other">
    <p>The system SHALL end a session on every request.</p>
  </LOGOUT>
</spec>
"#;
    let e = evaluate(
        &delta,
        &[
            ("op-1.xml", REPLACE_15),
            ("op-2.xml", retext),
            ("op-4.xml", &remember_me()),
        ],
    );
    assert!(
        e.plan
            .operations
            .iter()
            .all(|row| row.outcome == OperationOutcome::Apply)
    );
    assert_eq!(
        written(&e),
        r#"<?xml version="1.0" encoding="UTF-8"?>
<spec xmlns="https://vibevm.org/spec/1">
  <title>Session</title>
  <REQUIREMENTS title="Requirements">
    <IDLE-TIMEOUT title="Idle timeout" kind="req" key="Idle timeout">
      <p>The system SHALL end a session after 15 minutes without activity.</p>
      <ACTIVE-SESSION-IS-KEPT title="Active session is kept" kind="scenario" key="Active session is kept">
        <p>WHEN a request arrives within 15 minutes THEN the session stays open.</p>
      </ACTIVE-SESSION-IS-KEPT>
      <SESSION-ENDS-WHEN-IDLE title="Session ends when idle" kind="scenario" key="Session ends when idle">
        <p>WHEN no request arrives for 15 minutes THEN the session ends.</p>
      </SESSION-ENDS-WHEN-IDLE>
    </IDLE-TIMEOUT>
    <LOGOUT title="Logout" kind="req" key="Logout">
      <p>The system SHALL end a session on every request.</p>
    </LOGOUT>
    <REMEMBER-ME title="Remember me" kind="req" key="Remember me">
      <p>The system SHALL end a session on request.</p>
    </REMEMBER-ME>
  </REQUIREMENTS>
  <LEGACY-GRACE title="Legacy grace" kind="req" key="Legacy grace">
    <p>The system SHALL keep a grace period of 5 minutes.</p>
  </LEGACY-GRACE>
</spec>
"#
    );
    assert_eq!(
        e.plan.operations[0].planned,
        Some(unit_digest(&from_xml(REPLACE_15).unwrap().sections[0]))
    );
}
