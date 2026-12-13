use std::{path::Path, process::Command};
use vibe_wt::{
    WtEnv,
    ops_dry_run::preview_remove,
    ops_remove::{RemovalControls, RemoveOptions},
};

fn git(root: &Path, args: &[&str]) {
    let out = Command::new("git")
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    git(root, &["init", "-b", "main"]);
    git(root, &["config", "user.name", "Fixture"]);
    git(root, &["config", "user.email", "fixture@example.invalid"]);
    git(root, &["commit", "--allow-empty", "-m", "initial"]);
    git(root, &["worktree", "add", "-b", "topic", "topic"]);
    dir
}

#[test]
fn kill_holders_refuses_generic_yes_in_non_interactive_preview_and_live() {
    let dir = fixture();
    let root = dir.path();
    let env = WtEnv::empty();
    let opts = RemoveOptions {
        target: Some("topic".into()),
        yes: true,
        is_tty: false,
        ..Default::default()
    };
    preview_remove(root, &env, &opts, Some(RemovalControls::default()))
        .expect("fixture prerequisite: clean no-holder inspection must be complete and clear");
    let controls = Some(RemovalControls {
        kill_holders: true,
        ..Default::default()
    });
    let res = preview_remove(root, &env, &opts, controls);
    let err = res
        .expect_err("generic --yes must not satisfy --kill-holders")
        .to_string();
    assert!(
        err.contains("--confirm-kill"),
        "expected --confirm-kill error, got: {err}"
    );
    let live = || vibe_wt::ops_remove::run_remove_observed(root, &env, &opts, controls, None);
    assert!(live().unwrap_err().to_string().contains("--confirm-kill"));
    let preview = || {
        vibe_wt::ops_dry_run::preview_remove_with_controls(root, &env, &opts, controls, false, true)
    };
    preview().expect("clean confirmed preview");
    #[cfg(target_os = "linux")]
    {
        use std::{
            io::{BufRead, BufReader},
            os::unix::process::ExitStatusExt,
            process::{Child, Stdio},
        };
        struct Guard(Child);
        impl Drop for Guard {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }
        let topic = root.join("topic");
        let mut guard=Guard(Command::new("python3").args(["-c", "import os, sys, time; os.setsid(); sys.stdout.write('ready\\n'); sys.stdout.flush(); time.sleep(30)"]).current_dir(&topic).stdout(Stdio::piped()).spawn().unwrap());
        let child = &mut guard.0;
        let mut ready = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut ready)
            .unwrap();
        assert_eq!(ready, "ready\n");
        assert!(
            preview_remove(root, &env, &opts, controls)
                .unwrap_err()
                .to_string()
                .contains("--confirm-kill")
        );
        assert!(live().unwrap_err().to_string().contains("--confirm-kill"));
        assert!(child.try_wait().unwrap().is_none() && topic.join(".git").exists());
        let confirmed = || {
            vibe_wt::ops_remove::run_remove_with_controls(
                root, &env, &opts, controls, false, true, None,
            )
        };
        let marker = root.join(".git/worktrees/topic/index.lock");
        fs::write(&marker, b"").unwrap();
        let err = preview().unwrap_err().to_string();
        assert!(err.contains("cannot safely clear holders"), "{err}");
        let err = confirmed().unwrap_err().to_string();
        assert!(err.contains("manual release required"), "{err}");
        assert!(child.try_wait().unwrap().is_none() && topic.join(".git").exists());
        fs::remove_file(marker).unwrap();
        let prev = preview().expect("complete eligible holder preview must succeed");
        assert!(prev.would_terminate_holders.contains(&child.id()));
        confirmed().expect("confirmed eligible holder termination must succeed");
        assert!(child.wait().unwrap().signal().is_some());
        assert!(!topic.join(".git").exists());
    }
}

use std::{fs, io::Cursor};
use vibe_wt::{
    error::WtError,
    ops_inspect::{
        ApprovalsAction, run_approvals, run_approvals_with_consent, run_approvals_with_io,
        run_revoke_approvals,
    },
};

