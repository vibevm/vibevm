//! Native and dialect change list, show, and check reports.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#DIALECT-CHANGE-REPORT");
use super::dialect_change_cases::{DOC, REMEMBER, SESSION, SHORTEN, pins, project, read, write};
use super::*;

const NATIVE: &str = "chg-0123456789abcdef0123456789abcdef";

fn selected(root: &tempfile::TempDir) -> vibe_workspace::SelectedWorkspace {
    vibe_workspace::Workspace::discover_selected(root.path()).unwrap()
}

fn fixture() -> tempfile::TempDir {
    let root = project(&[
        ("broken/specs/spec.md", "## ADDED Requirements\n"),
        ("remember-me/specs/session/spec.md", REMEMBER),
        ("shorten-idle-timeout/specs/session/spec.md", SHORTEN),
    ]);
    let native =
        vibe_core::layout::current_specs_root().join(format!("changes/{NATIVE}/change.toml"));
    write(
        root.path(),
        &vibe_core::machine_json_path(&native),
        "not toml\n",
    );
    root
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-081#HOST-QUERIES-READ-SOURCES"
)]
fn list_names_dialect_changes_after_native_ones() {
    let root = fixture();
    let list = list_changes(&selected(&root)).unwrap();
    let rows: Vec<_> = list
        .changes
        .iter()
        .map(|r| (r.id.as_str(), r.valid, r.mount.as_deref()))
        .collect();
    assert_eq!(
        rows,
        [
            (NATIVE, false, None),
            ("broken", false, Some("openspec")),
            ("remember-me", true, Some("openspec")),
            ("shorten-idle-timeout", true, Some("openspec")),
            ("007-remember-me", true, Some("speckit"))
        ]
    );
    assert!(list.changes.iter().all(|r| r.title.is_none()));
    let json = serde_json::to_value(list).unwrap();
    assert_eq!(
        json["changes"][2],
        serde_json::json!({"id":"remember-me","title":null,"valid":true,"mount":"openspec"})
    );
    assert!(json["changes"][0].get("mount").is_none());
    assert_eq!(read(&root).native, [NATIVE]);
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-MODEL")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#DIALECT-CHANGE-REPORT")]
fn show_resolves_native_dialect_and_qualified_ids() {
    let root = fixture();
    let sel = selected(&root);
    let ShownChange::Dialect(report) = show_change(&sel, "remember-me").unwrap() else {
        panic!("expected a dialect report")
    };
    assert_eq!(
        serde_json::to_string(&report).unwrap(),
        r#"{"protocol":"vibe-dialect-change-report/1","id":"remember-me","dialect":"openspec","edition":"2.2","mount":"openspec","directory":"openspec/changes/remember-me","operations":[{"id":"op-add-a141df1ee0b8","class":"add","target":"spec://org.acme/auth/openspec/session#Remember_me","parent":"spec://org.acme/auth/openspec/session#Requirements","base":null}],"diagnostics":[]}"#
    );
    assert!(
        matches!(show_change(&sel,"speckit:007-remember-me"), Ok(ShownChange::Dialect(r)) if r.mount == "speckit" && r.operations.is_empty())
    );
    for id in [NATIVE.to_owned(), format!("native:{NATIVE}")] {
        assert!(matches!(show_change(&sel, &id), Err(ModelError::Saved(_))));
    }
    assert!(show_change(&sel,"openspec:nope").unwrap_err().to_string().starts_with("violates REQ spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-MODEL: no change `openspec:nope` in this project"));
    write(root.path(), "specs/remember-me/spec.md", "# Remember me\n");
    let err = show_change(&sel, "remember-me").unwrap_err();
    assert!(matches!(err, ModelError::AmbiguousChange { .. }));
    assert!(err.to_string().contains("change `remember-me` is ambiguous: openspec, speckit; write `native:remember-me` or `<mount>:remember-me`"));
    assert!(
        matches!(show_change(&sel,"openspec:remember-me"), Ok(ShownChange::Dialect(r)) if r.mount == "openspec")
    );
    write(
        root.path(),
        &vibe_core::machine_json_path(
            &vibe_core::layout::current_specs_root().join("changes/remember-me/change.toml"),
        ),
        "not toml\n",
    );
    assert!(
        show_change(&sel, "remember-me")
            .unwrap_err()
            .to_string()
            .contains("change `remember-me` is ambiguous: native, openspec, speckit;")
    );
    assert!(matches!(
        show_change(&sel, "native:remember-me"),
        Err(ModelError::Saved(_))
    ));
}

#[test]
#[specmark::spec(
    verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-CHECK-SHOWS-FRESHNESS"
)]
fn check_reports_dialect_freshness_and_diagnostics() {
    let root = project(&[
        ("broken/specs/spec.md", "## ADDED Requirements\n"),
        ("remember-me/specs/session/spec.md", REMEMBER),
        ("shorten-idle-timeout/specs/session/spec.md", SHORTEN),
    ]);
    let digest = vibe_specdoc::unit_digest(
        read(&root)
            .documents
            .live_unit(&format!("{DOC}#Idle_timeout"))
            .unwrap(),
    );
    write(
        root.path(),
        "openspec/changes/shorten-idle-timeout/vibe-change.toml",
        &pins(&digest),
    );
    let sel = selected(&root);
    let check = check_changes(&sel, &[]).unwrap();
    let rows: Vec<_> = check
        .changes
        .iter()
        .map(|r| {
            (
                r.id.as_str(),
                r.mount.as_deref(),
                r.passed,
                r.freshness,
                r.problems.len(),
                r.diagnostics.len(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            ("broken", Some("openspec"), false, None, 0, 1),
            (
                "remember-me",
                Some("openspec"),
                true,
                Some(Freshness::Unknown),
                0,
                0
            ),
            (
                "shorten-idle-timeout",
                Some("openspec"),
                true,
                Some(Freshness::Fresh),
                0,
                0
            ),
            ("007-remember-me", Some("speckit"), true, None, 0, 0)
        ]
    );
    assert!(!check.passed);
    let json = serde_json::to_value(check).unwrap();
    assert_eq!(
        json["changes"][0]["diagnostics"][0]["file"],
        "openspec/changes/broken/specs/spec.md"
    );
    assert_eq!(json["changes"][1]["mount"], "openspec");
    assert!(json["changes"][1].get("diagnostics").is_none());
    write(
        root.path(),
        "openspec/specs/session/spec.md",
        &SESSION.replace("after 15 minutes", "after 20 minutes"),
    );
    let check = check_changes(&sel, &["openspec:shorten-idle-timeout".into()]).unwrap();
    let [stale] = check.changes.as_slice() else {
        panic!("expected one row")
    };
    assert_eq!(stale.id, "shorten-idle-timeout");
    assert!(!stale.passed);
    assert_eq!(stale.freshness, Some(Freshness::Stale));
    assert_eq!(stale.problems, ["freshness is stale"]);
    let check = check_changes(&sel, &["nope:x".into(), "remember-me".into()]).unwrap();
    let [missing, ok] = check.changes.as_slice() else {
        panic!("expected two rows")
    };
    assert_eq!(missing.id, "nope:x");
    assert!(!missing.passed);
    assert_eq!(missing.mount, None);
    let [problem] = missing.problems.as_slice() else {
        panic!("expected one problem")
    };
    assert!(problem.starts_with("violates REQ spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-MODEL: no change `nope:x` in this project"));
    assert_eq!(ok.id, "remember-me");
    assert!(ok.passed);
}
