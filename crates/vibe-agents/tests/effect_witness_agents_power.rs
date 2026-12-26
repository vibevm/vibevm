#![deny(unsafe_code)]
use serde_json::{Value, json};
use vibe_agents::runtime::{
    bridge::Bridge,
    lifecycle::{Assertion, Awake},
};
struct Lease;
impl Assertion for Lease {
    fn held(&mut self) -> bool {
        true
    }
}
fn acquire(settings: Value) -> Option<bool> {
    let mut awake = Awake::default();
    let mut requested = None;
    awake
        .reconcile(&Bridge::power_preferences(&settings), false, |display| {
            requested = Some(display);
            Ok(Box::new(Lease))
        })
        .unwrap();
    requested
}
#[test]
// effect-witness: SET-AGENTS-KEEP-COMPUTER-AWAKE
fn keep_awake() {
    assert_eq!(acquire(json!({"keep_awake":"off"})), None);
    assert_eq!(acquire(json!({"keep_awake":"on"})), Some(false));
}
#[test]
// effect-witness: SET-AGENTS-KEEP-SCREEN-ON
fn display() {
    for display in [false, true] {
        assert_eq!(
            acquire(json!({"keep_awake":"on","keep_display_on":display})),
            Some(display)
        );
    }
}
