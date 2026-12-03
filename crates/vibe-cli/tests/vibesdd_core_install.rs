specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-MANIFEST");

#[path = "vibesdd_package/support.rs"]
mod support;

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-MANIFEST")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-DEPENDENCIES")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-PROCESS")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-BOOTSTRAP")]
fn starter_accepts_first_pin() {
    support::exercise_package();
}
