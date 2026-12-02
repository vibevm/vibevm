//! Operation freshness in the read-only `vibe change check` command.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-CHECK-SHOWS-FRESHNESS");

mod overlay_support;
use overlay_support::*;

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-CHECK-SHOWS-FRESHNESS"
)]
fn check_prints_operation_freshness_and_exits_one_when_stale() {
    let delta = format!(
        "schema = 1\n\n[[operation]]\nid = \"op-1\"\nclass = \"remove\"\ntarget = \"{ADDR}#LEGACY-GRACE\"\nbase = \"sha256:{}\"\n",
        "a".repeat(64)
    );
    let o = Overlay::new(&delta, &[]);
    let before = o.snapshot();
    let out = o.vibe(&["change", "check", ID]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        format!(
            "{ID} failed\n  freshness is stale\n  op op-1 remove {ADDR}#LEGACY-GRACE stale\n0 passed, 1 failed\n"
        )
    );
    assert_eq!(o.snapshot(), before);
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-CHECK-SHOWS-FRESHNESS"
)]
fn check_marks_already_applied_and_passes_when_unknown() {
    let delta = format!(
        "schema = 1\n\n[[operation]]\nid = \"op-1\"\nclass = \"remove\"\ntarget = \"{ADDR}#GONE\"\n\n[[operation]]\nid = \"op-2\"\nclass = \"rename\"\ntarget = \"{ADDR}#LOGOUT\"\nto_key = \"EXPLICIT-LOGOUT\"\n"
    );
    let o = Overlay::new(&delta, &[]);
    let before = o.snapshot();
    let text = o.vibe(&["change", "check", ID]);
    assert!(
        text.status.success(),
        "{}",
        String::from_utf8_lossy(&text.stderr)
    );
    assert_eq!(
        String::from_utf8(text.stdout).unwrap(),
        format!(
            "{ID} passed\n  op op-1 remove {ADDR}#GONE unknown already-applied\n  op op-2 rename {ADDR}#LOGOUT unknown\n1 passed, 0 failed\n"
        )
    );
    let json = o.vibe(&["--json", "change", "check", ID]);
    assert!(
        json.status.success(),
        "{}",
        String::from_utf8_lossy(&json.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(report["changes"][0]["freshness"], "unknown");
    assert_eq!(
        report["changes"][0]["operations"][0]["already_applied"],
        true
    );
    assert_eq!(o.snapshot(), before);
}
