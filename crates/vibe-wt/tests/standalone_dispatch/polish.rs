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

#[test]
fn offline_does_not_attempt_remote_default_branch_discovery() {
    let r = Repo::new();
    git(
        &r.root,
        &["remote", "add", "origin", "missing-local-repository"],
    );
    r.json(&["--offline", "list"]);
    let log = fs::read_to_string(r.root.join(".git/vwt/logs/commands.jsonl")).unwrap();
    assert!(log.contains("symbolic-ref"));
    assert!(!log.contains("ls-remote"));
}

#[test]
fn switch_create_renders_jinja_path_or_reports_missing_feature() {
    let r = Repo::new();
    fs::write(
        r.root.join(".vwt.toml"),
        "worktree_path_template = '../{{ branch | slug }}-{{ slot }}'\n",
    )
    .unwrap();
    let o = r.out(&["switch", "-c", "feat/test", "--no-init", "--no-cd"]);
    if cfg!(feature = "jinja") {
        ok(o);
        assert!(
            fs::read_dir(r.dir.path())
                .unwrap()
                .flatten()
                .any(|e| e.file_name().to_string_lossy().starts_with("feat-test-"))
        );
    } else {
        assert!(!o.status.success());
        assert!(String::from_utf8_lossy(&o.stderr).contains("unavailable"));
    }
}
