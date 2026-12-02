//! The closure is a deterministic record, never an input to closing a change.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#CLOSURE-RECORD");

use super::documents_cases::{ADDR, ID, SESSION, load, project};
use super::freshness_cases::REPLACE_15;
use super::*;
use std::{fs, path::PathBuf};
use tempfile::TempDir;

fn close(root: &TempDir) -> CloseReport {
    let selected = vibe_workspace::Workspace::discover_selected(root.path()).unwrap();
    close_change(&selected, ID).unwrap()
}

fn closure_path(root: &TempDir) -> PathBuf {
    root.path()
        .join("vibevm/vibespecs/changes")
        .join(ID)
        .join("closure.toml")
}

fn replace_delta() -> String {
    format!(
        "schema = 1\n\n[[operation]]\nid='op-1'\nclass='replace'\ntarget='{ADDR}#IDLE-TIMEOUT'\nbase='sha256:{}'\npayload='payload/op-1.xml'\n",
        "a".repeat(64)
    )
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#CLOSURE-RECORD")]
fn a_fully_applied_change_is_closed() {
    let delta = format!(
        "{}\n[[operation]]\nid='op-2'\nclass='remove'\ntarget='{ADDR}#GONE'\n",
        replace_delta()
    );
    let root = project(
        &delta,
        &[("op-1.xml", REPLACE_15)],
        &SESSION.replace("30 minutes", "15 minutes"),
    );
    let (model, docs) = load(&root);
    let digest = vibe_specdoc::unit_digest(docs.section(&format!("{ADDR}#IDLE-TIMEOUT")).unwrap());
    let expected = format!(
        "schema = 1\nchange = \"{ID}\"\ndelta_identity = \"{}\"\n\n[[operation]]\nid = \"op-1\"\ntarget = \"{ADDR}#IDLE-TIMEOUT\"\nbase = \"sha256:{}\"\nresult = \"{digest}\"\n\n[[operation]]\nid = \"op-2\"\ntarget = \"{ADDR}#GONE\"\n",
        model.delta_identity,
        "a".repeat(64)
    );
    let path = closure_path(&root);
    fs::write(&path, "stale derived output").unwrap();
    for _ in 0..2 {
        let report = close(&root);
        assert_eq!(report.outcome, CloseOutcome::Closed);
        assert_eq!(
            report.path,
            Some(format!("vibevm/vibespecs/changes/{ID}/closure.toml"))
        );
        assert!(report.diagnostics.is_empty());
        assert_eq!(fs::read(&path).unwrap(), expected.as_bytes());
    }
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#CLOSURE-REPORT")]
fn an_unapplied_change_is_refused_and_writes_nothing() {
    let root = project(&replace_delta(), &[("op-1.xml", REPLACE_15)], SESSION);
    let report = close(&root);
    assert_eq!(report.outcome, CloseOutcome::Refused);
    assert_eq!(report.path, None);
    let [diag] = report.diagnostics.as_slice() else {
        panic!("expected one unapplied operation")
    };
    assert_eq!(diag.code, "not-applied");
    assert_eq!(diag.address, Some(format!("{ADDR}#IDLE-TIMEOUT")));
    assert_eq!(
        diag.file.as_deref(),
        Some("vibevm/vibespecs/common/SESSION.xml")
    );
    assert_eq!(diag.severity, vibe_dialect::Severity::Error);
    assert_eq!(diag.fix.as_deref(), Some("run vibe change apply first"));
    let json = serde_json::to_value(&report).unwrap();
    assert_eq!(json["protocol"], "vibe-change-close/1");
    assert_eq!(json["outcome"], "refused");
    let path = closure_path(&root);
    assert!(!path.exists());
    fs::write(&path, "previous record").unwrap();
    assert_eq!(close(&root), report);
    assert_eq!(fs::read_to_string(path).unwrap(), "previous record");
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#CLOSURE-RECORD")]
fn a_change_without_operations_is_closed() {
    let root = project("schema = 1\n", &[], SESSION);
    let (model, _) = load(&root);
    assert_eq!(close(&root).outcome, CloseOutcome::Closed);
    assert_eq!(
        fs::read_to_string(closure_path(&root)).unwrap(),
        format!(
            "schema = 1\nchange = \"{ID}\"\ndelta_identity = \"{}\"\n",
            model.delta_identity
        )
    );
}
