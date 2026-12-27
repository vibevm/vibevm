#![deny(unsafe_code)]
use std::{fs, path::PathBuf, process::Command};

#[test]
fn step0_red_list_inventory_does_not_respawn_worktree_list_per_row() {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().canonicalize().unwrap();
    let root = base.join("main");
    fs::create_dir(&root).unwrap();
    for args in [
        &["init", "-qb", "main"][..],
        &["config", "user.name", "T"][..],
        &["config", "user.email", "t@example.org"][..],
        &["commit", "-q", "--allow-empty", "-m", "init"][..],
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
    let head = fs::read_to_string(root.join(".git/refs/heads/main")).unwrap();
    let admin = root.join(".git/worktrees");
    for i in 0..25 {
        let slot = admin.join(i.to_string());
        fs::create_dir_all(&slot).unwrap();
        fs::write(slot.join("HEAD"), &head).unwrap();
        fs::write(slot.join("commondir"), "../..\n").unwrap();
        fs::write(
            slot.join("gitdir"),
            format!("{}\n", base.join(format!("missing-{i}/.git")).display()),
        )
        .unwrap();
    }
    let path_os = std::env::var_os("PATH").expect("PATH");
    let real_git = std::env::split_paths(&path_os)
        .map(|dir| dir.join(if cfg!(windows) { "git.exe" } else { "git" }))
        .find(|p| p.is_file())
        .expect("git executable in PATH");
    let bin = base.join("bin");
    fs::create_dir(&bin).unwrap();
    let log_path = base.join("git-worktree-list.log");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let shim = bin.join("git");
        fs::write(
            &shim,
            "#!/bin/sh\ncase \" $* \" in\n  *\" worktree list \"*) printf '1\\n' >> \"$VWT_W4F_GIT_LOG\" ;;\nesac\nexec \"$VWT_W4F_REAL_GIT\" \"$@\"\n",
        )
        .unwrap();
        fs::set_permissions(&shim, fs::Permissions::from_mode(0o755)).unwrap();
    }
    #[cfg(windows)]
    {
        fs::write(
            bin.join("git.cmd"),
            "@echo off\r\nif \"%1\"==\"--git-dir=.\" if \"%2\"==\"worktree\" if \"%3\"==\"list\" echo 1>>\"%VWT_W4F_GIT_LOG%\"\r\nif \"%1\"==\"worktree\" if \"%2\"==\"list\" echo 1>>\"%VWT_W4F_GIT_LOG%\"\r\n\"%VWT_W4F_REAL_GIT%\" %*\r\n",
        )
        .unwrap();
    }
    let joined_path = std::env::join_paths(
        std::iter::once(bin).chain(std::env::split_paths(&path_os).collect::<Vec<PathBuf>>()),
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_vwt"))
        .current_dir(&root)
        .env("PATH", joined_path)
        .env("VWT_W4F_REAL_GIT", &real_git)
        .env("VWT_W4F_GIT_LOG", &log_path)
        .env("HOME", &base)
        .env("XDG_CONFIG_HOME", &base)
        .env_remove("VWT_CONFIG_PATH")
        .args(["--json", "list"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let spawns = fs::read_to_string(&log_path)
        .unwrap_or_default()
        .lines()
        .count();
    assert!(
        spawns <= 2,
        "expected <= 2 `git worktree list` spawns for 26 worktrees, got {spawns}"
    );
}

fn git(path: &std::path::Path, args: &[&str]) {
    let out = Command::new("git")
        .current_dir(path)
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{args:?}: {out:?}");
}
fn init(root: &std::path::Path) {
    fs::create_dir(root).unwrap();
    git(root, &["init", "-qb", "main"]);
    git(root, &["config", "user.name", "T"]);
    git(root, &["config", "user.email", "t@example.org"]);
    fs::write(root.join(".gitignore"), "target/\n").unwrap();
    git(root, &["add", ".gitignore"]);
    git(root, &["commit", "-qm", "init"]);
}
fn admin(root: &std::path::Path, id: &str, path: &std::path::Path) {
    let slot = root.join(".git/worktrees").join(id);
    fs::create_dir_all(&slot).unwrap();
    fs::write(
        slot.join("HEAD"),
        fs::read(root.join(".git/refs/heads/main")).unwrap(),
    )
    .unwrap();
    fs::write(slot.join("commondir"), "../..\n").unwrap();
    fs::write(
        slot.join("gitdir"),
        format!("{}\n", path.join(".git").display()),
    )
    .unwrap();
}

#[test]
fn large_offline_inventory_dense_lifetimes_and_merged_targets_scale_cleanly() {
    use vibe_wt::lifetime::{LifetimePolicy, WorktreeLifetimeRecord};
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().canonicalize().unwrap();
    let root = base.join("main");
    init(&root);
    for i in 0..1500 {
        admin(&root, &i.to_string(), &base.join(format!("missing-{i}")));
    }
    let common = root.join(".git");
    let doc = vibe_wt::family::overlay_live_inventory(&vibe_wt::family::FamilyStore::new(&common))
        .unwrap();
    assert_eq!(doc.nodes.len(), 1501);
    // Measure the compact writer payload without pre-initializing the store before switch.
    let bytes = serde_json::to_vec(&doc).unwrap().len();
    assert!(bytes <= 3 * 1_048_576 / 2, "family size: {bytes} bytes");
    assert!(!common.join("vwt").exists());
    let settings = base.join("settings");
    fs::create_dir(&settings).unwrap();
    fs::write(
        settings.join("settings.toml"),
        "[agents.general.external_worktrees]\nexternal = \"show\"\n",
    )
    .unwrap();
    let mut env = vibe_wt::WtEnv::empty();
    env.vibe_settings = Some(settings.clone());
    let report = vibe_wt::ops_inspect::run_list(&root, &env, false).unwrap();
    assert_eq!(report.worktrees.len(), 1501);
    assert!(!common.join("vwt").exists());
    let run = |cwd: &std::path::Path, args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_vwt"))
            .current_dir(cwd)
            .env("HOME", &base)
            .env("VIBE_SETTINGS", &settings)
            .env("XDG_CONFIG_HOME", &base)
            .env_remove("VWT_CONFIG_PATH")
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
    };
    let parent = base.join("parent");
    let child = base.join("child");
    run(
        &root,
        &[
            "switch",
            "-c",
            "feat/parent",
            "--path",
            parent.to_str().unwrap(),
            "--until",
            "merged",
            "--no-cd",
        ],
    );
    fs::write(parent.join("parent.txt"), "parent\n").unwrap();
    git(&parent, &["add", "parent.txt"]);
    git(&parent, &["commit", "-qm", "parent"]);
    fs::create_dir(parent.join("target")).unwrap();
    fs::write(
        parent.join("target/CACHEDIR.TAG"),
        "Signature: 8a477f597d28d172789f06886806bc55\n",
    )
    .unwrap();
    run(&root, &["sleep", "feat/parent"]);
    run(
        &parent,
        &[
            "switch",
            "-c",
            "feat/child",
            "--child",
            "--path",
            child.to_str().unwrap(),
            "--until",
            "merged",
            "--no-cd",
        ],
    );
    fs::write(child.join("child.txt"), "child\n").unwrap();
    git(&child, &["add", "child.txt"]);
    git(&child, &["commit", "-qm", "child"]);
    git(&parent, &["merge", "--ff-only", "feat/child"]);
    let lifetime_path = common.join("vwt/lifetimes.json");
    let mut doc: serde_json::Value =
        serde_json::from_slice(&fs::read(&lifetime_path).unwrap()).unwrap();
    let entries = doc["entries"].as_array_mut().unwrap();
    assert_eq!(entries.len(), 2);
    for i in 0..1501 {
        let active = i < 1500 && i % 2 == 0;
        entries.push(
            serde_json::to_value(WorktreeLifetimeRecord {
                worktree_path: vibe_wt::canonicalize_with_parents(
                    &base.join(format!("missing-{}", i % 1500)),
                ),
                policy: LifetimePolicy::DurationSecs(if active { 3600 } else { 1 }),
                created_at_epoch_secs: if active {
                    vibe_wt::lifetime::now_epoch_secs()
                } else {
                    1
                },
                updated_at_epoch_secs: 1,
                agent_choice_recorded: false,
            })
            .unwrap(),
        );
    }
    assert_eq!(entries.len(), 1503);
    fs::write(lifetime_path, doc.to_string()).unwrap();
    let path_os = std::env::var_os("PATH").expect("PATH");
    let real_git = std::env::split_paths(&path_os)
        .map(|dir| dir.join(if cfg!(windows) { "git.exe" } else { "git" }))
        .find(|p| p.is_file())
        .expect("git executable in PATH");
    let bin = base.join("bin");
    fs::create_dir(&bin).unwrap();
    let log_path = base.join("git-worktree-list.log");
    fs::write(&log_path, "").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let shim = bin.join("git");
        fs::write(&shim, "#!/bin/sh\ncase \" $* \" in\n  *\" worktree list \"*) printf '1\\n' >> \"$VWT_W4F_GIT_LOG\" ;;\nesac\nexec \"$VWT_W4F_REAL_GIT\" \"$@\"\n").unwrap();
        fs::set_permissions(&shim, fs::Permissions::from_mode(0o755)).unwrap();
    }
    #[cfg(windows)]
    {
        fs::write(bin.join("git.cmd"), "@echo off\r\nif \"%1\"==\"--git-dir=.\" if \"%2\"==\"worktree\" if \"%3\"==\"list\" echo 1>>\"%VWT_W4F_GIT_LOG%\"\r\nif \"%1\"==\"worktree\" if \"%2\"==\"list\" echo 1>>\"%VWT_W4F_GIT_LOG%\"\r\n\"%VWT_W4F_REAL_GIT%\" %*\r\n").unwrap();
    }
    let joined_path =
        std::env::join_paths(std::iter::once(bin).chain(std::env::split_paths(&path_os))).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_vwt"))
        .current_dir(&root)
        .env("PATH", joined_path)
        .env("VWT_W4F_REAL_GIT", real_git)
        .env("VWT_W4F_GIT_LOG", &log_path)
        .env("HOME", &base)
        .env("VIBE_SETTINGS", &settings)
        .env("XDG_CONFIG_HOME", &base)
        .env_remove("VWT_CONFIG_PATH")
        .args(["--json", "list", "--disk"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let spawns = fs::read_to_string(log_path).unwrap().lines().count();
    assert!(
        spawns <= 2,
        "expected <= 2 worktree list spawns, got {spawns}"
    );
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let rows = json["worktrees"].as_array().unwrap();
    assert_eq!(rows.len(), 1503);
    let expected = [
        (base.join("missing-0"), "1h", false, false),
        (base.join("missing-1"), "1s", true, false),
        (parent, "merged", false, true),
        (child, "merged", true, false),
        (root.clone(), "manual", false, false),
    ];
    for (path, policy, expired, sleeping) in &expected {
        let row = rows
            .iter()
            .find(|r| r["path"] == path.to_str().unwrap())
            .unwrap();
        assert_eq!(row["lifetime_policy"], *policy);
        assert_eq!(row["lifetime_expired"], *expired);
        assert_eq!(row["sleeping"], *sleeping);
    }
    let report = vibe_wt::ops_inspect::run_list(&root, &env, false).unwrap();
    for (path, policy, expired, sleeping) in expected {
        let row = report.worktrees.iter().find(|r| r.path == path).unwrap();
        assert_eq!(row.lifetime_policy, policy);
        assert_eq!(row.lifetime_expired, expired);
        assert_eq!(row.sleeping, sleeping);
    }
    let dup_repo = base.join("duplicates");
    init(&dup_repo);
    for id in ["a", "b"] {
        admin(&dup_repo, id, &base.join("dup"));
    }
    let err = vibe_wt::family::overlay_live_inventory(&vibe_wt::family::FamilyStore::new(
        &dup_repo.join(".git"),
    ))
    .unwrap_err();
    assert!(
        err.to_string()
            .contains("ambiguous offline worktree identity")
    );
}
