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

#[path = "e2e_cli/merge_prune.rs"]
mod merge_prune;
