specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-092#TRIALS-SUITE");

#[path = "trial_vibesdd/closure.rs"]
mod closure;
#[path = "trial_vibesdd/coordination.rs"]
mod coordination;
#[path = "trial_vibesdd/first.rs"]
mod first;
#[path = "vibesdd_support/lesson.rs"]
mod lesson;
#[path = "trial_vibesdd/support.rs"]
mod support;

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-092#TRIALS-LIST")]
fn trial_01_offline_first_pin() {
    first::trial_01_offline_first_pin();
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-092#TRIALS-LIST")]
fn trial_02_pinned_lifecycle() {
    first::trial_02_pinned_lifecycle();
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-092#TRIALS-LIST")]
fn trial_03_four_state_denominators() {
    first::trial_03_four_state_denominators();
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-092#TRIALS-LIST")]
fn trial_04_merge_replay() {
    coordination::trial_04_merge_replay();
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-092#TRIALS-LIST")]
fn trial_05_reconcile_all_stale_pins() {
    coordination::trial_05_reconcile_all_stale_pins();
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-092#TRIALS-LIST")]
fn trial_06_authored_question_parity() {
    coordination::trial_06_authored_question_parity();
}
