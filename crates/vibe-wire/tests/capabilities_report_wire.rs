use serde_json::Value;
use vibe_wire::generated::{capabilities_report::CapabilitiesReport, format_id::FormatId};

const SAMPLE: &str = r#"{
    "protocol": "vibe-capabilities/1",
    "ok": true,
    "version": "1.0.12",
    "commit": "",
    "platform": {"os": "linux", "arch": "x86_64"},
    "commands": [{"path": "vibe install", "flags": [
        {"name": "--plan-only", "value": ""},
        {"name": "--prefer-hosting", "value": "github|gitverse|host:HOST"}
    ]}],
    "formats": [{"id": "cli-capabilities", "epoch": 1}],
    "features": ["project-plan-only"]
}"#;

#[test]
fn capabilities_report_round_trips() {
    let report: CapabilitiesReport = serde_json::from_str(SAMPLE).unwrap();
    assert_eq!(report.platform.os, "linux");
    assert_eq!(report.commands[0].flags[0].name, "--plan-only");
    assert_eq!(report.formats[0].epoch, 1);
    let expected: Value = serde_json::from_str(SAMPLE).unwrap();
    assert_eq!(serde_json::to_value(report).unwrap(), expected);
}

#[test]
fn capabilities_format_is_registered_at_epoch_one() {
    assert_eq!(FormatId::CliCapabilities.id(), "cli-capabilities");
    assert_eq!(FormatId::CliCapabilities.epoch(), 1);
}
