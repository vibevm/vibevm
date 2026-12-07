//! Operation freshness in the read-only `vibe change check` command.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-CHECK-SHOWS-FRESHNESS");

mod overlay_support;
use overlay_support::*;
use std::{fs, path::PathBuf};

const LOCAL: &str = "local-demo";

fn local_scaffold() -> (Overlay, PathBuf) {
    let o = Overlay::new("schema = 1", &[]);
    let out = o.vibe(&["change", "new", "--title", "Local", "--id", LOCAL]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let dir = o.change_dir().with_file_name(LOCAL);
    fs::write(dir.join("intent.md"), "Document the intended behavior.").unwrap();
    fs::write(dir.join("acceptance.md"), "Verify the observed behavior.").unwrap();
    (o, dir)
}

fn check_row(o: &Overlay, id: &str, passed: bool, local: bool) -> serde_json::Value {
    let out = o.vibe(&["--json", "change", "check", id]);
    assert_eq!(
        out.status.code(),
        Some(i32::from(!passed)),
        "{} {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["passed"], passed);
    let row = &report["changes"][0];
    assert_eq!(row["id"], id);
    assert_eq!(row["passed"], passed);
    assert_eq!(
        row.get("origin_freshness"),
        local.then_some(&serde_json::json!("none"))
    );
    row.clone()
}

fn has_problem(row: &serde_json::Value, text: &str) {
    assert!(
        row["problems"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p.as_str().unwrap().contains(text)),
        "{row}"
    );
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-ORIGIN-CAPTURE")]
fn foundation_local_check_declaration_survives_later_read_refusals() {
    let (o, dir) = local_scaffold();
    check_row(&o, ID, true, false);
    fs::write(o.root.path().join("vibe.lock"), "not toml").unwrap();
    check_row(&o, LOCAL, true, true);

    let delta = dir.join("delta.toml");
    fs::write(&delta, "not toml").unwrap();
    has_problem(&check_row(&o, LOCAL, false, true), "DELTA-READ-REFUSALS");
    fs::remove_file(delta).unwrap();
    fs::remove_file(dir.join("intent.md")).unwrap();
    has_problem(&check_row(&o, LOCAL, false, true), "intent.md");
    fs::write(dir.join("change.toml"), "not toml").unwrap();
    has_problem(&check_row(&o, LOCAL, false, false), "declaration refused");
}

fn operation(class: &str, target: &str, fields: &str) -> String {
    format!(
        "schema = 1\n[[operation]]\nid='op-one'\nclass='{class}'\ntarget='{target}'\n{fields}\n"
    )
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-ORIGIN-CAPTURE")]
fn foundation_local_check_operations_and_payload() {
    let (o, dir) = local_scaffold();
    let delta = dir.join("delta.toml");
    let payload = dir.join("payload/unit.xml");
    fs::create_dir_all(payload.parent().unwrap()).unwrap();
    fs::write(&payload, REMEMBER_ME).unwrap();
    let target = format!("{ADDR}#REMEMBER-ME");
    let payload_field = "payload='payload/unit.xml'";
    for (class, fields) in [
        ("replace", payload_field),
        ("rename", "to_key='NEW'"),
        ("move", &format!("parent='{ADDR}'")),
        ("retext", payload_field),
    ] {
        fs::write(&delta, operation(class, &target, fields)).unwrap();
        let row = check_row(&o, LOCAL, false, true);
        assert_eq!(row["freshness"], "unknown");
        has_problem(&row, &target);
    }
    fs::remove_file(&payload).unwrap();
    has_problem(
        &check_row(&o, LOCAL, false, true),
        "payload file is missing",
    );
    fs::write(&payload, REMEMBER_ME.replace("REMEMBER-ME", "LOGOUT")).unwrap();
    let pin = format!("base='sha256:{}'", "a".repeat(64));
    fs::write(
        &delta,
        operation(
            "retext",
            &format!("{ADDR}#LOGOUT"),
            &format!("{payload_field}\n{pin}"),
        ),
    )
    .unwrap();
    assert_eq!(check_row(&o, LOCAL, false, true)["freshness"], "stale");
    for (class, fields) in [("remove", pin.as_str()), ("rename", "to_key='LOGOUT'")] {
        fs::write(&delta, operation(class, &target, fields)).unwrap();
        let row = check_row(&o, LOCAL, true, true);
        assert_eq!(row["operations"][0]["already_applied"], true);
    }
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-ORIGIN-CAPTURE")]
fn foundation_local_check_destination_parent() {
    let (o, dir) = local_scaffold();
    fs::create_dir_all(dir.join("payload")).unwrap();
    fs::write(dir.join("payload/unit.xml"), REMEMBER_ME).unwrap();
    let absent = format!("{ADDR}-ABSENT");
    for (class, key, extra) in [
        ("add", "REMEMBER-ME", "payload='payload/unit.xml'"),
        ("move", "LOGOUT", ""),
    ] {
        for (doc, fragment, passed) in [
            (ADDR, "#GONE", false),
            (absent.as_str(), "", false),
            (ADDR, "#IDLE-TIMEOUT", true),
            (ADDR, "", true),
        ] {
            let parent = format!("{doc}{fragment}");
            fs::write(
                dir.join("delta.toml"),
                operation(
                    class,
                    &format!("{doc}#{key}"),
                    &format!("parent='{parent}'\n{extra}"),
                ),
            )
            .unwrap();
            let row = check_row(&o, LOCAL, passed, true);
            if !passed {
                has_problem(&row, &format!("parent {parent} is missing"));
            }
        }
    }
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-CHECK-SHOWS-FRESHNESS"
)]
fn check_prints_operation_freshness_and_exits_one_when_stale() {
    let delta = format!(
        "schema = 1\n\n[[operation]]\nid = \"op-1\"\nclass = \"remove\"\ntarget = \"{ADDR}#LEGACY-GRACE\"\nbase = \"sha256:{}\"\n",
        "a".repeat(64)
    );
    let o = Overlay::new(&delta, &[]);
    let before = o.snapshot();
    let out = o.vibe(&["change", "check", ID]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        format!(
            "{ID} failed\n  freshness is stale\n  op op-1 remove {ADDR}#LEGACY-GRACE stale\n0 passed, 1 failed\n"
        )
    );
    assert_eq!(o.snapshot(), before);
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-CHECK-SHOWS-FRESHNESS"
)]
fn check_marks_already_applied_and_passes_when_unknown() {
    let delta = format!(
        "schema = 1\n\n[[operation]]\nid = \"op-1\"\nclass = \"remove\"\ntarget = \"{ADDR}#GONE\"\n\n[[operation]]\nid = \"op-2\"\nclass = \"rename\"\ntarget = \"{ADDR}#LOGOUT\"\nto_key = \"EXPLICIT-LOGOUT\"\n"
    );
    let o = Overlay::new(&delta, &[]);
    let before = o.snapshot();
    let text = o.vibe(&["change", "check", ID]);
    assert!(
        text.status.success(),
        "{}",
        String::from_utf8_lossy(&text.stderr)
    );
    assert_eq!(
        String::from_utf8(text.stdout).unwrap(),
        format!(
            "{ID} passed\n  op op-1 remove {ADDR}#GONE unknown already-applied\n  op op-2 rename {ADDR}#LOGOUT unknown\n1 passed, 0 failed\n"
        )
    );
    let json = o.vibe(&["--json", "change", "check", ID]);
    assert!(
        json.status.success(),
        "{}",
        String::from_utf8_lossy(&json.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(report["changes"][0]["freshness"], "unknown");
    assert_eq!(
        report["changes"][0]["operations"][0]["already_applied"],
        true
    );
    assert_eq!(o.snapshot(), before);
}
