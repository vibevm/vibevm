use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use vibe_wt::{
    env::WtEnv,
    git::RepoContext,
    hydrate::discover_worktreeinclude_entries,
    ops_switch::{SwitchOptions, run_switch},
};

fn git(root: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{:?}", out);
    String::from_utf8(out.stdout).unwrap()
}
fn init(root: &Path) -> PathBuf {
    let main = root.join("main");
    fs::create_dir(&main).unwrap();
    git(&main, &["init", "-b", "main"]);
    git(&main, &["config", "user.name", "Tester"]);
    git(&main, &["config", "user.email", "tester@example.invalid"]);
    for name in [".gitignore", ".worktreeinclude"] {
        fs::write(main.join(name), "target\n").unwrap();
    }
    git(&main, &["add", "."]);
    git(&main, &["commit", "-m", "base"]);
    main
}
#[cfg(unix)]
#[test]
fn c2_skips_directory_and_dangling_symlinks_across_four_modes_and_nested_fast_path() {
    let tmp = tempfile::tempdir().unwrap();
    let main_wt = init(tmp.path());
    let external = tmp.path().join("external");
    fs::create_dir(&external).unwrap();
    std::os::unix::fs::symlink(&external, main_wt.join("target")).unwrap();
    let repo = RepoContext::discover(&main_wt).unwrap();
    assert_eq!(
        discover_worktreeinclude_entries(&repo, &main_wt, &[]).unwrap(),
        vec![PathBuf::from("target")]
    );
    let rep = run_switch(
        &main_wt,
        &WtEnv::empty(),
        &SwitchOptions {
            target: "feat/a".into(),
            create: true,
            ..SwitchOptions::default()
        },
    )
    .unwrap();
    assert!(
        matches!(fs::symlink_metadata(rep.target_path.join("target")),Err(e) if e.kind()==std::io::ErrorKind::NotFound)
    );
    assert_eq!(rep.skipped_dir_symlinks.len(), 1);
    assert_eq!(rep.skipped_dir_symlinks[0].target, external);
    use std::os::unix::fs::symlink;
    for name in [".gitignore", ".worktreeinclude"] {
        fs::write(main_wt.join(name), "target\ndangling\nnested\nregular\n").unwrap();
    }
    fs::create_dir(main_wt.join("nested")).unwrap();
    symlink("missing", main_wt.join("dangling")).unwrap();
    symlink(&external, main_wt.join("nested/cache")).unwrap();
    symlink("missing", main_wt.join("nested/broken")).unwrap();
    symlink(".gitignore", main_wt.join("regular")).unwrap();
    for mode in [
        LinkMode::Auto,
        LinkMode::Copy,
        LinkMode::Hardlink,
        LinkMode::Reflink,
        LinkMode::Symlink,
    ] {
        let dst = tmp.path().join(mode.as_str());
        fs::create_dir(&dst).unwrap();
        let mut cfg = ResolvedConfig::defaults_for(false);
        cfg.default_link_mode = mode;
        let report =
            hydrate_worktree(&repo, &main_wt, &dst, &cfg, &[], &CapabilityCache::new()).unwrap();
        if mode == LinkMode::Symlink {
            assert!(report.skipped_dir_symlinks.is_empty());
            assert!(dst.join("target").is_symlink());
            assert_eq!(
                dst.join("target").canonicalize().unwrap(),
                external.canonicalize().unwrap()
            );
            continue;
        }
        assert_eq!(report.skipped_dir_symlinks.len(), 4, "{report:?}");
        assert_eq!(report.totals.skipped, 4);
        for path in ["target", "dangling", "nested/cache", "nested/broken"] {
            assert!(
                matches!(fs::symlink_metadata(dst.join(path)),Err(e) if e.kind()==std::io::ErrorKind::NotFound)
            );
            assert!(
                report
                    .skipped_dir_symlinks
                    .iter()
                    .any(|r| r.rel_path == Path::new(path)
                        && r.mode == mode
                        && r.target == fs::read_link(main_wt.join(path)).unwrap())
            );
        }
        assert_eq!(
            fs::read_link(dst.join("regular")).unwrap(),
            Path::new(".gitignore")
        );
    }
    #[cfg(target_os = "linux")]
    {
        let out = Command::new("/proc/self/exe")
            .args(["--ignored", "--exact", "warning_probe", "--nocapture"])
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{stderr}");
        assert!(stderr.contains("vwt warning: skipped directory symlink 'target' -> 'missing' in auto mode so builds here cannot overwrite a shared target; your build system will create a fresh 'target' directory automatically"),"{stderr}");
    }
}
use vibe_reflink::{CapabilityCache, LinkMode};
use vibe_wt::{
    config::{CliConfigOverrides, ResolvedConfig, SyncSourceMtime, WtConfigLayer, load_user_prefs},
    hydrate::hydrate_worktree,
    ops_switch::{InitOptions, run_init},
};
#[cfg(target_os = "linux")]
#[test]
#[ignore = "invoked by C2 test with stderr captured"]
fn warning_probe() {
    let tmp = tempfile::tempdir().unwrap();
    let main = init(tmp.path());
    std::os::unix::fs::symlink("missing", main.join("target")).unwrap();
    let repo = RepoContext::discover(&main).unwrap();
    let dst = tmp.path().join("dst");
    fs::create_dir(&dst).unwrap();
    vibe_wt::hydrate::hydrate_worktree_with_display(
        &repo,
        &main,
        &dst,
        &ResolvedConfig::defaults_for(false),
        &[],
        &CapabilityCache::new(),
        vibe_wt::display::DisplayPolicy::Plain,
    )
    .unwrap();
}

