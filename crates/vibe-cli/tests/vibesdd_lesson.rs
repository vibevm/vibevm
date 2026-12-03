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
