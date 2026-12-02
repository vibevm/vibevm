//! End-to-end coverage of native change closure.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#CLOSURE-RECORD");
mod overlay_support;
use overlay_support::*;
use vibe_core::manifest::change::ClosureRecord;

fn replace_delta(base: &str) -> String {
    format!(
        "schema = 1\n\n[[operation]]\nid = \"op-1\"\nclass = \"replace\"\ntarget = \"{ADDR}#IDLE-TIMEOUT\"\nbase = \"{base}\"\npayload = \"payload/op-1.xml\"\n"
    )
}

fn session_digest(id: &str) -> String {
    let doc = vibe_specdoc::from_xml(SESSION).unwrap();
    let mut pending: Vec<_> = doc.sections.iter().collect();
    while let Some(section) = pending.pop() {
        if section.id.as_deref() == Some(id) {
            return vibe_specdoc::unit_digest(section);
        }
        pending.extend(&section.sections);
    }
    panic!("missing fixture section {id}");
}

fn run(o: &Overlay, args: &[&str], code: i32) -> String {
    let out = o.vibe(args);
    assert_eq!(
        out.status.code(),
        Some(code),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

fn close_json(o: &Overlay, code: i32) -> serde_json::Value {
    let text = run(o, &["--json", "change", "close", ID], code);
    let report: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(report.as_object().unwrap().len(), 5);
    assert_eq!(report["protocol"], "vibe-change-close/1");
    assert_eq!(report["change"], ID);
    report
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#CLOSURE-RECORD")]
fn close_refuses_before_the_fold_and_records_after_it() {
    let base = session_digest("IDLE-TIMEOUT");
    let o = Overlay::new(&replace_delta(&base), &[("op-1.xml", REPLACE_15)]);
    let path = o.change_dir().join("closure.toml");
    let before = o.snapshot();
    let refused = close_json(&o, 1);
    assert_eq!(refused["outcome"], "refused");
    assert_eq!(refused.get("path"), Some(&serde_json::Value::Null));
    assert_eq!(refused["diagnostics"][0]["code"], "not-applied");
    assert_eq!(
        run(&o, &["change", "close", ID], 1),
        format!("change {ID}: refused\n  not-applied {ADDR}#IDLE-TIMEOUT\n")
    );
    assert!(!path.exists());
    assert_eq!(o.snapshot(), before);
    run(&o, &["change", "apply", ID], 0);
    let closed = close_json(&o, 0);
    assert_eq!(closed["outcome"], "closed");
    let relative = format!("vibevm/vibespecs/changes/{ID}/closure.toml");
    assert_eq!(closed["path"], relative);
    let text = o.read(&path);
    let record = ClosureRecord::parse_str(&text).unwrap();
    assert_eq!(record.change, ID);
    assert_eq!(record.operations.len(), 1);
    let op = &record.operations[0];
    assert_eq!(op.id, "op-1");
    assert_eq!(op.base.as_ref(), Some(&base));
    assert_eq!(op.result.as_ref(), Some(&o.digest("IDLE-TIMEOUT")));
    assert_eq!(
        run(&o, &["change", "close", ID], 0),
        format!("change {ID}: closed\n  wrote {relative}\n")
    );
    assert_eq!(o.read(&path), text);
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-MANIFEST-UNTOUCHED"
)]
fn commands_keep_change_toml_and_only_pin_writes_pins() {
    let delta = format!(
        "schema = 1\n\n[[operation]]\nid = \"op-1\"\nclass = \"replace\"\ntarget = \"{ADDR}#IDLE-TIMEOUT\"\npayload = \"payload/op-1.xml\"\n"
    );
    let o = Overlay::new(&delta, &[("op-1.xml", REPLACE_15)]);
    let manifest = o.change_dir().join("change.toml");
    let path = o.change_dir().join("delta.toml");
    let original = o.read(&manifest);
    for (args, code) in [
        (&["change", "check", ID][..], 0),
        (&["change", "apply", ID, "--plan-only"][..], 1),
        (&["change", "apply", ID][..], 1),
    ] {
        run(&o, args, code);
        assert_eq!(o.read(&manifest), original);
        assert_eq!(o.read(&path), delta);
    }
    run(&o, &["change", "pin", ID], 0);
    assert_eq!(o.read(&manifest), original);
    let pinned = o.read(&path);
    let expected_base = format!("base = \"{}\"", o.digest("IDLE-TIMEOUT"));
    assert!(pinned.lines().any(|line| line == expected_base));
    for verb in ["apply", "close"] {
        run(&o, &["change", verb, ID], 0);
        assert_eq!(o.read(&manifest), original);
        assert_eq!(o.read(&path), pinned);
    }
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#CLOSURE-REPORT")]
fn close_without_an_id_is_a_usage_error() {
    let o = Overlay::new("schema = 1\n", &[]);
    run(&o, &["change", "close"], 2);
    assert_eq!(close_json(&o, 0)["outcome"], "closed");
}