use std::time::{Duration, SystemTime, UNIX_EPOCH};
fn time(n: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(n)
}
fn stamp(p: PathBuf, t: u64) {
    fs::File::open(p).unwrap().set_modified(time(t)).unwrap();
}
fn modified(root: &Path, p: &str) -> SystemTime {
    fs::metadata(root.join(p)).unwrap().modified().unwrap()
}
fn cargo_fixture(root: &Path) -> PathBuf {
    let main = init(root);
    fs::create_dir(main.join("src")).unwrap();
    for name in [
        "Cargo.toml",
        "src/lib.rs",
        "src/dirty.rs",
        "src/filtered.rs",
    ] {
        fs::write(main.join(name), "original\n").unwrap();
    }
    git(&main, &["add", "."]);
    git(&main, &["commit", "-m", "sources"]);
    fs::create_dir(main.join("target")).unwrap();
    fs::write(
        main.join("target/CACHEDIR.TAG"),
        "Signature: 8a477f597d28d172789f06886806bc55\n",
    )
    .unwrap();
    fs::write(main.join("src/dirty.rs"), "unstaged\n").unwrap();
    stamp(main.join("src/lib.rs"), 1_700_000_000);
    stamp(main.join("src/dirty.rs"), 1_700_001_000);
    main
}
#[test]
fn r9_byte_verifies_clean_and_child_files_preserves_dir_mtime_and_refreshes_clean_subset() {
    let a = tempfile::tempdir().unwrap();
    let main = cargo_fixture(a.path());
    let env = WtEnv::empty();
    git(
        &main,
        &["update-index", "--assume-unchanged", "src/filtered.rs"],
    );
    fs::write(main.join("src/filtered.rs"), "altered!\n").unwrap();
    stamp(main.join("src/filtered.rs"), 1_700_002_000);
    stamp(main.join("src"), 1_700_050_000);
    let rep = run_switch(
        &main,
        &env,
        &SwitchOptions {
            target: "normal".into(),
            create: true,
            ..Default::default()
        },
    )
    .unwrap();
    let dst = &rep.target_path;
    assert!(rep.synced_source_mtimes > 0);
    assert_eq!(modified(dst, "src/lib.rs"), time(1_700_000_000));
    assert!(modified(dst, "src/dirty.rs") > time(1_700_001_000));
    assert!(modified(dst, "src/filtered.rs") > time(1_700_002_000));
    assert!(modified(dst, "src") > time(1_700_050_000));
    assert!(git(dst, &["diff-files", "--name-only"]).is_empty());
    fs::write(dst.join("src/dirty.rs"), "local\n").unwrap();
    stamp(dst.join("src/lib.rs"), 1_700_009_000);
    let report = run_init(
        dst,
        &env,
        &InitOptions {
            from: Some(main),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(report.synced_source_mtimes, 0);
    assert_eq!(modified(dst, "src/lib.rs"), time(1_700_009_000));
    let b = tempfile::tempdir().unwrap();
    let main = cargo_fixture(b.path());
    for (branch, no_stash) in [("copy", false), ("commits", true)] {
        let rep = run_switch(
            &main,
            &env,
            &SwitchOptions {
                target: branch.into(),
                child: true,
                no_stash,
                ..Default::default()
            },
        )
        .unwrap();
        let dst = &rep.target_path;
        assert_eq!(modified(dst, "src/lib.rs"), time(1_700_000_000));
        if no_stash {
            assert!(modified(dst, "src/dirty.rs") > time(1_700_001_000));
            assert_eq!(fs::read(dst.join("src/dirty.rs")).unwrap(), b"original\n");
        } else {
            assert_eq!(modified(dst, "src/dirty.rs"), time(1_700_001_000));
            assert_eq!(
                git(dst, &["diff-files", "--name-only"])
                    .lines()
                    .collect::<Vec<_>>(),
                ["src/dirty.rs"]
            );
        }
    }
}

#[test]
fn config_merges_hydrate_and_cache_per_path_across_tiers_and_isolates_user_retention() {
    use SyncSourceMtime::*;
    let tmp = tempfile::tempdir().unwrap();
    let main = init(tmp.path());
    let repo = RepoContext::discover(&main).unwrap();
    let mut env = WtEnv::empty();
    env.xdg_config_home = Some(tmp.path().join("user"));
    let user = env.user_config_path().unwrap();
    fs::create_dir_all(user.parent().unwrap()).unwrap();
    assert_eq!(load_user_prefs(&env).unwrap().trash_retention_secs, 86400);
    fs::write(
        &user,
        r#"sync_source_mtime=true
[[hydrate]]
path="target"
cache=true
[[hydrate]]
path="keep"
cache=true
[trash]
retention="2h"
"#,
    )
    .unwrap();
    fs::write(
        main.join(".vwt.toml"),
        r#"[trash]
retention="0s"
[hydrate]
sync_source_mtime=false
rules=[{path="target",mode="copy"},{path="extra",cache=true}]
"#,
    )
    .unwrap();
    fs::write(
        main.join(".vwt.local.toml"),
        "[trash]\nretention='0'\n[[hydrate]]\npath='extra'\nmode='hardlink'\n",
    )
    .unwrap();
    let load = |sync_source_mtime| {
        ResolvedConfig::load(
            &repo,
            Some(&main),
            &env,
            &CliConfigOverrides {
                sync_source_mtime,
                ..Default::default()
            },
        )
        .unwrap()
    };
    let cfg = load(None);
    assert_eq!(cfg.sync_source_mtime, Disabled);
    assert_eq!(load(Some(Auto)).sync_source_mtime, Auto);
    assert_eq!(cfg.hydrate_cache_paths, ["keep"]);
    assert_eq!(
        cfg.hydrate
            .iter()
            .map(|r| (r.path.as_str(), r.mode))
            .collect::<Vec<_>>(),
        [
            ("target", LinkMode::Copy),
            ("keep", LinkMode::Auto),
            ("extra", LinkMode::Hardlink)
        ]
    );
    let prefs = load_user_prefs(&env).unwrap();
    assert_eq!(prefs.trash_retention_secs, 7200);
    assert_eq!(prefs.sync_source_mtime, Some(Enabled));
    for raw in ["0s", "0"] {
        fs::write(
            &user,
            format!("[trash]\nretention='{raw}'\n[hydrate]\nsync_source_mtime='auto'\n"),
        )
        .unwrap();
        let prefs = load_user_prefs(&env).unwrap();
        assert_eq!(prefs.trash_retention_secs, 0);
        assert_eq!(prefs.sync_source_mtime, Some(Auto));
    }
    fs::write(&user, "[trash]\nretention='bad'").unwrap();
    assert!(load_user_prefs(&env).is_err());
    let parse = toml::from_str::<WtConfigLayer>;
    let layer = parse(
        "forges=[]\n[hydrate]\nsync_source_mtime=false\nrules=[{path='a',cache=true},{path='b'}]",
    )
    .unwrap();
    let encoded = toml::to_string(&layer).unwrap();
    assert!(encoded.contains("[[hydrate]]"));
    assert!(!encoded.contains("cache = false"));
    assert_eq!(parse(&encoded).unwrap(), layer);
    assert!(
        parse("sync_source_mtime=true\n[hydrate]\nsync_source_mtime=false")
            .unwrap_err()
            .to_string()
            .contains("duplicate sync_source_mtime key in top-level and [hydrate] table")
    );
    for raw in [
        "[hydrate]\nunknown=true",
        "sync_source_mtime='true'",
        "sync_source_mtime=1",
    ] {
        assert!(parse(raw).is_err());
    }
}
