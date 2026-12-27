#![deny(unsafe_code)]
//! Real Git fixtures for branch ownership and launch-tip checks.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-AGENT");
use crate::*;
use std::{path::Path, process::Command};

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .current_dir(dir)
        .args([
            "-c",
            "user.name=Tester",
            "-c",
            "user.email=test@example.invalid",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-b", "main", "repo"]);
    git(
        &dir.path().join("repo"),
        &["commit", "--allow-empty", "-m", "initial"],
    );
    dir
}

#[test]
fn uwt_switch_tracks_branch_created_separately_and_enforces_require_new_branch() {
    let dir = fixture();
    let root = dir.path().join("repo");
    let env = WtEnv::empty();
    let mut opts = SwitchOptions {
        target: "topic".into(),
        path: Some(dir.path().join("fresh")),
        require_new_branch: true,
        no_init: true,
        ..Default::default()
    };
    let report = run_switch(&root, &env, &opts).unwrap();
    assert!(report.created && report.branch_created);
    git(&root, &["branch", "borrowed"]);
    opts.target = "borrowed".into();
    opts.path = Some(dir.path().join("never-created").join("borrowed"));
    opts.clobber = true;
    assert!(
        run_switch(&root, &env, &opts)
            .unwrap_err()
            .to_string()
            .contains("already exists")
    );
    assert!(!dir.path().join("never-created").exists());
    opts.require_new_branch = false;
    opts.create = true;
    let report = run_switch(&root, &env, &opts).unwrap();
    assert!(report.created && !report.branch_created);
    opts.create = false;
    let report = run_switch(&root, &env, &opts).unwrap();
    assert!(!report.created && !report.branch_created);
}

#[test]
fn uwt_pinned_oid_integration_checks_ancestor_without_staging() {
    let dir = fixture();
    let root = dir.path().join("repo");
    let repo = RepoContext::discover(&root).unwrap();
    let launch = branch_oid(&repo, "main").unwrap();
    git(&root, &["switch", "-c", "topic"]);
    assert!(is_branch_integrated_into_oid(&repo, "topic", &launch).unwrap());
    git(&root, &["commit", "--allow-empty", "-m", "later"]);
    git(&root, &["branch", "-f", "main", "topic"]);
    assert!(is_branch_integrated_into(&repo, "topic", "main").unwrap());
    assert!(!is_branch_integrated_into_oid(&repo, "topic", &launch).unwrap());
    assert!(is_branch_integrated_into_oid(&repo, "absent", &launch).is_err());
    assert!(is_branch_integrated_into_oid(&repo, "topic", "main").is_err());
    assert!(allocate_unique_petname(&repo, &repo.list_worktrees().unwrap(), 1).is_ok());
    assert!(allocate_unique_petname(&repo, &[], 0).is_err());
    assert_eq!(
        repo.git_checked(&root, &["status", "--porcelain"]).unwrap(),
        ""
    );
}

#[test]
fn switch_reports_destination_trust_without_granting_it() {
    let dir = fixture();
    let home = dir.path().canonicalize().unwrap();
    let root = home.join("repo");
    git(&root, &["worktree", "add", "-b", "topic", "../topic"]);
    let dest = home.join("topic/.vibe");
    std::fs::create_dir(&dest).unwrap();
    let mut env = WtEnv::empty();
    env.vibe_settings = Some(home.clone());
    let opts = SwitchOptions {
        target: "topic".into(),
        ..Default::default()
    };
    for (global, host, local, expected) in [
        ("ask", "pre-trust", "pre-trust", true),
        ("ask", "pre-trust", "agent-asks", false),
        ("ask", "agent-asks", "pre-trust", false),
        ("do-not-touch", "pre-trust", "pre-trust", false),
    ] {
        std::fs::write(
            home.join("settings.toml"),
            format!(
                "agents.workspace_trust={global:?}\nagents.repo.agent_workspace_trust={host:?}"
            ),
        )
        .unwrap();
        std::fs::write(
            dest.join("settings.local.toml"),
            format!("agents.repo.agent_workspace_trust={local:?}"),
        )
        .unwrap();
        let report = run_switch(&root, &env, &opts).unwrap();
        assert_eq!(report.request_trust, expected, "{global}/{host}/{local}");
        assert!(
            serde_json::to_value(report)
                .unwrap()
                .get("request_trust")
                .is_none()
        );
    }
}
