//! The formatter and native fold must agree on the bytes of a Markdown baseline.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-090#BYTE-STABLE-LAW");
mod change_support;
mod common;

use change_support::{ChangeWorld, ID};
use serde_json::Value;
use std::fs;
use vibe_core::layout::current_specs_root;

const TARGET: &str = "spec://org.consumer/demo/common/D#R";
const FILE: &str = "common/D.md";
const CANONICAL: &str = "## Rule {#R kind=req}\n@status:spec/done\n\n\\@status:literal\n\n```text\n@relates:literal\n```\n\n";

fn run(w: &ChangeWorld, args: &[&str], exit: i32) -> Vec<u8> {
    let out = w.vibe(args);
    assert_eq!(out.status.code(), Some(exit), "{args:?}: {out:?}");
    out.stdout
}

fn assert_operation(report: &Value, id: &str, outcome: &str, code: Option<&str>) {
    let rows = report["operations"].as_array().unwrap();
    assert_eq!(rows.len(), 1, "{report}");
    let row = &rows[0];
    assert_eq!(row["id"], id);
    assert_eq!(row["target"], TARGET);
    assert_eq!(row["outcome"], outcome);
    assert_eq!(row.get("code"), Some(&serde_json::json!(code)));
    let diagnostics = report["diagnostics"].as_array().unwrap();
    if let Some(code) = code {
        assert_eq!(diagnostics.len(), 1, "{report}");
        assert_eq!(diagnostics[0]["code"], code);
        assert_eq!(diagnostics[0]["address"], TARGET);
    } else {
        assert!(diagnostics.is_empty(), "{report}");
    }
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-090#BYTE-STABLE-LAW")]
fn specdoc5_fmt_fold_byte_law() {
    let w = ChangeWorld::installed();
    w.new_change();
    let baseline = w.project.path().join(current_specs_root()).join(FILE);
    fs::create_dir_all(baseline.parent().unwrap()).unwrap();
    fs::write(&baseline, CANONICAL).unwrap();
    let doc = vibe_specdoc::from_markdown(CANONICAL).unwrap();
    assert_eq!(
        vibe_specdoc::to_markdown(&doc).as_bytes(),
        CANONICAL.as_bytes()
    );

    let fmt = ["spec", "fmt", "--check", FILE];
    let scaffold = w.snapshot(ID);
    run(&w, &fmt, 0);
    assert_eq!(fs::read(&baseline).unwrap(), CANONICAL.as_bytes());
    assert_eq!(w.snapshot(ID), scaffold);

    let op = run(
        &w,
        &[
            "change", "op", "retext", "--change", ID, "--target", TARGET, "--body", "Revised",
            "--pin", "--json",
        ],
        0,
    );
    let created: Value = serde_json::from_slice(&op).unwrap();
    let id = created["operation"]["id"].as_str().unwrap();
    let change = w.snapshot(ID);
    let unchanged = |expected: &str| {
        assert_eq!(fs::read(&baseline).unwrap(), expected.as_bytes());
        assert_eq!(w.snapshot(ID), change);
    };
    let fold = |expected, outcome, code: Option<&str>, preview| {
        let plan = run(
            &w,
            &["change", "apply", ID, "--plan-only", "--json"],
            i32::from(code.is_some()),
        );
        let plan: Value = serde_json::from_slice(&plan).unwrap();
        assert_eq!(plan["protocol"], "vibe-fold-plan/1");
        assert_operation(&plan, id, outcome, code);
        unchanged(expected);

        let review = run(&w, &["change", "review", ID, "--json"], 0);
        let review: Value = serde_json::from_slice(&review).unwrap();
        assert_eq!(review["writable_preview"], preview);
        assert_operation(&review, id, outcome, code);
        unchanged(expected);
    };
    fold(CANONICAL, "apply", None, "checked-ok");

    // Only the bytes change; keep the original operation and its base pin.
    let extra_lf = format!("{CANONICAL}\n");
    assert_eq!(vibe_specdoc::from_markdown(&extra_lf).unwrap(), doc);
    fs::write(&baseline, &extra_lf).unwrap();
    run(&w, &fmt, 1);
    unchanged(&extra_lf);
    fold(
        &extra_lf,
        "refused",
        Some("fold-would-reformat"),
        "checked-refused",
    );
}
