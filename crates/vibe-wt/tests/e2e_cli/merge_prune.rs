#![deny(unsafe_code)]
use super::*;
#[test]
fn e2e_remove_all_six_gates_backup_ref_and_nofollow_trash_drain() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let xdg = tmp.path().join("xdg");
    let repo = tmp.path().join("saferepo");
    init_std_repo(&repo);

    // Gate 3: Main worktree guard (--force NEVER skips)
    let rm_main = run_vwt(&repo, &xdg, &["remove", "--force", "--foreground"], &[]);
    assert!(!rm_main.status.success());
    assert!(String::from_utf8_lossy(&rm_main.stderr).contains("main-worktree"));

    // Create linked worktree `feat-gates`
    let sw = run_vwt(&repo, &xdg, &["switch", "-c", "feat-gates", "--json"], &[]);
    assert!(sw.status.success());
    let wt = PathBuf::from(
        serde_json::from_slice::<Value>(&sw.stdout).unwrap()["target_path"]
            .as_str()
            .unwrap(),
    );

    // Gate 2: Locked on disk (--force NEVER overrides!)
    run_git(&repo, &["worktree", "lock", &wt.to_string_lossy()]);
    let rm_locked = run_vwt(
        &repo,
        &xdg,
        &["remove", "feat-gates", "--force", "--foreground"],
        &[],
    );
    assert!(!rm_locked.status.success());
    assert!(String::from_utf8_lossy(&rm_locked.stderr).contains("locked"));
    run_git(&repo, &["worktree", "unlock", &wt.to_string_lossy()]);

    // Gate 4: Nested worktree guard (--force NEVER skips!)
    let nested_path = wt.join("inner-wt");
    run_git(
        &repo,
        &[
            "worktree",
            "add",
            "-b",
            "nested-br",
            &nested_path.to_string_lossy(),
            "main",
        ],
    );
    let rm_nested = run_vwt(
        &repo,
        &xdg,
        &["remove", "feat-gates", "--force", "--foreground"],
        &[],
    );
    assert!(!rm_nested.status.success());
    assert!(String::from_utf8_lossy(&rm_nested.stderr).contains("nested-worktree"));
    // Remove inner worktree cleanly first
    let rm_inner = run_vwt(&repo, &xdg, &["remove", "nested-br", "--foreground"], &[]);
    assert!(
        rm_inner.status.success(),
        "{}",
        String::from_utf8_lossy(&rm_inner.stderr)
    );

    // Gate 1: Ownership backlink (--force NEVER skips!)
    let gitdir_line = fs::read_to_string(wt.join(".git")).expect("read .git");
    let admin_dir = PathBuf::from(gitdir_line.trim().strip_prefix("gitdir: ").unwrap());
    let orig_backlink = fs::read_to_string(admin_dir.join("gitdir")).expect("read backlink");
    fs::write(admin_dir.join("gitdir"), "/some/other/worktree/.git\n").expect("corrupt backlink");
    let rm_bad_link = run_vwt(
        &repo,
        &xdg,
        &["remove", "feat-gates", "--force", "--foreground"],
        &[],
    );
    assert!(!rm_bad_link.status.success());
    assert!(String::from_utf8_lossy(&rm_bad_link.stderr).contains("ownership-backlink"));
    fs::write(admin_dir.join("gitdir"), &orig_backlink).expect("restore backlink");

    // Gate 6 + No-Follow Trash Drain (Gate F P1-2!):
    // Create dirty untracked file, a read-only 0o555 subdir, AND a symlink to an external precious directory!
    fs::write(wt.join("wip.txt"), "uncommitted-gold\n").expect("write dirty file");

    let external_precious = tmp.path().join("external-precious");
    fs::create_dir_all(&external_precious).expect("mkdir precious");
    fs::write(external_precious.join("treasure.txt"), "DO NOT DELETE").expect("write treasure");

    #[cfg(unix)]
    {
        use std::os::unix::fs::{PermissionsExt, symlink};
        symlink(&external_precious, wt.join("linked-external")).expect("create symlink");
        let ro_dir = wt.join("ro-dir");
        fs::create_dir_all(&ro_dir).expect("mkdir ro-dir");
        fs::write(ro_dir.join("locked-file.txt"), "x").expect("write ro file");
        fs::set_permissions(&ro_dir, fs::Permissions::from_mode(0o555)).expect("chmod 555");
    }

    // Without --force, Gate 6 refuses dirty worktree
    let rm_dirty = run_vwt(&repo, &xdg, &["remove", "feat-gates", "--foreground"], &[]);
    assert!(!rm_dirty.status.success());
    assert!(String::from_utf8_lossy(&rm_dirty.stderr).contains("uncommitted changes"));

    // With --force, creates recoverable `refs/vwt/backup/feat-gates`, drains via no-follow, and preserves external_precious!
    let subdir = wt.join("remove-from-here");
    fs::create_dir(&subdir).unwrap();
    let rm_force = run_vwt(
        &subdir,
        &xdg,
        &["remove", "feat-gates", "--force", "--foreground", "--json"],
        &[],
    );
    assert!(!rm_force.status.success());
    assert!(String::from_utf8_lossy(&rm_force.stderr).contains("current-worktree"));
    assert!(wt.is_dir() && admin_dir.is_dir());
    assert_eq!(fs::read(wt.join("wip.txt")).unwrap(), b"uncommitted-gold\n");
    let rm_force = run_vwt(
        &repo,
        &xdg,
        &["remove", "feat-gates", "--force", "--foreground", "--json"],
        &[],
    );
    assert!(
        rm_force.status.success(),
        "{}",
        String::from_utf8_lossy(&rm_force.stderr)
    );
    let rm_json: Value = serde_json::from_slice(&rm_force.stdout).expect("parse rm json");
    let backup_ref = rm_json["backup_ref"].as_str().expect("backup_ref");
    assert!(backup_ref.starts_with("refs/vwt/backup/feat-gates/"));
    assert_eq!(rm_json["reclaimed_slot"], 1);
    assert!(!wt.exists());
    assert!(!admin_dir.exists());

    // Verify backup commit contains exact uncommitted file content
    let recovered = run_git(&repo, &["show", &format!("{backup_ref}:wip.txt")]);
    assert_eq!(recovered, "uncommitted-gold");

    // Verify external symlink target directory was NOT touched by trash drain!
    assert_eq!(
        fs::read_to_string(external_precious.join("treasure.txt")).expect("treasure intact"),
        "DO NOT DELETE"
    );

    // Gate 5: Default branch guard on a bare repo linked worktree holding `main`
    let bare_root = tmp.path().join("bare-gate5");
    let bare = bare_root.join(".bare");
    fs::create_dir_all(&bare_root).unwrap();
    run_git(
        &bare_root,
        &["init", "--bare", "-q", &bare.to_string_lossy()],
    );
    run_git(&repo, &["remote", "add", "b5", &bare.to_string_lossy()]);
    run_git(&repo, &["push", "-q", "b5", "main"]);
    run_git(&bare, &["symbolic-ref", "HEAD", "refs/heads/main"]);
    let sw_b5 = run_vwt(&bare, &xdg, &["switch", "main", "--json"], &[]);
    assert!(sw_b5.status.success());
    let rm_def_blocked = run_vwt(&bare, &xdg, &["remove", "main", "--foreground"], &[]);
    assert!(!rm_def_blocked.status.success());
    assert!(String::from_utf8_lossy(&rm_def_blocked.stderr).contains("default-branch"));
    let rm_force = run_vwt(&bare, &xdg, &["remove", "main", "-D", "--foreground"], &[]);
    assert!(!rm_force.status.success());
    let err = String::from_utf8_lossy(&rm_force.stderr);
    assert!(err.contains("branch-delete"));
    assert!(err.contains("bare repository HEAD points to it"));
    let rm_def_ok = run_vwt(
        &bare,
        &xdg,
        &["remove", "main", "--keep-branch", "--foreground"],
        &[],
    );
    assert!(rm_def_ok.status.success());

    // Direct test of single-drain serialization lock (`trash.lock`) and root symlink no-follow
    let lock_path = trash_lock_path(&repo.join(".git"));
    fs::create_dir_all(lock_path.parent().unwrap()).unwrap();
    let held = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(&lock_path)
        .unwrap();
    held.lock().unwrap();
    let non_blocking = drain_trash(&repo.join(".git"), false).expect("non-blocking drain");
    assert!(non_blocking.already_running);
    held.unlock().unwrap();

    let root_link = tmp.path().join("root-link");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&external_precious, &root_link).unwrap();
    #[cfg(windows)]
    vibe_reflink::create_dir_junction(&root_link, &external_precious).unwrap();
    remove_tree_nofollow(&root_link).expect("unlink root directory link");
    assert!(fs::symlink_metadata(&root_link).is_err());
    assert!(external_precious.join("treasure.txt").exists());
}

