use std::fs;
use vibe_wt::ops_trash::*;

#[test]
fn trash_empty_dry_run_excludes_already_done_entries() {
    let t = tempfile::tempdir().unwrap();
    let common = t.path().join("common");
    let wt = t.path().join("wt");
    fs::create_dir(&common).unwrap();
    fs::create_dir(&wt).unwrap();
    stage_to_trash(&common, &wt, "first", false).unwrap();
    let d = drain_trash(&common, true).unwrap();
    assert_eq!(d.removed_entries, 1);
    let r = trash_empty(&common, false, true).unwrap();
    assert!(r["entries"].as_array().unwrap().is_empty());
    fs::create_dir(&wt).unwrap();
    let def = stage_worktree_deferred(&common, &wt, "pending", &Default::default()).unwrap();
    assert_eq!(
        trash_empty(&common, false, true).unwrap()["entries"],
        serde_json::json!([])
    );
    assert_eq!(
        trash_empty(&common, true, false).unwrap()["removed_entries"],
        0
    );
    assert!(def.staged.staged_path.exists());
}
use std::path::{Path, PathBuf};
use vibe_wt::git::{RepoContext, run_git};
fn init(p: &Path) -> RepoContext {
    fs::create_dir(p).unwrap();
    assert!(run_git(p, &["init", "-q"], &[], None).unwrap().success);
    RepoContext::discover(p).unwrap()
}
fn record(c: &Path, key: &str) -> PathBuf {
    trash_root(c).join("ledger").join(format!("{key}.json"))
}
fn read(p: &Path) -> serde_json::Value {
    serde_json::from_slice(&fs::read(p).unwrap()).unwrap()
}
fn save(p: &Path, r: &serde_json::Value) {
    fs::write(p, serde_json::to_vec(r).unwrap()).unwrap()
}
#[cfg(unix)]
#[test]
fn retention_24h_evicts_verified_caches_and_ignored_links_preserving_env_variants_and_untracked_links()
 {
    use std::os::unix::fs::symlink;
    let t = tempfile::tempdir().unwrap();
    let c = t.path();
    let wt = c.join("wt");
    let repo = init(&wt);
    let ext = c.join("external");
    fs::create_dir(&ext).unwrap();
    fs::write(ext.join("safe"), "safe").unwrap();
    fs::write(wt.join(".gitignore"),"target/\nnode_modules/\n.venv/\ntagged_sec/\nclean_explicit_cache/\ncustom_cache/\nhydrated_link\nsub/\n.env*\nlate/\nreplace/\nchanged/\nswap/\n").unwrap();
    repo.git_checked(&wt, &["add", ".gitignore"]).unwrap();
    repo.git_checked(
        &wt,
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.org",
            "commit",
            "-qm",
            "ignores",
        ],
    )
    .unwrap();
    for name in [
        "target",
        "node_modules",
        ".venv",
        "tagged_sec",
        "clean_explicit_cache",
        "custom_cache",
        ".env.cache",
        "late",
        "replace",
        "changed",
        "swap",
        "sub",
    ] {
        let dir = wt.join(name);
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("blob.bin"), "blob").unwrap();
        if matches!(
            name,
            "target" | "tagged_sec" | ".env.cache" | "late" | "replace" | "changed" | "swap"
        ) {
            fs::write(dir.join("CACHEDIR.TAG"), CACHEDIR_TAG_SIGNATURE).unwrap();
        }
    }
    for name in [".venv", "tagged_sec", "custom_cache"] {
        fs::write(wt.join(name).join(".env.local"), "private").unwrap();
    }
    for f in [
        ".venv/pkg.py",
        "tagged_sec/a.bin",
        "custom_cache/a.bin",
        "custom_cache/.envrc",
        ".env-prod",
        ".env.local",
    ] {
        fs::write(wt.join(f), "keep").unwrap();
    }
    for l in [
        "hydrated_link",
        "user_link",
        "sub/hydrated_link",
        ".venv/bin_link",
        "tagged_sec/link",
        "custom_cache/link",
        "changed/link",
    ] {
        symlink(&ext, wt.join(l)).unwrap();
    }
    let plan = inspect_worktree_before_trash(
        &repo,
        &wt,
        &["clean_explicit_cache".into(), "custom_cache".into()],
    )
    .unwrap();
    let dirs = plan.planned_evictable_dirs();
    for d in ["late", "replace", "changed", "swap"] {
        assert!(dirs.contains(&wt.join(d).strip_prefix(&wt).unwrap().to_owned()));
    }
    assert!(
        plan.planned_evictable_symlinks()
            .iter()
            .any(|l| l.rel_path == "sub/hydrated_link")
    );
    fs::write(wt.join("late/new"), "late").unwrap();
    let file = wt.join("replace/blob.bin");
    let time = fs::metadata(&file).unwrap().modified().unwrap();
    fs::rename(&file, c.join("old")).unwrap();
    fs::write(&file, "new!").unwrap();
    fs::File::open(&file).unwrap().set_modified(time).unwrap();
    fs::remove_file(wt.join("changed/link")).unwrap();
    symlink("other", wt.join("changed/link")).unwrap();
    fs::rename(wt.join("swap"), c.join("original")).unwrap();
    fs::create_dir(wt.join("swap")).unwrap();
    for f in ["blob.bin", "CACHEDIR.TAG"] {
        fs::rename(c.join("original").join(f), wt.join("swap").join(f)).unwrap();
    }
    fs::rename(wt.join("sub"), c.join("sub")).unwrap();
    symlink(c.join("sub"), wt.join("sub")).unwrap();
    let opts = TrashStageOptions {
        plan: Some(plan),
        ..Default::default()
    };
    let staged = stage_worktree_with_options(c, &wt, "retain", &opts)
        .unwrap()
        .staged_path;
    let p = record(c, staged.file_name().unwrap().to_str().unwrap());
    let mut r = read(&p);
    assert_eq!(
        r["retain_until_ms"].as_u64().unwrap() - r["created_at_ms"].as_u64().unwrap(),
        86_400_000
    );
    assert_eq!(r["evicted_cache_dirs_total"], 3);
    assert_eq!(r["evicted_symlinks_total"], 1);
    assert_eq!(r["evicted_symlinks"][0]["rel_path"], "hydrated_link");
    for d in ["target", "node_modules", "clean_explicit_cache"] {
        assert!(
            r["evicted_cache_dirs"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v == d)
        );
        assert!(!staged.join(d).exists());
    }
    assert!(fs::symlink_metadata(staged.join("hydrated_link")).is_err());
    for l in [
        "user_link",
        "sub/hydrated_link",
        ".venv/bin_link",
        "tagged_sec/link",
        "custom_cache/link",
    ] {
        assert_eq!(fs::read_link(staged.join(l)).unwrap(), ext);
    }
    assert_eq!(
        fs::read_link(staged.join("changed/link")).unwrap(),
        Path::new("other")
    );
    for f in [
        ".venv/pkg.py",
        "tagged_sec/a.bin",
        "custom_cache/a.bin",
        "custom_cache/.envrc",
        ".env-prod",
        ".env.local",
        ".venv/.env.local",
        "tagged_sec/.env.local",
        "custom_cache/.env.local",
        ".env.cache/blob.bin",
        "late/new",
        "replace/blob.bin",
        "swap/blob.bin",
    ] {
        assert!(staged.join(f).exists(), "{f}");
        assert!(
            r["preserved_outside_git"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v == f)
                || f == "late/new"
        );
    }
    assert_eq!(drain_trash(c, true).unwrap().removed_entries, 0);
    r["retain_until_ms"] = 1.into();
    save(&p, &r);
    assert_eq!(drain_trash(c, true).unwrap().removed_entries, 1);
    assert!(ext.join("safe").exists());
    assert_eq!(fs::read_link(c.join("sub/hydrated_link")).unwrap(), ext);
}
#[test]
fn bounded_ledger_under_32k_staged_crash_recovery_and_owned_container_exdev() {
    let t = tempfile::tempdir().unwrap();
    let common = t.path().canonicalize().unwrap();
    let c = &common;
    let wt = c.join("wt");
    let repo = init(&wt);
    for i in 0..2000 {
        let name = if cfg!(unix) {
            format!("quoted-\"-\n-{i}-long-name")
        } else {
            format!("long-name-for-budget-{i}")
        };
        fs::write(wt.join(name), []).unwrap();
    }
    let plan = inspect_worktree_before_trash(&repo, &wt, &[]).unwrap();
    let mut opts = TrashStageOptions {
        force_exdev_for_test: true,
        plan: Some(plan),
        ..Default::default()
    };
    let def = stage_worktree_deferred(c, &wt, "big", &opts).unwrap();
    let p = record(c, def.id());
    let container = c.join(".vwt-trash").join(def.id());
    assert_eq!(def.staged.staged_path, container.join("payload"));
    assert!(container.join("owner.json").is_file());
    assert!(fs::metadata(&p).unwrap().len() < 32768);
    assert_eq!(read(&p)["preserved_outside_git_total"], 2000);
    assert_eq!(recover_crashed_staged_trash(c, 0).unwrap(), 0);
    assert_eq!(read(&p)["phase"], "staged");
    let staged = publish_staged_trash_ready(c, def).unwrap();
    assert!(staged.staged_path.exists());
    assert_eq!(drain_trash(c, true).unwrap().removed_entries, 0);
    let summary = trash_empty(c, true, false).unwrap();
    assert_eq!(summary["removed_entries"], 1);
    assert!(summary["observed_free_space_delta"].is_null());
    assert!(!container.exists());
    let mut legacy = read(&p);
    legacy.as_object_mut().unwrap().retain(|k, _| {
        matches!(
            k.as_str(),
            "id" | "source" | "identity" | "phase" | "logical" | "error"
        )
    });
    save(&p, &legacy);
    assert_eq!(trash_status(c).unwrap()[0]["record_schema"], 0);
    opts.plan = None;
    opts.retention = None;
    fs::create_dir(&wt).unwrap();
    let def = stage_worktree_deferred(c, &wt, "immediate", &opts).unwrap();
    assert!(def.staged.staged_path.starts_with(c.join(".vwt-trash")));
    let s = publish_staged_trash_ready(c, def).unwrap();
    assert!(s.staged_path.exists());
    assert_eq!(drain_trash(c, true).unwrap().removed_entries, 1);
    opts.force_exdev_for_test = false;
    opts.fail_publish_ready_for_test = true;
    fs::create_dir(&wt).unwrap();
    assert!(stage_worktree_with_options(c, &wt, "crash", &opts).is_err());
    assert!(!wt.exists());
    assert_eq!(recover_crashed_staged_trash(c, 0).unwrap(), 1);
    assert_eq!(drain_trash(c, true).unwrap().removed_entries, 1);
    fs::create_dir(&wt).unwrap();
    opts.fail_publish_ready_for_test = false;
    let def = stage_worktree_deferred(c, &wt, "lost", &opts).unwrap();
    let id = def.id().to_owned();
    let payload = def.staged.staged_path.clone();
    drop(def);
    let p = record(c, &id);
    let mut r = read(&p);
    r["created_at_ms"] = 1.into();
    save(&p, &r);
    assert_eq!(recover_crashed_staged_trash(c, 0).unwrap(), 0);
    assert_eq!(drain_trash(c, true).unwrap().removed_entries, 0);
    assert_eq!(read(&p)["phase"], "staged");
    assert_eq!(read(&p)["awaiting_git_detach"], true);
    assert!(payload.exists());
}
