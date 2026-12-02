//! Acceptance trial 7: an OpenSpec `### Notes` heading adds text to the
//! preceding requirement and produces a warning, not another unit.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#NON-REQUIREMENT-HEADING");

mod polyglot_support;

use polyglot_support::*;
use serde_json::json;

const AUTH: &str = "spec://org.acme/auth/openspec/session#";

fn trial() -> Trial {
    let trial = Trial::start();
    let spec = format!("{SESSION}\n### Notes\n\nSessions are stored in memory only.\n");
    trial.project(
        "auth",
        &dialect_row("project", "openspec", "openspec", "2.2", "openspec"),
        &[],
        &[("openspec/specs/session/spec.md", spec.as_str())],
    );
    trial
}

fn stray_heading() -> serde_json::Value {
    json!({
        "severity": "warning",
        "code": "unsupported-construct",
        "message": "`### Notes` is not a requirement header, so it adds no requirement; it and the lines after it are kept as text",
        "file": "openspec/specs/session/spec.md",
        "start_line": 23,
        "end_line": 25,
        "address": null,
        "fix": null
    })
}

fn origin(start: u32, end: u32) -> serde_json::Value {
    json!({"dialect": "openspec", "edition": "2.2", "file": "openspec/specs/session/spec.md", "start_line": start, "end_line": end})
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#NON-REQUIREMENT-HEADING"
)]
fn a_stray_heading_is_reported_and_adds_no_unit() {
    let trial = trial();
    let requirement = format!("{AUTH}Idle_timeout");
    let source = json!({"kind": "host", "package": "org.acme/auth"});
    assert_eq!(
        trial.units(&[]),
        vec![
            json!({"address": requirement, "kind": "req", "key": "Idle timeout", "label": null, "parent": null, "space": "baseline", "source": source, "origin": origin(9, 25)}),
            json!({"address": format!("{AUTH}Idle_timeout-s-Active_session_is_kept"), "kind": "scenario", "key": "Active session is kept", "label": null, "parent": requirement, "space": "baseline", "source": source, "origin": origin(13, 16)}),
            json!({"address": format!("{AUTH}Idle_timeout-s-Session_ends_when_idle"), "kind": "scenario", "key": "Session ends when idle", "label": null, "parent": requirement, "space": "baseline", "source": source, "origin": origin(18, 21)}),
        ]
    );
    assert_eq!(trial.units(&["--kind", "req"]).len(), 1);
    assert_eq!(
        trial.json(&["units"])["diagnostics"],
        json!([stray_heading()])
    );
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-REPORT-ROOT-MEMBERS"
)]
fn requirements_and_dialect_check_agree() {
    let trial = trial();
    let requirements = trial.json(&["requirements"]);
    let rows = requirements["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["address"], format!("{AUTH}Idle_timeout"));
    let output = trial.run(&["--json", "dialect", "check"]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["diagnostics"], json!([stray_heading()]));
}