#[test]
fn e2e_prune_squash_merge_min_age_and_slot_reclamation() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let xdg = tmp.path().join("xdg");
    let repo = tmp.path().join("prunerepo");
    init_std_repo(&repo);

    // Create worktree `feat-sq`, commit work, then squash-merge it into `main`
    let sw = run_vwt(&repo, &xdg, &["switch", "-c", "feat-sq", "--json"], &[]);
    assert!(sw.status.success());
    let wt_sq = PathBuf::from(
        serde_json::from_slice::<Value>(&sw.stdout).unwrap()["target_path"]
            .as_str()
            .unwrap(),
    );
    commit_file(&wt_sq, "feature.rs", "pub fn ok() {}\n", "feat commit 1");
    commit_file(&wt_sq, "feature2.rs", "pub fn ok2() {}\n", "feat commit 2");

    // Squash-merge into main (different commit OID, not an ancestor — tests 6-tier integration!)
    run_git(&repo, &["merge", "--squash", "feat-sq"]);
    run_git(&repo, &["commit", "-q", "-m", "squash feat-sq"]);

    // Default `--min-age 1d` skips freshly created worktree
    let skipped = run_vwt(&repo, &xdg, &["prune", "--json"], &[]);
    assert!(skipped.status.success());
    let skip_json: Value = serde_json::from_slice(&skipped.stdout).unwrap();
    assert_eq!(skip_json["candidates"].as_array().unwrap().len(), 0);
    assert_eq!(skip_json["skipped"].as_array().unwrap().len(), 1);
    assert!(wt_sq.exists());

    // `--min-age 0s --dry-run` detects squash-merged candidate without deleting
    let dry = run_vwt(
        &repo,
        &xdg,
        &["prune", "--min-age", "0s", "--dry-run", "--json"],
        &[],
    );
    assert!(dry.status.success());
    let dry_json: Value = serde_json::from_slice(&dry.stdout).unwrap();
    assert_eq!(dry_json["candidates"].as_array().unwrap().len(), 1);
    assert_eq!(dry_json["candidates"][0]["removed"], false);
    assert!(wt_sq.exists());

    // Prune the equivalent checkout and reclaim its slot, retaining unmerged commits.
    let applied = run_vwt(
        &repo,
        &xdg,
        &["prune", "--min-age", "0s", "--foreground", "--json"],
        &[],
    );
    assert!(
        applied.status.success(),
        "{}",
        String::from_utf8_lossy(&applied.stderr)
    );
    let app_json: Value = serde_json::from_slice(&applied.stdout).unwrap();
    assert_eq!(app_json["candidates"][0]["removed"], true);
    assert_eq!(app_json["candidates"][0]["reclaimed_slot"], 1);
    assert!(!wt_sq.exists());
    assert!(!run_git(&repo, &["rev-parse", "refs/heads/feat-sq"]).is_empty());
}

