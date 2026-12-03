specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-092#FIRST-HOUR-GATE");

#[path = "vibesdd_support/lesson.rs"]
mod lesson;

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-092#FIRST-HOUR-PAGE")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-092#FIRST-HOUR-FIXTURES")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-092#FIRST-HOUR-GATE")]
fn first_hour_matches_only_its_documented_examples() {
    lesson::check_first_hour();
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-094#VIBESDD-1015-SURFACE")]
fn legacy_flow_lock_1014_lesson() {
    lesson::check_first_hour();
}
