#![deny(unsafe_code)]
use std::{fs, path::Path, process::Command};
use vibe_wt::{RemoveOptions, RepoContext, WtEnv, run_remove};

fn git(path: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(path)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().into()
}

#[test]
fn empty_and_reverted_commits_require_force_delete() {
    for reverted in [false, true] {
        for force_delete in [false, true] {
            let temp = tempfile::tempdir().unwrap();
            let repo = temp.path().join("repo");
            let wt = temp.path().join("topic");
            fs::create_dir(&repo).unwrap();
            git(&repo, &["init", "-q", "-b", "main"]);
            git(&repo, &["config", "user.name", "Tester"]);
            git(&repo, &["config", "user.email", "test@example.invalid"]);
            git(&repo, &["commit", "--allow-empty", "-qm", "initial"]);
            git(
                &repo,
                &["worktree", "add", "-b", "topic", wt.to_str().unwrap()],
            );
            if reverted {
                fs::write(wt.join("change"), "work").unwrap();
                git(&wt, &["add", "change"]);
                git(&wt, &["commit", "-qm", "change"]);
                git(&wt, &["revert", "--no-edit", "HEAD"]);
            } else {
                git(&wt, &["commit", "--allow-empty", "-qm", "empty"]);
            }
            let tip = git(&wt, &["rev-parse", "HEAD"]);
            let opts = RemoveOptions {
                target: Some("topic".into()),
                force_delete,
                foreground: true,
                ..Default::default()
            };
            let preview =
                vibe_wt::ops_dry_run::preview_remove(&repo, &WtEnv::empty(), &opts, None).unwrap();
            assert_eq!(preview.would_delete_branch, force_delete);
            let report = run_remove(&repo, &WtEnv::empty(), &opts).unwrap();
            assert_eq!(report.branch_deleted, force_delete);
            assert_eq!(report.unmerged_branch.is_some(), !force_delete);
            if force_delete {
                assert_eq!(
                    git(&repo, &["rev-parse", report.backup_ref.as_ref().unwrap()]),
                    tip
                );
            } else {
                assert_eq!(git(&repo, &["rev-parse", "refs/heads/topic"]), tip);
                for dry_run in [false, true] {
                    let prune = vibe_wt::run_prune_branches(
                        &repo,
                        &WtEnv::empty(),
                        &vibe_wt::PruneBranchesOptions {
                            dry_run,
                            min_age_secs: 0,
                        },
                    )
                    .unwrap();
                    assert!(!prune.pruned.iter().any(|b| b.branch == "topic"));
                    assert_eq!(git(&repo, &["rev-parse", "refs/heads/topic"]), tip);
                }
                assert!(
                    vibe_wt::run_branch_delete(&repo, &WtEnv::empty(), "topic", false, false)
                        .is_err()
                );
                vibe_wt::run_branch_delete(&repo, &WtEnv::empty(), "topic", true, false).unwrap();
            }
        }
    }
}

#[test]
fn symbolic_tag_head_is_detached_in_inventory() {
    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path();
    git(repo, &["init", "-q", "-b", "main"]);
    git(repo, &["config", "user.name", "Tester"]);
    git(repo, &["config", "user.email", "test@example.invalid"]);
    git(repo, &["commit", "--allow-empty", "-qm", "initial"]);
    git(repo, &["tag", "v1"]);
    git(repo, &["symbolic-ref", "HEAD", "refs/tags/v1"]);
    let rows = RepoContext::discover(repo)
        .unwrap()
        .list_worktrees()
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].branch, None);
    assert!(rows[0].is_detached);
}

#[test]
fn cleanup_requires_integration_of_net_changes() {
    for merged in [true, false] {
        let temp = tempfile::tempdir().unwrap();
        let repo = temp.path().join("repo");
        let wt = temp.path().join("topic");
        fs::create_dir(&repo).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["config", "user.name", "Tester"]);
        git(&repo, &["config", "user.email", "test@example.invalid"]);
        git(&repo, &["commit", "--allow-empty", "-qm", "initial"]);
        git(
            &repo,
            &["worktree", "add", "-b", "topic", wt.to_str().unwrap()],
        );

        for change in ["one", "two"] {
            fs::write(wt.join("change"), change).unwrap();
            git(&wt, &["add", "change"]);
            git(&wt, &["commit", "-qm", change]);
        }
        if merged {
            git(&repo, &["merge", "--squash", "topic"]);
            git(&repo, &["commit", "-qm", "squashed"]);
        }
        let opts = RemoveOptions {
            target: Some("topic".into()),
            foreground: true,
            ..Default::default()
        };
        assert_eq!(
            vibe_wt::ops_dry_run::preview_remove(&repo, &WtEnv::empty(), &opts, None)
                .unwrap()
                .would_delete_branch,
            merged
        );
        let result = run_remove(&repo, &WtEnv::empty(), &opts).unwrap();
        assert_eq!(result.branch_deleted, merged);
        assert_eq!(result.unmerged_branch.is_some(), !merged);
        assert_eq!(
            git(&repo, &["branch", "--list", "topic"]).is_empty(),
            merged
        );
    }
}
