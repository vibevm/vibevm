#![deny(unsafe_code)]
use std::{fs, process::Command};

#[test]
fn step0_red_prune_init_and_squash_human_singular_noun_inflection() {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().canonicalize().unwrap();
    let root = base.join("main");
    fs::create_dir(&root).unwrap();
    for args in [
        &["init", "-qb", "main"][..],
        &["config", "user.name", "T"][..],
        &["config", "user.email", "t@example.org"][..],
    ] {
        assert!(
            Command::new("git")
                .current_dir(&root)
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    }
    fs::write(root.join(".gitignore"), "cache/\n").unwrap();
    fs::write(
        root.join(".vwt.toml"),
        "[[hydrate]]\npath='cache'\nmode='copy'\n",
    )
    .unwrap();
    fs::create_dir_all(root.join("cache")).unwrap();
    fs::write(root.join("cache/one"), "1").unwrap();
    assert!(
        Command::new("git")
            .current_dir(&root)
            .args(["add", ".gitignore", ".vwt.toml"])
            .status()
            .unwrap()
            .success()
    );
    assert!(
        Command::new("git")
            .current_dir(&root)
            .args(["commit", "-qm", "base"])
            .status()
            .unwrap()
            .success()
    );
    let vwt = env!("CARGO_BIN_EXE_vwt");
    let run = |cwd: &std::path::Path, args: &[&str]| -> String {
        let out = Command::new(vwt)
            .current_dir(cwd)
            .env("HOME", &base)
            .env("XDG_CONFIG_HOME", &base)
            .env_remove("VWT_CONFIG_PATH")
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let topic = base.join("topic");
    assert!(
        Command::new("git")
            .current_dir(&root)
            .args(["worktree", "add", "-qb", "topic", topic.to_str().unwrap()])
            .status()
            .unwrap()
            .success()
    );
    let init_out = run(&topic, &["init", "--from", root.to_str().unwrap()]);
    assert!(init_out.contains("hydrated 1 entry)"), "{init_out}");
    run(&root, &["status", "topic", "--until", "merged"]);
    let prune_out = run(&root, &["prune", "--dry-run", "--min-age", "0s"]);
    assert!(prune_out.contains("1 candidate,"), "{prune_out}");
    assert!(
        Command::new("git")
            .current_dir(&topic)
            .args(["commit", "--allow-empty", "-qm", "one"])
            .status()
            .unwrap()
            .success()
    );
    let squash_out = run(&topic, &["squash"]);
    assert!(squash_out.contains("(1 commit)"), "{squash_out}");
}

use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    process::Output,
};
use vibe_wt::ops_journal::{JournalEntry, JournalVerb, append_entry, list_entries};

fn git(dir: &Path, args: &str) -> String {
    let out = Command::new("git")
        .current_dir(dir)
        .args(args.split_whitespace())
        .output()
        .unwrap();
    assert!(out.status.success(), "{args}: {out:?}");
    String::from_utf8(out.stdout).unwrap().trim().into()
}
fn fixture() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().canonicalize().unwrap();
    let root = base.join("main");
    fs::create_dir(&root).unwrap();
    git(&root, "init -qb main");
    git(&root, "config user.name T");
    git(&root, "config user.email t@example.org");
    git(&root, "commit --allow-empty -qm base");
    (tmp, base, root)
}
fn call(dir: &Path, args: &str) -> Output {
    let home = dir.parent().unwrap();
    Command::new(env!("CARGO_BIN_EXE_vwt"))
        .current_dir(dir)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("XDG_CONFIG_HOME", home)
        .env_remove("VWT_CONFIG_PATH")
        .args(args.split_whitespace())
        .output()
        .unwrap()
}
fn ok(dir: &Path, args: &str) -> Vec<u8> {
    let out = call(dir, args);
    assert!(out.status.success(), "{args}: {out:?}");
    out.stdout
}
fn read(path: PathBuf) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}
fn resource(dir: &Path, name: &str, up: &str) {
    let cfg = format!("[[resource]]\nname='{name}'\nup='{up}'\ndown='true'\n");
    fs::write(dir.join(".vwt.toml"), cfg).unwrap();
    git(dir, "add .vwt.toml");
    git(dir, "commit -qm resource");
}

#[test]
fn exdev_sibling_trash_undo_reads_payload_resources_and_runs_up() {
    use vibe_wt::ops_trash::{TrashStageOptions, stage_worktree_with_options};
    let (_tmp, base, root) = fixture();
    let common = root.join(".git");
    let topic = base.join("topic");
    git(&root, "worktree add -qb topic ../topic");
    resource(&topic, "exdev", "touch ../exdev-up");
    let topic_head = git(&topic, "rev-parse HEAD");
    let staged = stage_worktree_with_options(
        &common,
        &topic,
        "topic",
        &TrashStageOptions {
            branch: Some("topic".into()),
            head_oid: Some(topic_head.clone()),
            slot: Some(3),
            force_exdev_for_test: true,
            ..Default::default()
        },
    )
    .unwrap();
    let trash = common.join("vwt/trash");
    let mut ledger = fs::read_dir(trash.join("ledger"))
        .unwrap()
        .map(|e| e.unwrap().path());
    let row = read(
        ledger
            .find(|p| p.extension().is_some_and(|e| e == "json"))
            .unwrap(),
    );
    let id = row["id"].as_str().unwrap().to_owned();
    assert_eq!(row["sibling_parent_trash"], true);
    assert_eq!(
        staged.staged_path,
        base.join(".vwt-trash").join(&id).join("payload")
    );
    assert!(staged.staged_path.is_dir());
    assert!(!trash.join(&id).exists());
    git(&root, "worktree prune --expire now");
    git(&root, "branch -D topic");
    let mut entry = JournalEntry::new(JournalVerb::Remove, true, "remove topic");
    entry.removed_nodes = vec![
        serde_json::from_value(json!({
            "worktree_path":topic,"branch":"topic","head_oid":topic_head,
            "branch_deleted":true,"reclaimed_slot":3,"trash_id":id
        }))
        .unwrap(),
    ];
    append_entry(&common, &entry).unwrap();
    let plan: Value = serde_json::from_slice(&ok(&root, "--json undo #1 --dry-run")).unwrap();
    assert_eq!(plan["planned_resources"][0]["name"], "exdev");
    assert!(!topic.exists() && !base.join("exdev-up").exists());
    ok(&root, "--yes undo #1");
    assert!(topic.is_dir() && base.join("exdev-up").is_file());
}

