use super::*;

#[test]
fn approvals_report_both_execution_dialects_for_one_project() {
    let r = Repo::new();
    let template = "echo {{ branch }}";
    for args in [
        vec!["approvals", "add", template],
        vec!["approvals", "list"],
    ] {
        let report = r.json(&args);
        let projects = report["projects"].as_object().unwrap();
        assert_eq!(projects.len(), 1);
        assert_eq!(projects.values().next().unwrap()[0], template);
    }
    r.json(&["approvals", "clear"]);
    assert!(
        r.json(&["approvals", "list", "--all"])["projects"]
            .as_object()
            .unwrap()
            .is_empty()
    );
}
