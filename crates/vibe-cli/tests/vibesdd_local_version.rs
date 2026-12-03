specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-MANIFEST");

use semver::Version;
use vibe_test_support::UserScratch;

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-MANIFEST")]
fn local_binary_meets_flow_floor() {
    let output = UserScratch::new()
        .vibe()
        .arg("--version")
        .assert()
        .success();
    let stdout = std::str::from_utf8(&output.get_output().stdout).expect("UTF-8 version output");
    let mut lines = stdout.lines();
    let line = lines.next().expect("version line");
    assert_eq!(lines.next(), None, "unexpected extra version output");
    let reported = line.strip_prefix("vibe ").expect("vibe version prefix");
    let version = Version::parse(reported).expect("semantic version");
    assert_eq!(reported, env!("CARGO_PKG_VERSION"));
    assert!(
        version >= Version::new(1, 0, 14),
        "vibe {version} is below the flow floor"
    );
    if env!("CARGO_PKG_VERSION") == "1.0.14" {
        assert_eq!(line, "vibe 1.0.14");
    }
}
