#[path = "e2e_cli/doctor.rs"]
mod doctor;

use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;
use vibe_wt::git::canonicalize_with_parents;
use vibe_wt::ops_trash::{drain_trash, remove_tree_nofollow, trash_lock_path};

fn vwt_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_vwt"))
}

fn run_git(cwd: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(cwd)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_COMMON_DIR")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_OBJECT_DIRECTORY")
        .args(args)
        .output()
        .expect("spawn git");
    assert!(
        out.status.success(),
        "git {:?} failed in {}:\nstdout: {}\nstderr: {}",
        args,
        cwd.display(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

fn run_vwt(cwd: &Path, xdg: &Path, args: &[&str], extra_env: &[(&str, &str)]) -> Output {
    let mut cmd = Command::new(vwt_bin());
    cmd.current_dir(cwd)
        .env("XDG_CONFIG_HOME", xdg)
        .env("HOME", xdg)
        .env_remove("VWT_CONFIG_PATH")
        .env_remove("VWT_DIRECTIVE_CD_FILE")
        .env_remove("VWT_SHELL_CWD")
        .args(args);
    for (k, v) in extra_env {
        cmd.env(k, v);
    }
    cmd.output().expect("spawn vwt")
}

fn init_std_repo(dir: &Path) {
    fs::create_dir_all(dir).expect("mkdir repo");
    run_git(dir, &["init", "-q", "-b", "main"]);
    run_git(dir, &["config", "user.email", "dev@example.com"]);
    run_git(dir, &["config", "user.name", "Dev"]);
    run_git(dir, &["config", "core.autocrlf", "false"]);
    fs::write(dir.join("README.md"), "root\n").expect("write README");
    run_git(dir, &["add", "README.md"]);
    run_git(dir, &["commit", "-q", "-m", "initial"]);
}

fn commit_file(repo: &Path, rel: &str, content: &str, msg: &str) {
    let full = repo.join(rel);
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent).expect("mkdir parent");
    }
    fs::write(&full, content).expect("write file");
    run_git(repo, &["add", rel]);
    run_git(repo, &["commit", "-q", "-m", msg]);
}

#[test]
fn e2e_external_orca_init_and_hidden_bare_repo() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let xdg = tmp.path().join("xdg");

    // 1. Standard repo + Orca-style externally created worktree (`git worktree add` -> `vwt init`)
    let repo = tmp.path().join("alpha");
    init_std_repo(&repo);
    fs::write(repo.join(".gitignore"), ".env\ncache/\n.env.vwt\n").expect("gitignore");
    fs::write(repo.join(".worktreeinclude"), ".env\ncache/\n").expect("wtinclude");
    commit_file(&repo, "app.txt", "v1\n", "add config");
    run_git(&repo, &["add", ".gitignore", ".worktreeinclude"]);
    run_git(&repo, &["commit", "-q", "-m", "add ignore rules"]);
    fs::write(repo.join(".env"), "SECRET=1\n").expect("write .env");
    fs::create_dir_all(repo.join("cache")).expect("mkdir cache");
    fs::write(repo.join("cache/item.bin"), "cached").expect("write cache item");

    let ext_wt = tmp.path().join("orca-ext-wt");
    run_git(
        &repo,
        &[
            "worktree",
            "add",
            "-b",
            "orca-feat",
            &ext_wt.to_string_lossy(),
            "main",
        ],
    );

    // Dry-run previews without creating `.env.vwt`
    let dry = run_vwt(&ext_wt, &xdg, &["init", "--dry-run", "--json"], &[]);
    assert!(
        dry.status.success(),
        "{}",
        String::from_utf8_lossy(&dry.stderr)
    );
    let dry_json: Value = serde_json::from_slice(&dry.stdout).expect("parse dry json");
    assert_eq!(dry_json["dry_run"], true);
    assert_eq!(dry_json["slot"], 1);
    assert!(!ext_wt.join(".env.vwt").exists());

    // Real init allocates slot 1, writes `.env.vwt`, and hydrates `.env` + `cache/item.bin`
    let init = run_vwt(&ext_wt, &xdg, &["init", "--json"], &[]);
    assert!(
        init.status.success(),
        "{}",
        String::from_utf8_lossy(&init.stderr)
    );
    let init_json: Value = serde_json::from_slice(&init.stdout).expect("parse init json");
    assert_eq!(init_json["slot"], 1);
    assert_eq!(init_json["port_offset"], 100);
    assert!(
        fs::read_to_string(ext_wt.join(".env.vwt"))
            .expect("read .env.vwt")
            .contains("VWT_SLOT=1\n")
    );
    assert_eq!(
        fs::read_to_string(ext_wt.join(".env")).expect("hydrated .env"),
        "SECRET=1\n"
    );
    assert_eq!(
        fs::read_to_string(ext_wt.join("cache/item.bin")).expect("hydrated cache"),
        "cached"
    );

    // 2. Hidden `.bare/` repository: `vwt switch -c feat` places worktree at `container/feat` (NOT `.bare.feat`)
    let seed = tmp.path().join("seed");
    init_std_repo(&seed);
    commit_file(&seed, ".vwt.toml", "port_stride = 200\n", "bare vwt.toml");

    let bare_container = tmp.path().join("myproject");
    let bare_dir = bare_container.join(".bare");
    fs::create_dir_all(&bare_container).expect("mkdir bare container");
    run_git(
        &bare_container,
        &["init", "--bare", "-q", &bare_dir.to_string_lossy()],
    );
    run_git(
        &seed,
        &["remote", "add", "origin", &bare_dir.to_string_lossy()],
    );
    run_git(&seed, &["push", "-q", "origin", "main"]);
    run_git(&bare_dir, &["symbolic-ref", "HEAD", "refs/heads/main"]);

    let sw = run_vwt(
        &bare_dir,
        &xdg,
        &["switch", "-c", "feat-bare", "--base", "main", "--json"],
        &[],
    );
    assert!(
        sw.status.success(),
        "bare switch failed: {}",
        String::from_utf8_lossy(&sw.stderr)
    );
    let sw_json: Value = serde_json::from_slice(&sw.stdout).expect("parse bare switch json");
    let expected_bare_wt = canonicalize_with_parents(&bare_container.join("feat-bare"));
    assert_eq!(
        PathBuf::from(sw_json["target_path"].as_str().expect("target_path")),
        expected_bare_wt
    );
    assert!(
        fs::read_to_string(expected_bare_wt.join(".env.vwt"))
            .expect("bare .env.vwt")
            .contains("VWT_PORT_OFFSET=200\n")
    );
}

