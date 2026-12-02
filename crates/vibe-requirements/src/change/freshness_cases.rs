//! Native operation freshness, pin planning and tombstone preservation.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#FRESHNESS-OF-AN-OPERATION");
use super::documents_cases::{ADDR, ID, SESSION, load, project};
use super::freshness::{replaced, retexted};
use super::model::find_section;
use super::*;
use vibe_dialect::Severity;

pub(super) const REPLACE_15: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<spec xmlns="https://vibevm.org/spec/1">
  <IDLE-TIMEOUT title="Idle timeout" kind="req" key="Idle timeout">
    <p>The system SHALL end a session after 15 minutes without activity.</p>
    <ACTIVE-SESSION-IS-KEPT title="Active session is kept" kind="scenario" key="Active session is kept">
      <p>WHEN a request arrives within 15 minutes THEN the session stays open.</p>
    </ACTIVE-SESSION-IS-KEPT>
    <SESSION-ENDS-WHEN-IDLE title="Session ends when idle" kind="scenario" key="Session ends when idle">
      <p>WHEN no request arrives for 15 minutes THEN the session ends.</p>
    </SESSION-ENDS-WHEN-IDLE>
  </IDLE-TIMEOUT>
</spec>
"#;

pub(super) const ADD_LOGOUT: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<spec xmlns=\"https://vibevm.org/spec/1\">\n  <LOGOUT title=\"Logout\" kind=\"req\" key=\"Logout\">\n    <p>The system SHALL end a session on request.</p>\n  </LOGOUT>\n</spec>\n";

