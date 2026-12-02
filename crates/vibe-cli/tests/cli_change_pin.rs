//! End-to-end tests for pinning native delta operations.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#PIN-COMMAND");
mod overlay_support;
use overlay_support::*;

const DELTA: &str = r##"# Pins come from vibe change pin.
schema = 1

[[operation]]
id = "op-1"
class = "replace"
target = "spec://org.fixture/alpha/common/SESSION#IDLE-TIMEOUT" # the rule
payload = "payload/op-1.xml"

[[operation]]
id = "op-3"
class = "add"
target = "spec://org.fixture/alpha/common/SESSION#REMEMBER-ME"
parent = "spec://org.fixture/alpha/common/SESSION#REQUIREMENTS"
payload = "payload/op-3.xml"
"##;

fn stdout(output: std::process::Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#PIN-COMMAND")]
fn pin_writes_missing_pins_and_keeps_every_other_byte() {
    let o = Overlay::new(
        DELTA,
        &[("op-1.xml", REPLACE_15), ("op-3.xml", REMEMBER_ME)],
    );
    let mut expected = o.snapshot();
    let digest = o.digest("IDLE-TIMEOUT");
    let delta = DELTA
        .replacen(
            "# the rule\n",
            &format!("# the rule\nbase = \"{digest}\"\n"),
            1,
        )
        .replacen(
            "SESSION#REMEMBER-ME\"\n",
            "SESSION#REMEMBER-ME\"\nbase = \"absent\"\n",
            1,
        );
    let path = o.change_dir().join("delta.toml");
    *expected
        .get_mut(path.strip_prefix(o.root.path()).unwrap())
        .unwrap() = delta.into_bytes();
    let pin = ["change", "pin", ID];
    assert_eq!(
        stdout(o.vibe(&pin)),
        format!("change {ID}: 2 pin(s) written\n  op-1 - -> {digest}\n  op-3 - -> absent\n")
    );
    let after = o.snapshot();
    assert_eq!(after, expected);
    assert_eq!(
        stdout(o.vibe(&pin)),
        format!(
            "change {ID}: 0 pin(s) written\n  op-1 {digest} -> {digest}\n  op-3 absent -> absent\n"
        )
    );
    assert_eq!(o.snapshot(), after);
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#PIN-REPORT")]
fn pin_json_reports_before_after_and_warnings() {
    let delta = format!(
        "schema = 1\n\n[[operation]]\nid = \"op-1\"\nclass = \"remove\"\ntarget = \"{ADDR}#MISSING-UNIT\"\n\n[[operation]]\nid = \"op-2\"\nclass = \"remove\"\ntarget = \"{ADDR}#LEGACY-GRACE\"\n"
    );
    let o = Overlay::new(&delta, &[]);
    let digest = o.digest("LEGACY-GRACE");
    let report: serde_json::Value =
        serde_json::from_str(&stdout(o.vibe(&["--json", "change", "pin", ID]))).unwrap();
    assert_eq!(report.as_object().unwrap().len(), 4);
    assert_eq!(report["protocol"], "vibe-change-pin/1");
    assert_eq!(report["change"], ID);
    assert_eq!(
        report["operations"],
        serde_json::json!([{"id":"op-1","before":null,"after":null},{"id":"op-2","before":null,"after":digest}])
    );
    let warnings = report["diagnostics"].as_array().unwrap();
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0]["code"], "target-missing");
    assert_eq!(warnings[0]["severity"], "warning");
    assert_eq!(warnings[0]["address"], format!("{ADDR}#MISSING-UNIT"));
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#PIN-COMMAND")]
fn pin_refresh_rewrites_a_stale_pin_and_a_bad_delta_exits_one() {
    let stale = format!("sha256:{}", "a".repeat(64));
    let delta = format!(
        "schema = 1\n\n[[operation]]\nid = \"op-2\"\nclass = \"remove\"\ntarget = \"{ADDR}#LEGACY-GRACE\"\nbase = \"{stale}\"\n"
    );
    let o = Overlay::new(&delta, &[]);
    let path = o.change_dir().join("delta.toml");
    stdout(o.vibe(&["change", "pin", ID]));
    assert_eq!(o.read(&path), delta);
    stdout(o.vibe(&["change", "pin", ID, "--refresh"]));
    assert_eq!(
        o.read(&path),
        delta.replacen(&stale, &o.digest("LEGACY-GRACE"), 1)
    );
    std::fs::write(&path, "schema = 7\n").unwrap();
    assert_eq!(o.vibe(&["change", "pin", ID]).status.code(), Some(1));
    assert_eq!(o.read(&path), "schema = 7\n");
}