#[test]
fn e2e_merge_ff_rebase_squash_and_target_sync() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let xdg = tmp.path().join("xdg");
    let repo = tmp.path().join("mergerepo");
    init_std_repo(&repo);

    // 1. Clean fast-forward merge advances `main`, syncs primary worktree, and removes linked wt
    let sw1 = run_vwt(&repo, &xdg, &["switch", "-c", "feat-ff", "--json"], &[]);
    assert!(sw1.status.success());
    let wt1 = PathBuf::from(
        serde_json::from_slice::<Value>(&sw1.stdout).unwrap()["target_path"]
            .as_str()
            .unwrap(),
    );
    commit_file(&wt1, "ff.txt", "fast-forward\n", "add ff.txt");

    // Overlapping dirty file in target worktree MUST refuse before advancing ref
    fs::write(repo.join("ff.txt"), "conflict\n").expect("write overlapping dirty");
    let refused = run_vwt(&wt1, &xdg, &["merge", "--foreground"], &[]);
    assert!(!refused.status.success());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("overlapping"));
    fs::remove_file(repo.join("ff.txt")).unwrap();

    let m1 = run_vwt(&wt1, &xdg, &["merge", "--foreground", "--json"], &[]);
    assert!(
        m1.status.success(),
        "{}",
        String::from_utf8_lossy(&m1.stderr)
    );
    let m1_json: Value = serde_json::from_slice(&m1.stdout).unwrap();
    assert_eq!(m1_json["worktree_removed"], true);
    assert_eq!(
        fs::read_to_string(repo.join("ff.txt")).expect("target synced"),
        "fast-forward\n"
    );
    assert!(!wt1.exists());

    // 2. `--rebase` when main moved ahead
    let sw2 = run_vwt(&repo, &xdg, &["switch", "-c", "feat-rb", "--json"], &[]);
    assert!(sw2.status.success());
    let wt2 = PathBuf::from(
        serde_json::from_slice::<Value>(&sw2.stdout).unwrap()["target_path"]
            .as_str()
            .unwrap(),
    );
    commit_file(&repo, "main-side.txt", "main\n", "main advance");
    commit_file(&wt2, "rb-side.txt", "rebased\n", "branch work");

    let m2 = run_vwt(
        &wt2,
        &xdg,
        &["merge", "--rebase", "--keep", "--foreground", "--json"],
        &[],
    );
    assert!(
        m2.status.success(),
        "{}",
        String::from_utf8_lossy(&m2.stderr)
    );
    let m2_json: Value = serde_json::from_slice(&m2.stdout).unwrap();
    assert_eq!(m2_json["rebased"], true);
    assert_eq!(m2_json["worktree_removed"], false);
    assert!(wt2.exists());
    assert_eq!(
        fs::read_to_string(repo.join("rb-side.txt")).expect("rb synced"),
        "rebased\n"
    );

    // 3. `--squash` with uncommitted changes records `refs/vwt/backup/<branch>` and squashes into 1 commit
    let sw3 = run_vwt(&repo, &xdg, &["switch", "-c", "feat-sq-m", "--json"], &[]);
    assert!(sw3.status.success());
    let wt3 = PathBuf::from(
        serde_json::from_slice::<Value>(&sw3.stdout).unwrap()["target_path"]
            .as_str()
            .unwrap(),
    );
    commit_file(&wt3, "sq1.txt", "one\n", "c1");
    fs::write(wt3.join("sq2.txt"), "two-dirty\n").expect("dirty file");

    let m3 = run_vwt(
        &wt3,
        &xdg,
        &[
            "merge",
            "--squash",
            "-m",
            "feat: squashed work",
            "--foreground",
            "--json",
        ],
        &[],
    );
    assert!(
        m3.status.success(),
        "{}",
        String::from_utf8_lossy(&m3.stderr)
    );
    let m3_json: Value = serde_json::from_slice(&m3.stdout).unwrap();
    assert_eq!(m3_json["squashed"], true);
    assert!(
        m3_json["backup_ref"]
            .as_str()
            .unwrap()
            .starts_with("refs/vwt/backup/feat-sq-m/")
    );
    assert_eq!(
        fs::read_to_string(repo.join("sq2.txt")).expect("sq2 synced"),
        "two-dirty\n"
    );
}

