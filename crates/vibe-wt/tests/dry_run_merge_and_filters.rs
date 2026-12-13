use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, SystemTime},
};
use tempfile::tempdir;
fn snapshot_tree(root: &Path) -> (BTreeSet<PathBuf>, BTreeMap<PathBuf, Vec<u8>>) {
    let (mut dirs, mut files) = (BTreeSet::new(), BTreeMap::new());
    for entry in fs::read_dir(root).unwrap() {
        let p = entry.unwrap().path();
        if p.is_symlink() {
            files.insert(
                p.clone(),
                fs::read_link(p)
                    .unwrap()
                    .as_os_str()
                    .as_encoded_bytes()
                    .to_vec(),
            );
        } else if p.is_dir() {
            let (d, f) = snapshot_tree(&p);
            dirs.insert(p);
            dirs.extend(d);
            files.extend(f);
        } else {
            files.insert(p.clone(), fs::read(p).unwrap());
        }
    }
    (dirs, files)
}

fn git(dir: &Path, args: &str) {
    let out = Command::new("git")
        .current_dir(dir)
        .args(args.split_whitespace())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{args}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}
fn seed(root: &Path) -> (PathBuf, PathBuf) {
    let repo = root.join("repo");
    fs::create_dir(&repo).unwrap();
    for args in [
        "init -q -b main",
        "config user.name Test",
        "config user.email test@example.org",
        "commit --allow-empty -qm seed",
        "worktree add -qb feat/parent ../wt",
    ] {
        git(&repo, args)
    }
    (repo, root.join("wt"))
}
fn vwt(wt: &Path, args: &str, error: &str) -> Value {
    let root = wt.parent().unwrap();
    let before = snapshot_tree(root);
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_vwt"));
    if error.is_empty() {
        cmd.arg("--json");
    }
    let out = cmd
        .current_dir(wt)
        .env("XDG_CONFIG_HOME", root.join("xdg"))
        .env("VWT_DIRECTIVE_CD_FILE", root.join("cd"))
        .args(args.split_whitespace())
        .arg("--dry-run")
        .output()
        .unwrap();
    assert!(before == snapshot_tree(root), "writes: {args}");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success() == error.is_empty() && err.contains(error),
        "{args}: {err}"
    );
    if out.status.success() {
        serde_json::from_slice(&out.stdout).unwrap()
    } else {
        Value::Null
    }
}
#[test]
fn nonleaf_parent_survives_merge() {
    let tmp = tempdir().unwrap();
    let (_, wt) = seed(tmp.path());
    let out = Command::new(env!("CARGO_BIN_EXE_vwt"))
        .current_dir(&wt)
        .env("XDG_CONFIG_HOME", tmp.path().join("xdg"))
        .args([
            "--yes",
            "switch",
            "--child",
            "leaf",
            "--no-stash",
            "--no-init",
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let report = vwt(&wt, "merge", "");
    assert_eq!(report["would_remove_source_worktree"], false);
    assert!(
        report["preserved_reason"]
            .as_str()
            .unwrap()
            .contains("living children")
    );
}
#[test]
fn same_size_tracked_edit_never_executes_filters() {
    for (driver, target_only) in [("marker", false), ("marker", true), ("unset", false)] {
        let tmp = tempdir().unwrap();
        let trace = tempdir().unwrap();
        let (repo, wt) = seed(tmp.path());
        let dir = if target_only { &repo } else { &wt };
        let (file, attr, marker) = if driver == "unset" {
            ("y.alt", "*.alt filter=unset\n", "unset-fired")
        } else {
            ("x.flt", "*.flt filter=marker\n", "filter-fired")
        };
        let fired = trace.path().join(marker);
        let path = dir.join(file);
        fs::write(dir.join(".gitattributes"), attr).unwrap();
        fs::write(&path, "A\n").unwrap();
        git(dir, "add .");
        git(dir, "commit -qm tracked");
        if target_only {
            git(&wt, "merge --ff-only main");
            git(&wt, "commit --allow-empty -qm advance");
        }
        git(&repo, "config extensions.worktreeConfig true");
        let clean = format!(
            "touch '{}' && cat",
            fired.to_string_lossy().replace('\\', "/")
        );
        assert!(
            Command::new("git")
                .current_dir(dir)
                .args([
                    "config",
                    "--worktree",
                    &format!("filter.{driver}.clean"),
                    &clean
                ])
                .status()
                .unwrap()
                .success()
        );
        fs::write(&path, "B\n").unwrap();
        fs::File::open(&path)
            .unwrap()
            .set_modified(SystemTime::now() + Duration::from_secs(5))
            .unwrap();
        git(dir, "status --porcelain -z -uall");
        assert!(fired.exists());
        fs::remove_file(&fired).unwrap();
        let check = |args: &str, error: &str| {
            let value = vwt(&wt, args, error);
            assert!(!fired.exists(), "filter fired: {args}");
            value
        };
        if !target_only {
            check("remove", "external-filter");
            if driver == "unset" {
                continue;
            }
            assert_eq!(
                check("remove --force", "")["would_create_backup_ref"],
                format!(
                    "refs/vwt-backup/{}",
                    vibe_wt::sanitize_branch_name("feat/parent")
                )
            );
            check("switch --child child-flt", "external filters");
            assert_eq!(
                check("switch --child child-flt --no-stash", "")["would_create_worktree"],
                true
            );
        }
        check("merge", "clean/process filters");
        let report = check("merge --squash", "");
        assert_eq!(report["target_sync_overlap_verified"], false);
        assert_eq!(
            report["would_create_backup_ref"],
            format!(
                "refs/vwt-backup/{}",
                vibe_wt::sanitize_branch_name("feat/parent")
            )
        );
    }
}