fn digest(session: &str, id: &str) -> String {
    let doc = vibe_specdoc::from_xml(session).unwrap();
    vibe_specdoc::unit_digest(find_section(&doc.sections, id).unwrap())
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#FRESHNESS-OF-AN-OPERATION"
)]
fn operation_freshness_follows_the_pin() {
    let d = digest(SESSION, "IDLE-TIMEOUT");
    let add = ADD_LOGOUT
        .replace("LOGOUT", "REMEMBER-ME")
        .replace("Logout", "Remember me");
    let (model, docs) = load(&project(
        &MIXED.replace("{d}", &d),
        &[("op-1.xml", REPLACE_15), ("op-3.xml", &add)],
        SESSION,
    ));
    let states = operation_states(&model, &docs);
    assert_eq!(
        states.iter().map(|s| s.freshness).collect::<Vec<_>>(),
        [
            Freshness::Fresh,
            Freshness::Stale,
            Freshness::Fresh,
            Freshness::Unknown
        ]
    );
    assert!(states.iter().all(|s| !s.already_applied));
    assert_eq!(states[0].current, d);
    assert_eq!(states[2].current, "absent");
    assert_eq!(change_freshness(&states), Freshness::Stale);
    assert_eq!(change_freshness(&states[2..]), Freshness::Unknown);
    assert_eq!(
        serde_json::to_value(&states[0]).unwrap(),
        serde_json::json!({"id":"op-1","class":"replace","target":format!("{ADDR}#IDLE-TIMEOUT"),"freshness":"fresh","already_applied":false})
    );
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#FRESHNESS-OF-A-CHANGE")]
fn already_applied_operations_leave_the_change_fresh() {
    let pin = format!("sha256:{}", "b".repeat(64));
    let delta = format!(
        "schema=1\n[[operation]]\nid='op-1'\nclass='replace'\ntarget='{ADDR}#IDLE-TIMEOUT'\nbase='{pin}'\npayload='payload/op-1.xml'\n[[operation]]\nid='op-2'\nclass='remove'\ntarget='{ADDR}#GONE'\n[[operation]]\nid='op-3'\nclass='move'\ntarget='{ADDR}#LOGOUT'\nparent='{ADDR}#REQUIREMENTS'\n"
    );
    let (model, docs) = load(&project(
        &delta,
        &[("op-1.xml", REPLACE_15)],
        &SESSION.replace("30 minutes", "15 minutes"),
    ));
    let states = operation_states(&model, &docs);
    assert_eq!(states.len(), 3);
    assert!(states.iter().all(|s| s.already_applied));
    assert_eq!(states[0].freshness, Freshness::Stale);
    assert_eq!(states[1].freshness, Freshness::Unknown);
    assert_eq!(change_freshness(&states), Freshness::Fresh);
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#BASE-PIN")]
fn pins_take_the_current_state_and_warn_on_missing_targets() {
    let pin = format!("sha256:{}", "a".repeat(64));
    let delta = format!(
        "schema=1\n[[operation]]\nid='op-1'\nclass='replace'\ntarget='{ADDR}#IDLE-TIMEOUT'\npayload='payload/op-1.xml'\n[[operation]]\nid='op-2'\nclass='remove'\ntarget='{ADDR}#MISSING-UNIT'\n[[operation]]\nid='op-3'\nclass='add'\ntarget='{ADDR}#LOGOUT'\nparent='{ADDR}#REQUIREMENTS'\npayload='payload/op-3.xml'\n[[operation]]\nid='op-4'\nclass='remove'\ntarget='{ADDR}#LEGACY-GRACE'\nbase='{pin}'\n"
    );
    let (model, docs) = load(&project(
        &delta,
        &[("op-1.xml", REPLACE_15), ("op-3.xml", ADD_LOGOUT)],
        SESSION,
    ));
    let report = plan_pins(&model, &docs, false);
    assert_eq!(report.protocol, "vibe-change-pin/1");
    assert_eq!(report.change, ID);
    assert_eq!(
        report
            .operations
            .iter()
            .map(|row| (row.before.as_deref(), row.after.as_deref()))
            .collect::<Vec<_>>(),
        [
            (None, Some(digest(SESSION, "IDLE-TIMEOUT").as_str())),
            (None, None),
            (None, None),
            (Some(pin.as_str()), Some(pin.as_str()))
        ]
    );
    assert_eq!(report.diagnostics.len(), 2);
    for (diagnostic, (code, id)) in report.diagnostics.iter().zip([
        ("target-missing", "MISSING-UNIT"),
        ("target-exists", "LOGOUT"),
    ]) {
        assert_eq!(diagnostic.code, code);
        assert_eq!(diagnostic.severity, Severity::Warning);
        assert_eq!(
            diagnostic.address.as_deref(),
            Some(format!("{ADDR}#{id}").as_str())
        );
        assert_eq!(
            diagnostic.file.as_deref(),
            Some("vibevm/vibespecs/common/SESSION.xml")
        );
    }
    let refreshed = plan_pins(&model, &docs, true);
    assert_eq!(
        refreshed.operations[3].after,
        Some(digest(SESSION, "LEGACY-GRACE"))
    );
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#OPERATION-REPLACE")]
fn replace_keeps_tombstone_children_of_the_old_unit() {
    let old=vibe_specdoc::from_xml(&SESSION.replace("      <SESSION-ENDS-WHEN-IDLE title=\"Session ends when idle\" kind=\"scenario\" key=\"Session ends when idle\">\n        <p>WHEN no request arrives for 30 minutes THEN the session ends.</p>\n", "      <SESSION-ENDS-WHEN-IDLE title=\"Session ends when idle\" key=\"Session ends when idle\">\n        <status stage=\"spec\" state=\"void\"/>\n")).unwrap();
    let new=vibe_specdoc::from_xml(&REPLACE_15.replace("    <SESSION-ENDS-WHEN-IDLE title=\"Session ends when idle\" kind=\"scenario\" key=\"Session ends when idle\">\n      <p>WHEN no request arrives for 15 minutes THEN the session ends.</p>\n    </SESSION-ENDS-WHEN-IDLE>\n", "")).unwrap();
    let current = find_section(&old.sections, "IDLE-TIMEOUT").unwrap();
    let payload = find_section(&new.sections, "IDLE-TIMEOUT").unwrap();
    let result = replaced(current, payload);
    assert_eq!(
        result
            .sections
            .iter()
            .map(|s| s.id.as_deref())
            .collect::<Vec<_>>(),
        [
            Some("ACTIVE-SESSION-IS-KEPT"),
            Some("SESSION-ENDS-WHEN-IDLE")
        ]
    );
    assert_eq!(result.sections[1], current.sections[1]);
    let result = retexted(current, payload);
    assert_eq!(result.sections, current.sections);
    assert_eq!(result.blocks, payload.blocks);
}

const MIXED: &str = r#"schema = 1

[[operation]]
id = "op-1"
class = "replace"
target = "spec://org.fixture/alpha/common/SESSION#IDLE-TIMEOUT"
base = "{d}"
payload = "payload/op-1.xml"

[[operation]]
id = "op-2"
class = "remove"
target = "spec://org.fixture/alpha/common/SESSION#LEGACY-GRACE"
base = "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"

[[operation]]
id = "op-3"
class = "add"
target = "spec://org.fixture/alpha/common/SESSION#REMEMBER-ME"
parent = "spec://org.fixture/alpha/common/SESSION#REQUIREMENTS"
base = "absent"
payload = "payload/op-3.xml"

[[operation]]
id = "op-4"
class = "rename"
target = "spec://org.fixture/alpha/common/SESSION#LOGOUT"
to_key = "EXPLICIT-LOGOUT"
"#;