#[test]
fn e2e_hooks_approval_fail_closed_ephemeral_yes_and_inspect_commands() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let xdg = tmp.path().join("xdg");
    let repo1 = tmp.path().join("repo-one");
    let repo2 = tmp.path().join("repo-two");
    init_std_repo(&repo1);
    init_std_repo(&repo2);

    let hook_marker = tmp.path().join("hook-ran.txt");
    #[cfg(not(windows))]
    let hook_cmd = r#"printf '%s|%s' "$VWT_HOOK_PHASE" "${GIT_DIR:-SCRUBBED}" > ../hook-ran.txt"#;
    #[cfg(windows)]
    let hook_cmd = r"if not defined GIT_DIR echo %VWT_HOOK_PHASE%^|SCRUBBED>..\hook-ran.txt";
    let toml_body = format!(
        "[hooks]\npost_init = [{}]\n",
        serde_json::to_string(hook_cmd).unwrap()
    );
    commit_file(&repo1, ".vwt.toml", &toml_body, "add hook");

    // 1. Non-TTY unapproved hook MUST fail closed!
    let refused = run_vwt(&repo1, &xdg, &["init"], &[]);
    assert!(!refused.status.success());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("unapproved"));
    assert!(!hook_marker.exists());

    // 2. Ephemeral `--yes` succeeds AND NEVER writes `approvals.toml`!
    let yes_run = run_vwt(
        &repo1,
        &xdg,
        &["--yes", "init"],
        &[("GIT_DIR", "/bogus/git-dir")],
    );
    assert!(
        yes_run.status.success(),
        "{}",
        String::from_utf8_lossy(&yes_run.stderr)
    );
    assert_eq!(
        fs::read_to_string(&hook_marker)
            .expect("hook marker")
            .trim_end_matches(['\r', '\n']),
        "post-init|SCRUBBED"
    );
    assert!(!xdg.join("vwt/approvals.toml").exists());
    assert!(!xdg.join(".vibe/settings.toml").exists());

    // 3. `vwt approvals add` persists approval -> subsequent non-TTY `vwt init` runs without `--yes`!
    fs::remove_file(&hook_marker).unwrap();
    let add = run_vwt(&repo1, &xdg, &["approvals", "add", "--json"], &[]);
    assert!(add.status.success());
    assert!(!xdg.join("vwt/approvals.toml").exists());
    assert!(
        fs::read_to_string(xdg.join(".vibe/settings.toml"))
            .unwrap()
            .contains("[agents.repo.hook_trust_approvals]")
    );
    let approved_run = run_vwt(&repo1, &xdg, &["init"], &[]);
    assert!(
        approved_run.status.success(),
        "{}",
        String::from_utf8_lossy(&approved_run.stderr)
    );
    assert!(hook_marker.exists());

    // Register second repo + create a feature branch in repo1 to inspect `list --all`, `df`, `for-each`, `shell-init`
    assert!(run_vwt(&repo2, &xdg, &["init"], &[]).status.success());
    assert!(
        run_vwt(&repo1, &xdg, &["switch", "-c", "feat-inspect"], &[])
            .status
            .success()
    );

    let list_all = run_vwt(&repo1, &xdg, &["list", "--all", "--json"], &[]);
    assert!(list_all.status.success());
    let list_json: Value = serde_json::from_slice(&list_all.stdout).expect("list json");
    assert_eq!(list_json["all_repos"], true);
    assert!(list_json["worktrees"].as_array().unwrap().len() >= 3);
    // Verify `Tri` behavior: default-branch entry omits `integration`, linked feature entry includes it
    let wts = list_json["worktrees"].as_array().unwrap();
    let main_entry = wts
        .iter()
        .find(|w| w["repo_name"] == "repo-one" && w["branch"] == "main")
        .unwrap();
    assert!(main_entry.get("integration").is_none());
    let feat_entry = wts
        .iter()
        .find(|w| w["repo_name"] == "repo-one" && w["branch"] == "feat-inspect")
        .unwrap();
    assert_eq!(feat_entry["integration"], "same-commit");

    let df = run_vwt(&repo1, &xdg, &["df", "--all", "--json"], &[]);
    assert!(df.status.success());
    let df_json: Value = serde_json::from_slice(&df.stdout).expect("df json");
    assert!(df_json["total_apparent_bytes"].as_u64().unwrap() > 0);

    // `for-each`: direct argv with JSON context on stdin + scrubbed GIT_DIR
    let fe_out = tmp.path().join("foreach.jsonl");
    #[cfg(not(windows))]
    let (shell, flag, script) = ("sh", "-c", r#"{ cat; echo; } >> "$TEST_MARKER""#);
    #[cfg(windows)]
    let (shell, flag, script) = (
        "powershell",
        "-Command",
        "[IO.File]::AppendAllText($env:TEST_MARKER, ([Console]::In.ReadToEnd() + [Environment]::NewLine))",
    );
    let fe = run_vwt(
        &repo1,
        &xdg,
        &["for-each", "--json", "--", shell, flag, script],
        &[
            ("GIT_DIR", "/bogus/git-dir"),
            ("TEST_MARKER", fe_out.to_str().unwrap()),
        ],
    );
    assert!(
        fe.status.success(),
        "{}",
        String::from_utf8_lossy(&fe.stderr)
    );
    let lines: Vec<Value> = fs::read_to_string(&fe_out)
        .expect("read foreach stdin captures")
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).expect("valid json stdin"))
        .collect();
    assert_eq!(lines.len(), 2);

    // `shell-init` for all 4 shells
    for shell in ["bash", "zsh", "fish", "pwsh"] {
        let out = run_vwt(&repo1, &xdg, &["shell-init", shell], &[]);
        assert!(out.status.success());
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(!text.contains("eval"), "{shell} wrapper must not use eval");
        if shell == "pwsh" {
            assert!(!text.contains("[CmdletBinding()]"));
            assert!(text.contains("Set-Location -LiteralPath"));
            assert!(text.contains("$global:LASTEXITCODE"));
        } else {
            assert!(text.contains("builtin cd --"));
        }
    }
}
