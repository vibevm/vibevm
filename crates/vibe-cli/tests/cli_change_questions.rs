mod change_support;
mod common;

use change_support::{ADDRESS, ChangeWorld, ID};
use serde_json::Value;
use std::fs;

const TEXT: &str = "Should retries apply to POST?";

fn questions_json(w: &ChangeWorld) -> Value {
    let out = w.vibe(&["--json", "change", "questions", ID]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

fn ask_about(w: &ChangeWorld) {
    let out = w.vibe(&["change", "ask", ID, "--about", ADDRESS, TEXT]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim_end(), "asked q-1");
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-QUESTIONS")]
fn ask_appends_question_and_keeps_prior_bytes() {
    let w = ChangeWorld::installed();
    w.new_change();
    let path = w.change_dir(ID).join("change.toml");
    let before = fs::read(&path).unwrap();
    let refused = w.vibe(&[
        "change",
        "ask",
        ID,
        "--about",
        "spec://org.example/elsewhere/FEAT-004#DELIVERY",
        TEXT,
    ]);
    assert_eq!(refused.status.code(), Some(1));
    assert_eq!(fs::read(&path).unwrap(), before);
    ask_about(&w);
    let after = fs::read(&path).unwrap();
    assert!(after.starts_with(&before));
    let doc = questions_json(&w);
    assert_eq!(doc["change_id"], ID);
    assert_eq!(
        doc["questions"][0],
        serde_json::json!({"id":"q-1", "state":"open", "text":TEXT, "about":ADDRESS, "answer":null})
    );
    let second = w.vibe(&["--json", "change", "ask", ID, "Another question?"]);
    assert!(second.status.success());
    assert_eq!(
        serde_json::from_slice::<Value>(&second.stdout).unwrap(),
        serde_json::json!({"change_id":ID, "question_id":"q-2"})
    );
    assert!(fs::read(&path).unwrap().starts_with(&after));
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-QUESTIONS")]
fn ask_about_upgraded_origin_lists_stale() {
    let w = ChangeWorld::installed();
    w.new_change();
    ask_about(&w);
    w.upgrade();
    let before = w.snapshot(ID);
    let doc = questions_json(&w);
    assert_eq!(doc["questions"][0]["state"], "stale");
    assert_eq!(doc["questions"][0]["text"], TEXT);
    assert_eq!(w.snapshot(ID), before);

    let dir = w.change_dir(ID);
    fs::create_dir(dir.join("refinements")).unwrap();
    fs::write(
        dir.join("refinements/q-1.md"),
        "Retry only idempotent requests.\n",
    )
    .unwrap();
    let path = dir.join("change.toml");
    let mut manifest = fs::read_to_string(&path).unwrap();
    manifest.push_str("\n[[documents]]\nrole='refinement'\npath='refinements/q-1.md'\nnormative=true\ninput=true\n");
    fs::write(path, manifest).unwrap();
    let doc = questions_json(&w);
    assert_eq!(doc["questions"][0]["state"], "answered");
    assert_eq!(doc["questions"][0]["answer"], "refinements/q-1.md");
}