#[test]
fn subtree_recursive_remove_undo_partial_resource_up_failure_stamps_undone_and_names_init_remedy() {
    let (_tmp, base, root) = fixture();
    let parent = base.join("parent");
    let child_ok = base.join("child_ok");
    let child_fail = base.join("child_fail");
    ok(&root, "switch -c parent --path ../parent --no-cd");
    ok(
        &parent,
        "switch --child child_ok --path ../child_ok --no-cd",
    );
    resource(&child_ok, "ok_res", "touch ../ok-ran");
    ok(
        &parent,
        "switch --child child_fail --path ../child_fail --no-cd",
    );
    resource(&child_fail, "fail_res", "false");
    ok(&root, "--yes remove parent --recursive");
    assert!(!parent.exists() && !child_ok.exists() && !child_fail.exists());
    let out = call(&root, "--yes undo #1");
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("run vwt -C ")
            && stderr.contains(child_fail.to_str().unwrap())
            && stderr.contains(" init"),
        "{stderr}"
    );
    assert!(parent.is_dir() && child_ok.is_dir() && child_fail.is_dir());
    assert!(base.join("ok-ran").is_file());
    let entries = list_entries(&root.join(".git")).unwrap();
    assert!(entries.last().unwrap().undone_at_ms.is_some());
}

fn merge(root: &Path, topic: &Path, msg: &str, args: &str) {
    ok(root, "switch -c topic --path ../topic --no-cd");
    fs::write(topic.join("change"), msg).unwrap();
    git(topic, "add change");
    git(topic, &format!("commit -qm {msg}"));
    ok(topic, args);
}
#[test]
fn staged_pending_merge_foreign_occupied_src_and_malformed_keep_worktree_trash_marker_refuse_without_rewinding_target()
 {
    let (_tmp, base, root) = fixture();
    let topic = base.join("topic");
    merge(&root, &topic, "one", "merge main");
    let fp = vibe_wt::UndoMergeFailpoints {
        trash: vibe_wt::ops_trash::TrashRestoreFailpoint::AfterGitRegister,
        fail_compensate_target: true,
        ..Default::default()
    };
    assert!(
        vibe_wt::run_undo_with_merge_failpoints(
            &root,
            &vibe_wt::WtEnv::empty(),
            &Default::default(),
            fp
        )
        .is_err()
    );
    let marker = read(root.join(".git/vwt/journal/undo-merge.json"));
    let tid = marker["trash_id"].as_str().unwrap();
    assert_eq!(marker["phase"], "active");
    let trash = root.join(".git/vwt/trash");
    let row = read(trash.join(format!("ledger/{tid}.json")));
    assert_eq!(row["phase"], "ready");
    assert!(trash.join(tid).is_dir());
    if !topic.exists() {
        fs::create_dir(&topic).unwrap()
    } else {
        assert!(fs::read_dir(&topic).unwrap().next().is_none())
    }
    let foreign = topic.join("foreign");
    fs::write(&foreign, "x").unwrap();
    let post_fp_oid = git(&root, "rev-parse HEAD");
    let commands = ["undo #1 --dry-run", "undo #1"];
    for args in commands {
        assert!(!call(&root, args).status.success());
        assert_eq!(git(&root, "rev-parse HEAD"), post_fp_oid);
        assert_eq!(fs::read_to_string(&foreign).unwrap(), "x");
    }
    fs::remove_file(foreign).unwrap();
    fs::remove_dir(&topic).unwrap();
    for args in commands {
        ok(&root, args);
    }
    assert!(topic.is_dir());

    let (_tmp, base, root) = fixture();
    merge(&root, &base.join("topic"), "two", "merge main --keep");
    let entries = list_entries(&root.join(".git")).unwrap();
    let entry = entries.last().unwrap();
    assert!(entry.removed_nodes.is_empty());
    let journal = root.join(".git/vwt/journal");
    fs::create_dir_all(&journal).unwrap();
    let malformed = json!({"op_id":entry.op_id,"phase":"active","trash_id":"unexpected","trash_payload_identity":[1,2]});
    fs::write(journal.join("undo-merge.json"), malformed.to_string()).unwrap();
    let merged_target_oid = git(&root, "rev-parse HEAD");
    for args in commands {
        let out = call(&root, args);
        assert!(!out.status.success());
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(
            err.contains("unexpected trash marker without removed node"),
            "{err}"
        );
        assert_eq!(git(&root, "rev-parse HEAD"), merged_target_oid);
    }
}
