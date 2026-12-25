#![deny(unsafe_code)]
use std::{fs, path::Path, process::Command};
use vibe_agents::catalog::source::{base, includes};

fn git(root: &Path, args: &[&str]) -> std::process::Output {
    Command::new("git")
        .args(args)
        .current_dir(root)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .output()
        .unwrap()
}
fn checked(root: &Path, args: &[&str]) {
    let out = git(root, args);
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}
fn repo() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    checked(root.path(), &["init", "-q", "-b", "main"]);
    checked(
        root.path(),
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.test",
            "commit",
            "--allow-empty",
            "-qm",
            "initial",
        ],
    );
    root
}
fn resolve(root: &Path, name: &str) -> Result<String, String> {
    base(name, |args| {
        let out = git(root, args);
        match out.status.code() {
            Some(0) => Ok(Some(String::from_utf8(out.stdout).unwrap())),
            Some(1) => Ok(None),
            _ => Err(String::from_utf8_lossy(&out.stderr).into_owned()),
        }
    })
}
fn included(
    root: &Path,
    linked: &[std::path::PathBuf],
) -> Result<Vec<String>, vibe_agents::catalog::source::IncludeError> {
    includes(root, linked, |args| {
        let args: Vec<_> = args.iter().map(String::as_str).collect();
        let out = git(root, &args);
        if !out.status.success() && !(args[0] == "check-ignore" && out.status.code() == Some(1)) {
            return Err(std::io::Error::other(
                String::from_utf8_lossy(&out.stderr).into_owned(),
            ));
        }
        String::from_utf8(out.stdout).map_err(std::io::Error::other)
    })
}
fn write(root: &Path, file: &str, data: &str) {
    let path = root.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, data).unwrap();
}

#[test]
fn explicit_remote_ref_is_fetched_verified_and_missing_ref_refused() {
    let remote = repo();
    let local = repo();
    checked(
        local.path(),
        &["remote", "add", "upstream", remote.path().to_str().unwrap()],
    );
    assert_eq!(
        resolve(local.path(), "upstream/main").unwrap(),
        "refs/remotes/upstream/main"
    );
    checked(
        local.path(),
        &["show-ref", "--verify", "refs/remotes/upstream/main"],
    );
    assert!(
        resolve(local.path(), "upstream/missing")
            .unwrap_err()
            .contains("unknown base")
    );
    checked(
        local.path(),
        &["remote", "add", "fork", remote.path().to_str().unwrap()],
    );
    assert!(
        resolve(local.path(), "missing")
            .unwrap_err()
            .contains("fork/missing")
    );
    assert!(
        resolve(remote.path(), "missing")
            .unwrap_err()
            .contains("no remotes")
    );
    assert_eq!(resolve(remote.path(), "main").unwrap(), "main");
}

#[test]
fn ignored_directories_require_named_scope_but_node_modules_is_not_reserved() {
    let root = repo();
    let dir = root.path();
    write(dir, ".gitignore", "cache/\nnode_modules/\n*.log\n");
    for file in [
        "root.log",
        "cache/hidden.log",
        "node_modules/pkg/debug.log",
        "src/node_modules/normal.log",
    ] {
        write(dir, file, "data");
    }
    write(dir, ".worktreeinclude", "*.log\n");
    assert_eq!(included(dir, &[]).unwrap(), ["root.log"]);
    write(dir, "cache/selected.txt", "data");
    write(dir, ".worktreeinclude", "*.log\ncache/*.txt\n");
    assert_eq!(
        included(dir, &[]).unwrap(),
        ["cache/selected.txt", "root.log"]
    );
    write(dir, ".worktreeinclude", "node_modules/\ncache/hidden.log\n");
    assert_eq!(
        included(dir, &[]).unwrap(),
        ["node_modules/pkg/debug.log", "cache/hidden.log"]
    );
    write(dir, ".worktreeinclude", "**/node_modules/**\n");
    assert_eq!(
        included(dir, &[]).unwrap(),
        ["node_modules/pkg/debug.log", "src/node_modules/normal.log"]
    );
    write(dir, ".gitignore", "*.log\n");
    write(dir, ".worktreeinclude", "*.log\n");
    assert_eq!(included(dir, &[]).unwrap().len(), 4);
}

#[test]
fn broad_agent_scan_excludes_siblings_of_linked_worktree() {
    let root = repo();
    let dir = root.path();
    write(dir, ".gitignore", ".agent/\n");
    write(dir, ".agent/settings.json", "data");
    let linked = dir.join(".agent/worktrees/one");
    checked(
        dir,
        &["worktree", "add", "-b", "other", linked.to_str().unwrap()],
    );
    write(&linked, "secret", "data");
    write(dir, ".worktreeinclude", ".agent*\n");
    assert!(
        included(dir, std::slice::from_ref(&linked))
            .unwrap()
            .is_empty()
    );
    write(dir, ".worktreeinclude", ".agent/**\n");
    assert_eq!(
        included(dir, std::slice::from_ref(&linked)).unwrap(),
        [".agent/settings.json"]
    );
    #[cfg(unix)]
    {
        let alias = dir.join("alias");
        std::os::unix::fs::symlink(&linked, &alias).unwrap();
        assert_eq!(included(dir, &[alias]).unwrap(), [".agent/settings.json"]);
    }
}

#[test]
fn backslash_anchor_and_post_dedup_literal_limit_survive() {
    let root = repo();
    let dir = root.path();
    write(dir, ".gitignore", "*.log\nlast\n");
    for file in ["root.log", "sub/root.log", "last"] {
        write(dir, file, "data");
    }
    write(dir, ".worktreeinclude", ".\\root*\n");
    assert_eq!(included(dir, &[]).unwrap(), ["root.log"]);
    write(
        dir,
        ".worktreeinclude",
        &("root.log\n".repeat(1000) + "last\n"),
    );
    assert_eq!(included(dir, &[]).unwrap(), ["root.log", "last"]);
}

#[test]
fn pattern_errors_are_structured_and_preserve_resolved_literals() {
    let root = repo();
    let dir = root.path();
    write(dir, ".gitignore", "secret\n");
    write(dir, "secret", "data");
    write(dir, ".worktreeinclude", "secret\n*\0bad\n");
    let err = included(dir, &[]).unwrap_err();
    assert_eq!(err.phase, "patterns");
    assert_eq!(err.files, ["secret"]);
    assert_eq!(err.source.kind(), std::io::ErrorKind::InvalidInput);
    write(dir, ".worktreeinclude", "secret\n[broken*.log\n");
    assert_eq!(included(dir, &[]).unwrap_err().phase, "patterns");
    write(dir, ".worktreeinclude", "secret\n*.log\n");
    let err = includes(dir, &[], |args| {
        if args.iter().any(|a| a.starts_with("--exclude=")) {
            Err(std::io::Error::other("pattern evaluation failed"))
        } else {
            Ok("secret\0".into())
        }
    })
    .unwrap_err();
    assert_eq!(err.phase, "patterns");
    assert_eq!(err.files, ["secret"]);
    assert!(err.to_string().contains("pattern evaluation failed"));
}