#[test]
fn empty_hooks_approve_requires_consent_while_explicit_approve_and_revoke_work() {
    let dir = fixture();
    let root = dir.path();
    fs::write(
        root.join(".vwt.toml"),
        "[hooks]\npost_init = [\"echo one\", \"echo two\"]\n",
    )
    .unwrap();
    let fresh = |name: &str| {
        let mut env = WtEnv::empty();
        env.xdg_config_home = Some(root.join(name));
        env
    };
    let env = fresh("prompt");
    let path = env.approvals_path().unwrap();
    let bulk = ApprovalsAction::Add { commands: vec![] };
    let refuse = || run_approvals_with_consent(root, &env, &bulk, false, false, true).unwrap_err();
    let check = |err: WtError, expected: &[&str]| {
        let WtError::HookApprovalRequired {
            phase, commands, ..
        } = err
        else {
            panic!("{err}")
        };
        assert_eq!(phase, "hooks-approve");
        assert_eq!(commands, expected);
    };
    check(refuse(), &["echo one", "echo two"]);
    assert!(!path.exists());
    let one = vec!["echo one".to_owned()];
    run_approvals_with_consent(
        root,
        &env,
        &ApprovalsAction::Add {
            commands: one.clone(),
        },
        false,
        false,
        true,
    )
    .unwrap();
    let before = fs::read(&path).unwrap();
    check(refuse(), &["echo two"]);
    assert_eq!(fs::read(&path).unwrap(), before);
    let prompt = |answer: &[u8]| {
        let mut output = Vec::new();
        let result = run_approvals_with_io(
            root,
            &env,
            &bulk,
            false,
            true,
            true,
            &mut Cursor::new(answer),
            &mut output,
        );
        assert_eq!(
            String::from_utf8(output).unwrap(),
            "Unapproved hook command(s) in .vwt.toml:\n  echo two\nApprove 1 hook command(s) for this repository? [y/N] "
        );
        result
    };
    check(prompt(b"n\n").unwrap_err(), &["echo two"]);
    assert_eq!(fs::read(&path).unwrap(), before);
    let approved = prompt(b"y\n").unwrap().projects;
    assert_eq!(approved.values().next().unwrap(), &["echo one", "echo two"]);
    assert_eq!(
        run_approvals(root, &fresh("legacy"), &bulk)
            .unwrap()
            .projects,
        approved
    );
    assert_eq!(
        run_approvals_with_consent(root, &fresh("yes"), &bulk, true, false, true)
            .unwrap()
            .projects,
        approved
    );
    assert!(matches!(
        run_revoke_approvals(root, &env, &one, true),
        Err(WtError::InvalidInput { .. })
    ));
    let remaining = run_revoke_approvals(root, &env, &one, false).unwrap();
    assert_eq!(remaining.projects.values().next().unwrap(), &["echo two"]);
    check(refuse(), &["echo one"]);
    assert!(
        run_revoke_approvals(root, &env, &[], false)
            .unwrap()
            .projects
            .is_empty()
    );
    check(refuse(), &["echo one", "echo two"]);
    assert!(
        run_revoke_approvals(root, &fresh("legacy"), &[], true)
            .unwrap()
            .projects
            .is_empty()
    );
}

use serde_json::Value;
use vibe_wt::{
    config::{ApprovalsStore, HooksConfig},
    hooks::{HookContext, HookPhase, HookPlan, resolve_worktree_run_id},
};

fn json(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn dispatch(root: &Path, wt: &Path, branch: &str, observe: impl FnOnce(&str)) {
    let common = root.join(".git");
    let phases = [HookPhase::PostInit];
    let mut hooks = HooksConfig::default();
    hooks.post_init.push("echo test".into());
    let plan = HookPlan::from_hooks(common.to_string_lossy(), &hooks, &phases)
        .approve(&ApprovalsStore::default(), true, false)
        .unwrap();
    let ctx = HookContext {
        repo: root.file_name().unwrap().to_string_lossy().into_owned(),
        repo_root: root.into(),
        worktree_path: wt.into(),
        branch: branch.into(),
        target_branch: None,
        slot: None,
        port_offset: None,
    };
    plan.dispatch_phases_pipeline(&phases, &ctx, &common, |digest, _body| {
        let ledger = common.join("vwt/hooks");
        let index = json(&ledger.join("index.json"));
        let id = index["worktrees"][wt.to_str().unwrap()]["active"][0]
            .as_str()
            .unwrap();
        let status = json(&ledger.join(format!("runs/{id}/status.json")));
        assert_eq!(status["run_id"], id);
        assert_eq!(status["digest"], digest);
        observe(id);
        Ok(())
    })
    .unwrap();
}

#[test]
fn hooks_run_id_resolution_enumerates_active_ids_on_ambiguity_and_cross_worktree() {
    let first = fixture();
    let a = first.path().canonicalize().unwrap();
    let common = a.join(".git");
    dispatch(&a, &a.join("topic"), "topic", |id| {
        for active in [true, false] {
            let err = resolve_worktree_run_id(&common, &a, active)
                .unwrap_err()
                .to_string();
            assert!(err.contains(&format!("{id} (topic)")), "{err}");
        }
    });
    let second = fixture();
    let a = second.path().canonicalize().unwrap();
    let common = a.join(".git");
    let ledger = common.join("vwt/hooks");
    dispatch(&a, &a, "main", |id1| {
        dispatch(&a, &a.join("topic"), "topic", |id2| {
            let status_path = ledger.join(format!("runs/{id2}/status.json"));
            let mut status = json(&status_path);
            status["worktree"] = serde_json::json!(a);
            fs::write(status_path, status.to_string()).unwrap();
            let index_path = ledger.join("index.json");
            let mut index = json(&index_path);
            index["worktrees"][a.to_str().unwrap()]["active"] = serde_json::json!([id1, id2]);
            fs::write(index_path, index.to_string()).unwrap();
            let err = resolve_worktree_run_id(&common, &a, false)
                .unwrap_err()
                .to_string();
            assert!(
                err.contains("multiple active hook runs") && err.contains(id1) && err.contains(id2),
                "{err}"
            );
        });
    });
}