#[test]
fn e2e_switch_shorthands_clobber_overlap_and_execute_cd() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let xdg = tmp.path().join("xdg");
    let repo = tmp.path().join("demo");
    init_std_repo(&repo);
    fs::create_dir_all(repo.join("sub/dir")).expect("mkdir sub");
    commit_file(&repo, "sub/dir/keep.txt", "ok\n", "add sub");

    let cd_file = tmp.path().join("cd.directive");
    let cd_str = cd_file.to_string_lossy().into_owned();

    // Create worktree `feat-a` with trailing slash stripped & subdir preserved via VWT_SHELL_CWD
    let shell_cwd = repo.join("sub/dir");
    let shell_cwd_str = shell_cwd.to_string_lossy().into_owned();
    let sw_create = run_vwt(
        &repo,
        &xdg,
        &["switch", "-c", "feat-a/", "--base", "main", "--json"],
        &[
            ("VWT_DIRECTIVE_CD_FILE", &cd_str),
            ("VWT_SHELL_CWD", &shell_cwd_str),
        ],
    );
    assert!(
        sw_create.status.success(),
        "{}",
        String::from_utf8_lossy(&sw_create.stderr)
    );
    let sw_json: Value = serde_json::from_slice(&sw_create.stdout).expect("parse switch json");
    let wt_a = PathBuf::from(sw_json["target_path"].as_str().expect("target_path"));
    assert!(wt_a.exists());
    let cd_written = fs::read_to_string(&cd_file).expect("read cd file");
    assert!(
        Path::new(&cd_written).ends_with("sub/dir"),
        "expected preserved subdir in CD directive, got `{cd_written}`"
    );

    // `@` stays on current worktree, `^` switches to default branch, `-` switches back
    let sw_at = run_vwt(&wt_a, &xdg, &["switch", "@", "--json"], &[]);
    assert!(sw_at.status.success());
    let at_json: Value = serde_json::from_slice(&sw_at.stdout).expect("at json");
    assert_eq!(
        PathBuf::from(at_json["target_path"].as_str().unwrap()),
        wt_a
    );

    let sw_caret = run_vwt(&wt_a, &xdg, &["switch", "^", "--json"], &[]);
    assert!(sw_caret.status.success());
    let caret_json: Value = serde_json::from_slice(&sw_caret.stdout).expect("caret json");
    assert_eq!(
        PathBuf::from(caret_json["target_path"].as_str().unwrap()),
        canonicalize_with_parents(&repo)
    );

    let sw_dash = run_vwt(&repo, &xdg, &["switch", "-", "--json"], &[]);
    assert!(sw_dash.status.success());
    let dash_json: Value = serde_json::from_slice(&sw_dash.stdout).expect("dash json");
    assert_eq!(
        PathBuf::from(dash_json["target_path"].as_str().unwrap()),
        wt_a
    );

    // `--path` refuses overlapping `git_common_dir` or existing worktrees
    let bad_path = repo.join(".git/inside");
    let overlap = run_vwt(
        &repo,
        &xdg,
        &[
            "switch",
            "-c",
            "bad-overlap",
            "--path",
            &bad_path.to_string_lossy(),
        ],
        &[],
    );
    assert!(!overlap.status.success());
    assert!(String::from_utf8_lossy(&overlap.stderr).contains("overlaps"));

    // `--clobber` atomically renames blocking non-worktree directory to `<path>.bak.<ts>` (never deletes!)
    let blocked = tmp.path().join("clobber-target");
    fs::create_dir_all(&blocked).expect("mkdir blocked");
    fs::write(blocked.join("keep.me"), "precious").expect("write precious");
    let clobber = run_vwt(
        &repo,
        &xdg,
        &[
            "switch",
            "-c",
            "clobber-br",
            "--path",
            &blocked.to_string_lossy(),
            "--clobber",
            "--json",
        ],
        &[],
    );
    assert!(
        clobber.status.success(),
        "{}",
        String::from_utf8_lossy(&clobber.stderr)
    );
    let clob_json: Value = serde_json::from_slice(&clobber.stdout).expect("clob json");
    let backup = PathBuf::from(
        clob_json["clobbered_backup"]
            .as_str()
            .expect("clobbered_backup"),
    );
    assert!(backup.to_string_lossy().contains(".bak."));
    assert_eq!(
        fs::read_to_string(backup.join("keep.me")).expect("backup preserved"),
        "precious"
    );

    // `-x` executes directly inside target worktree with scrubbed GIT_DIR; if child removes target, CD directive is withdrawn!
    let marker = tmp.path().join("exec-out.txt");
    #[cfg(not(windows))]
    let (shell, flag, script) = (
        "sh",
        "-c",
        r#"printf '%s|%s' "$PWD" "${GIT_DIR:-SCRUBBED}" > "$TEST_MARKER""#,
    );
    #[cfg(windows)]
    let (shell, flag, script) = (
        "powershell",
        "-Command",
        "if (Test-Path Env:GIT_DIR) { exit 1 }; [IO.File]::WriteAllText($env:TEST_MARKER, ($PWD.Path + '|SCRUBBED'))",
    );
    let sw_exec = run_vwt(
        &repo,
        &xdg,
        &["switch", "feat-a", "-x", shell, "--", flag, script],
        &[
            ("TEST_MARKER", marker.to_str().unwrap()),
            ("GIT_DIR", "/bogus/inherited/git-dir"),
            ("VWT_DIRECTIVE_CD_FILE", &cd_str),
        ],
    );
    assert!(
        sw_exec.status.success(),
        "{}",
        String::from_utf8_lossy(&sw_exec.stderr)
    );
    let exec_content = fs::read_to_string(&marker).expect("read exec marker");
    assert!(
        exec_content.ends_with("|SCRUBBED"),
        "expected scrubbed GIT_DIR, got `{exec_content}`"
    );
}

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

    // With --force, creates recoverable `refs/vwt-backup/feat-gates`, drains via no-follow, and preserves external_precious!
    let subdir = wt.join("remove-from-here");
    fs::create_dir(&subdir).unwrap();
    let rm_force = run_vwt(
        &subdir,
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
    assert_eq!(backup_ref, "refs/vwt-backup/feat-gates");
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

    // `--min-age 0s --foreground` prunes worktree, deletes branch, and reclaims slot 1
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

    // 3. `--squash` with uncommitted changes records `refs/vwt-backup/<branch>` and squashes into 1 commit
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
    assert_eq!(m3_json["backup_ref"], "refs/vwt-backup/feat-sq-m");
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

    // 3. `vwt approvals add` persists approval -> subsequent non-TTY `vwt init` runs without `--yes`!
    fs::remove_file(&hook_marker).unwrap();
    let add = run_vwt(&repo1, &xdg, &["approvals", "add", "--json"], &[]);
    assert!(add.status.success());
    assert!(xdg.join("vwt/approvals.toml").exists());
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
