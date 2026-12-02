//! End-to-end tests for applying a native change.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-COMMAND");
mod overlay_support;
use overlay_support::*;

fn replace_delta(base: &str) -> String {
    format!(
        "schema = 1\n\n[[operation]]\nid = \"op-1\"\nclass = \"replace\"\ntarget = \"{ADDR}#IDLE-TIMEOUT\"\nbase = \"{base}\"\npayload = \"payload/op-1.xml\"\n"
    )
}

fn session_digest(id: &str) -> String {
    let doc = vibe_specdoc::from_xml(SESSION).unwrap();
    let mut pending: Vec<_> = doc.sections.iter().collect();
    while let Some(section) = pending.pop() {
        if section.id.as_deref() == Some(id) {
            return vibe_specdoc::unit_digest(section);
        }
        pending.extend(&section.sections);
    }
    panic!("missing fixture section {id}");
}

fn json_apply(o: &Overlay, flags: &[&str], code: i32) -> serde_json::Value {
    let mut args = vec!["--json", "change", "apply", ID];
    args.extend_from_slice(flags);
    let out = o.vibe(&args);
    assert_eq!(
        out.status.code(),
        Some(code),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-COMMAND")]
fn apply_folds_a_fresh_change_and_writes_the_expected_bytes() {
    let o = Overlay::new(
        &replace_delta(&session_digest("IDLE-TIMEOUT")),
        &[("op-1.xml", REPLACE_15)],
    );
    let mut expected = o.snapshot();
    let path = "vibevm/vibespecs/common/SESSION.xml";
    *expected.get_mut(std::path::Path::new(path)).unwrap() =
        SESSION.replace("30 minutes", "15 minutes").into_bytes();
    let report = json_apply(&o, &[], 0);
    assert_eq!(report["protocol"], "vibe-fold-result/1");
    assert_eq!(report["outcome"], "applied");
    assert_eq!(report["files"], serde_json::json!([path]));
    assert_eq!(report["operations"][0]["outcome"], "applied");
    assert_eq!(report["operations"][0]["result"], o.digest("IDLE-TIMEOUT"));
    assert_eq!(o.snapshot(), expected);
    let repeat = json_apply(&o, &[], 0);
    assert_eq!(repeat["operations"][0]["outcome"], "already-applied");
    assert_eq!(repeat["files"], serde_json::json!([]));
    assert_eq!(o.snapshot(), expected);
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#EXAMPLE-LOST-UPDATE")]
fn a_lost_update_is_refused_then_applies_after_refresh() {
    let d1 = session_digest("IDLE-TIMEOUT");
    let o = Overlay::new(
        &replace_delta(&d1),
        &[("op-1.xml", &REPLACE_15.replace("15 minutes", "20 minutes"))],
    );
    std::fs::write(
        o.session_path(),
        SESSION.replace("30 minutes", "15 minutes"),
    )
    .unwrap();
    let before = o.snapshot();
    let d2 = o.digest("IDLE-TIMEOUT");
    let refused = json_apply(&o, &[], 1);
    assert_eq!(refused["outcome"], "refused");
    assert_eq!(refused["operations"][0]["outcome"], "refused");
    assert_eq!(refused["operations"][0]["code"], "stale-base");
    assert_eq!(refused["files"], serde_json::json!([]));
    let plan = json_apply(&o, &["--plan-only"], 1);
    assert_eq!(plan["operations"][0]["base"], d1);
    assert_eq!(plan["operations"][0]["current"], d2);
    assert_eq!(o.snapshot(), before);
    assert!(o.vibe(&["change", "pin", ID, "--refresh"]).status.success());
    let text = o.vibe(&["change", "apply", ID]);
    assert!(
        text.status.success(),
        "{}",
        String::from_utf8_lossy(&text.stderr)
    );
    assert_eq!(
        String::from_utf8(text.stdout).unwrap(),
        format!(
            "change {ID}: applied\n  op-1 applied\n  wrote vibevm/vibespecs/common/SESSION.xml\n"
        )
    );
    assert_eq!(
        o.read(&o.session_path()),
        SESSION.replace("30 minutes", "20 minutes")
    );
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-EXIT-CODES")]
fn a_dropped_scenario_and_a_usage_error_are_refused() {
    let payload = REPLACE_15.replace("    <ACTIVE-SESSION-IS-KEPT title=\"Active session is kept\" kind=\"scenario\" key=\"Active session is kept\">\n      <p>WHEN a request arrives within 15 minutes THEN the session stays open.</p>\n    </ACTIVE-SESSION-IS-KEPT>\n", "");
    let o = Overlay::new(
        &replace_delta(&session_digest("IDLE-TIMEOUT")),
        &[("op-1.xml", &payload)],
    );
    let before = o.snapshot();
    let refused = json_apply(&o, &[], 1);
    assert_eq!(refused["operations"][0]["code"], "child-unaccounted");
    let plan = json_apply(&o, &["--plan-only"], 1);
    assert_eq!(
        plan["would_drop"][0]["missing"],
        serde_json::json!(["Active session is kept"])
    );
    assert_eq!(o.vibe(&["change", "apply"]).status.code(), Some(2));
    assert_eq!(o.snapshot(), before);
}
