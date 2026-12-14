#![deny(unsafe_code)]
use std::{fs, process::Command};

#[test]
fn step0_red_sleep_kib_units_aligned_status_concise_resources_prune_df_and_doctor_polish() {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().canonicalize().unwrap();
    let root = base.join("app");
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
    fs::write(root.join(".gitignore"), "target/\n").unwrap();
    assert!(
        Command::new("git")
            .current_dir(&root)
            .args(["add", ".gitignore"])
            .status()
            .unwrap()
            .success()
    );
    assert!(
        Command::new("git")
            .current_dir(&root)
            .args(["commit", "-qm", "init"])
            .status()
            .unwrap()
            .success()
    );
    let vwt = env!("CARGO_BIN_EXE_vwt");
    let run = |args: &[&str]| -> String {
        let out = Command::new(vwt)
            .current_dir(&root)
            .env("HOME", &base)
            .env("XDG_CONFIG_HOME", &base)
            .env("RUSTC_WRAPPER", "sccache")
            .env_remove("VWT_CONFIG_PATH")
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let spike = base.join("spike");
    run(&[
        "switch",
        "-c",
        "feat/spike",
        "--path",
        spike.to_str().unwrap(),
        "--until",
        "7d",
        "--no-cd",
    ]);
    fs::create_dir_all(spike.join("target")).unwrap();
    fs::write(
        spike.join("target/CACHEDIR.TAG"),
        "Signature: 8a477f597d28d172789f06886806bc55\n",
    )
    .unwrap();
    fs::write(spike.join("target/blob"), vec![b'x'; 262_144]).unwrap();
    let slept = run(&["sleep", "feat/spike"]);
    assert!(slept.contains("KiB)"), "{slept}");
}

#[test]
fn status_alignment_short_hints_prune_reasons_concise_resources_doctor_wrapper_and_df_additive_saved()
 {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().canonicalize().unwrap();
    let root = base.join("app");
    fs::create_dir(&root).unwrap();
    let git = |path: &std::path::Path, args: &[&str]| {
        let out = Command::new("git")
            .current_dir(path)
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
    };
    git(&root, &["init", "-qb", "main"]);
    git(&root, &["config", "user.name", "T"]);
    git(&root, &["config", "user.email", "t@example.org"]);
    fs::write(root.join(".gitignore"), "target/\n").unwrap();
    git(&root, &["add", ".gitignore"]);
    git(&root, &["commit", "-qm", "init"]);
    let run = |args: &[&str]| -> String {
        let out = Command::new(env!("CARGO_BIN_EXE_vwt"))
            .current_dir(&root)
            .env("HOME", &base)
            .env("XDG_CONFIG_HOME", &base)
            .env_remove("VWT_CONFIG_PATH")
            .env_remove("CARGO_TARGET_DIR")
            .env_remove("CARGO_BUILD_TARGET_DIR")
            .env_remove("MBX_ROOT")
            .env_remove("MBX_TARGET_DIR")
            .env_remove("SCCACHE_DIR")
            .env("RUSTC_WRAPPER", "sccache")
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let spike = base.join("spike");
    let keep = base.join("keep");
    for (branch, path, until) in [("feat/spike", &spike, "1s"), ("feat/keep", &keep, "7d")] {
        run(&[
            "switch",
            "-c",
            branch,
            "--path",
            path.to_str().unwrap(),
            "--until",
            until,
            "--no-cd",
        ]);
    }
    let life = root.join(".git/vwt/lifetimes.json");
    let mut lifetimes: serde_json::Value =
        serde_json::from_slice(&fs::read(&life).unwrap()).unwrap();
    for row in lifetimes["entries"].as_array_mut().unwrap() {
        if row["worktree_path"] == spike.to_str().unwrap() {
            row["created_at_epoch_secs"] = 1.into();
        }
    }
    fs::write(&life, lifetimes.to_string()).unwrap();
    fs::create_dir_all(spike.join("target")).unwrap();
    fs::write(
        spike.join("target/CACHEDIR.TAG"),
        "Signature: 8a477f597d28d172789f06886806bc55\n",
    )
    .unwrap();
    fs::write(spike.join("target/blob"), vec![b'x'; 262_144]).unwrap();
    let status = run(&["status", "feat/spike"]);
    for label in [
        "Family:     ",
        "Target:     ",
        "Changes:    ",
        "Lifetime:   1s — expired",
        "Sleep:      awake (",
        "KiB reclaimable)",
        "Build:      ",
        "Hooks:      ",
        "Hint:       ",
        "integrated: yes",
    ] {
        assert!(status.contains(label), "{label}: {status}");
    }
    assert!(
        !status.contains("integrated: true") && !status.contains("lifetime 1s elapsed"),
        "{status}"
    );
    let hint = status.lines().find(|l| l.starts_with("Hint:")).unwrap();
    assert!(
        hint.contains("vwt remove feat/spike") && !hint.contains("path:"),
        "{hint}"
    );
    fs::write(keep.join("keep.txt"), "keep\n").unwrap();
    git(&keep, &["add", "keep.txt"]);
    git(&keep, &["commit", "-qm", "keep"]);
    let status = run(&["status", "feat/keep"]);
    assert!(
        status.contains("integrated: no") && status.contains("Lifetime:   1w — active:"),
        "{status}"
    );
    let hint = status.lines().find(|l| l.starts_with("Hint:")).unwrap();
    assert!(
        hint.contains("vwt switch feat/keep")
            && hint.contains("vwt merge --target main")
            && !hint.contains(" -C "),
        "{hint}"
    );
    let prune = run(&["prune", "--min-age", "0s"]);
    for text in [
        "Prune (applied): 1 candidate, 1 skipped",
        "Removed feat/spike (in trash for 24h)",
        "Skipped feat/keep:",
        "Undo: vwt undo",
    ] {
        assert!(prune.contains(text), "{text}: {prune}");
    }
    assert!(
        !prune.contains("0 orphan slots") && !prune.contains("0 dead leases"),
        "{prune}"
    );
    fs::write(
        root.join(".vwt.toml"),
        "[[resource]]\nname = 'redis'\nup = 'echo up'\ndown = 'exit 1'\n",
    )
    .unwrap();
    git(&root, &["add", ".vwt.toml"]);
    git(&root, &["commit", "-qm", "resources"]);
    run(&["--yes", "switch", "-c", "feat/svc", "--no-cd"]);
    run(&["--yes", "remove", "feat/svc"]);
    let resources = run(&["resources", "status"]);
    for text in [
        "redis: no check configured",
        "redis (slot ",
        "): down failed (exit 1) ",
        " vwt resources down redis",
    ] {
        assert!(resources.contains(text), "{text}: {resources}");
    }
    assert!(
        !resources.contains("detail:") && !resources.contains("res-"),
        "{resources}"
    );
    let verbose = run(&["--verbose", "resources", "status"]);
    assert!(
        verbose.contains("detail:") && verbose.contains("exit 1"),
        "{verbose}"
    );
    assert!(!root.join("target").exists());
    let doctor = run(&["doctor"]);
    assert!(
        doctor.contains("Build owner: default local target (compiler wrapper: sccache)")
            && !doctor.contains("none  sccache"),
        "{doctor}"
    );
    fs::write(root.join("payload"), vec![b'x'; 1_048_576]).unwrap();
    for i in 0..8 {
        fs::write(root.join(format!("small-{i}")), vec![b'x'; 50]).unwrap();
    }
    fs::hard_link(root.join("payload"), keep.join("payload")).unwrap();
    let report: serde_json::Value = serde_json::from_str(&run(&["--json", "df"])).unwrap();
    let saved = report["total_cow_saved_bytes"].as_u64().unwrap();
    assert_eq!(
        saved,
        report["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["cow_saved_bytes"].as_u64().unwrap())
            .sum::<u64>()
    );
    assert!(saved >= 1024 * 1024, "{report}");
    let table = run(&["df"]);
    let header = table.lines().next().unwrap();
    let positions: Vec<_> = [
        "APPARENT",
        "PHYSICAL",
        "UNIQUE",
        "SLEEPABLE",
        "SAVED",
        "PATH",
    ]
    .iter()
    .map(|s| header.find(s).unwrap())
    .collect();
    assert!(positions.windows(2).all(|p| p[0] < p[1]), "{table}");
    assert!(table.lines().any(|l| l.starts_with("TOTAL")), "{table}");
}
