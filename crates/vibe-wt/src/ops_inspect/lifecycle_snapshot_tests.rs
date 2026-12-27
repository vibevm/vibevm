#![deny(unsafe_code)]
use crate::{WtEnv, lifetime::*, ops_sleep::SleepRecord};
use std::{fs, path::Path, process::Command};

#[test]
fn repo_lifecycle_snapshot_loads_lifetime_and_sleep_ledgers_once_across_both_list_callers() {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().canonicalize().unwrap();
    let root = base.join("main");
    fs::create_dir(&root).unwrap();
    let git = |args: &[&str]| {
        let out = Command::new("git")
            .current_dir(&root)
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
    };
    git(&["init", "-qb", "main"]);
    git(&["config", "user.name", "T"]);
    git(&["config", "user.email", "t@example.org"]);
    fs::write(root.join(".gitignore"), "target/\n").unwrap();
    git(&["add", ".gitignore"]);
    git(&["commit", "-qm", "init"]);
    let paths = ["wt_dur", "wt_exit_kept", "wt_exit_expired", "wt_merged"].map(|s| base.join(s));
    for path in &paths {
        git(&[
            "worktree",
            "add",
            "-b",
            path.file_name().unwrap().to_str().unwrap(),
            path.to_str().unwrap(),
        ]);
    }
    fs::create_dir(paths[0].join("target")).unwrap();
    fs::write(
        paths[0].join("target/CACHEDIR.TAG"),
        "Signature: 8a477f597d28d172789f06886806bc55\n",
    )
    .unwrap();
    fs::write(paths[0].join("target/blob"), vec![b'x'; 4096]).unwrap();
    let common = root.join(".git");
    fs::create_dir(common.join("vwt")).unwrap();
    let sleep = |reclaimed_bytes| SleepRecord {
        worktree_path: paths[3].clone(),
        branch: Some("wt_merged".into()),
        slept_at_epoch_secs: 1,
        reclaimed_bytes,
        evicted_dirs: vec![],
        evicted_symlinks: vec![],
    };
    fs::write(
        common.join("vwt/sleep.json"),
        serde_json::json!({"schema":1,"entries":[sleep(8192),sleep(999)]}).to_string(),
    )
    .unwrap();
    let record = |path: &Path, policy, created_at_epoch_secs, agent_choice_recorded| {
        WorktreeLifetimeRecord {
            worktree_path: path.into(),
            policy,
            created_at_epoch_secs,
            updated_at_epoch_secs: created_at_epoch_secs,
            agent_choice_recorded,
        }
    };
    let entries = [
        record(
            &paths[0],
            LifetimePolicy::DurationSecs(3600),
            now_epoch_secs(),
            false,
        ),
        record(&paths[0], LifetimePolicy::DurationSecs(1), 1, false),
        record(&paths[1], LifetimePolicy::AgentExit, 1, true),
        record(&paths[2], LifetimePolicy::AgentExit, 1, false),
        record(&paths[3], LifetimePolicy::Merged, 1, false),
    ];
    fs::write(
        common.join("vwt/lifetimes.json"),
        serde_json::json!({"schema":1,"entries":entries}).to_string(),
    )
    .unwrap();
    let (l0, s0) = (
        store_reads_for(&common, "lifetimes"),
        store_reads_for(&common, "sleep"),
    );
    let settings = base.join("settings");
    fs::create_dir(&settings).unwrap();
    fs::write(
        settings.join("settings.toml"),
        "[agents.general.external_worktrees]\nexternal = \"show\"\n",
    )
    .unwrap();
    let mut env = WtEnv::empty();
    env.vibe_settings = Some(settings);
    let r1 = super::run_list(&root, &env, false).unwrap();
    let (l1, s1) = (
        store_reads_for(&common, "lifetimes"),
        store_reads_for(&common, "sleep"),
    );
    assert_eq!(l1 - l0, 1);
    assert_eq!(s1 - s0, 1);
    let expected = [
        ("1h", false),
        ("agent-exit", false),
        ("agent-exit", true),
        ("merged", true),
    ];
    for (i, (policy, expired)) in expected.iter().enumerate() {
        let row = r1.worktrees.iter().find(|r| r.path == paths[i]).unwrap();
        assert_eq!(row.sleeping, i == 3);
        assert_eq!(row.lifetime_policy, *policy);
        assert_eq!(row.lifetime_expired, *expired);
    }
    let r2 = crate::list::progressive_list(
        &root,
        &env,
        &crate::cli::ListArgs {
            limit: None,
            sort: None,
            stale: None,
            only_dirty: false,
            only_merged: false,
            disk: true,
            ci: false,
            all: false,
        },
        crate::display::DisplayPolicy::Json,
        None,
    )
    .unwrap();
    let (l2, s2) = (
        store_reads_for(&common, "lifetimes"),
        store_reads_for(&common, "sleep"),
    );
    assert_eq!(l2 - l1, 1);
    assert_eq!(s2 - s1, 1);
    for (i, (policy, expired)) in expected.iter().enumerate() {
        let row = r2["worktrees"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["path"] == paths[i].to_str().unwrap())
            .unwrap();
        assert_eq!(row["sleeping"], i == 3);
        assert_eq!(row["lifetime_policy"], *policy);
        assert_eq!(row["lifetime_expired"], *expired);
        assert_eq!(row["sleep_reclaimed_bytes"], if i == 3 { 8192 } else { 0 });
        if i == 0 {
            assert!(row["sleep_reclaimable_bytes"].as_u64().unwrap() >= 4096);
        } else {
            assert_eq!(row["sleep_reclaimable_bytes"], 0);
        }
    }
}
