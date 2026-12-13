#![cfg(unix)]
use std::{fs, os::unix::fs::symlink, path::Path, process::Command};
use tempfile::{TempDir, tempdir};
use vibe_reflink::LinkMode;
use vibe_wt::ops_switch::{InitOptions, run_init};
use vibe_wt::{display::DisplayPolicy::Quiet, env::WtEnv, error::WtError};
fn git(dir: &Path, args: &[&str]) {
    let mut cmd = Command::new("git");
    cmd.current_dir(dir)
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.org"]);
    assert!(cmd.args(args).status().unwrap().success());
}
fn put(root: &Path, name: &str, data: &str) {
    let p = root.join(name);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, data).unwrap();
}
fn setup() -> TempDir {
    let tmp = tempdir().unwrap();
    let s = tmp.path().join("src");
    let ignored = ".env.local\ncache_dir/\nlink_parent/\nvendor_cache/\n";
    put(&s, ".gitignore", ignored);
    put(&s, ".worktreeinclude", "cache_dir/\nvendor_cache/\n");
    let rules = "[[hydrate]]\npath='.env.local'\nmode='copy'\n[[hydrate]]\npath='link_parent/clean_sub'\nmode='symlink'";
    put(&s, ".vwt.toml", rules);
    git(&s, &["init", "-b", "main"]);
    git(&s, &["add", "."]);
    git(&s, &["commit", "-m", "seed"]);
    git(&s, &["worktree", "add", "../target"]);
    tmp
}
fn copy() -> InitOptions {
    let mut opts = InitOptions::default();
    opts.link_mode = Some(LinkMode::Copy);
    opts
}
fn invalid(t: &Path, from: std::path::PathBuf) {
    let mut opts = copy();
    opts.from = Some(from);
    let result = run_init(t, &WtEnv::empty(), &opts);
    assert!(matches!(result,Err(WtError::InvalidInput{field,..}) if field=="from"));
}
#[test]
fn init_dry_run_matches_literal_hydrate_and_rejects_invalid_from_early() {
    let tmp = setup();
    let t = tmp.path().join("target");
    invalid(&t, t.join("missing"));
    put(tmp.path(), "src/.env.local", "literal");
    put(tmp.path(), "src/cache_dir/a", "included");
    let entries = |dry_run| {
        let opts = InitOptions { dry_run, ..copy() };
        let r = run_init(&t, &WtEnv::empty(), &opts).unwrap();
        let iter = r.hydrated_entries.into_iter();
        iter.map(|e| (e.rel_path, e.mode)).collect::<Vec<_>>()
    };
    let preview = entries(true);
    assert_eq!(preview, entries(false));
    assert!(preview.contains(&(".env.local".into(), LinkMode::Copy)));
    put(&t, ".vwt.toml", "[hooks]\npre_init=['exit 1']");
    for p in ["missing", ".", ".gitignore"] {
        invalid(&t, t.join(p));
    }
}
#[test]
fn init_preserves_existing_entries_and_blocks_parent_symlink_escape() {
    let tmp = setup();
    let t = tmp.path().join("target");
    let outside = tempdir().unwrap();
    let edits = [".env.local", "cache_dir/a.txt"];
    let payload = "cache_dir/sub_link/payload.txt";
    let item = "link_parent/clean_sub/item.txt";
    for p in [edits[0], edits[1], payload, item, "cache_dir/b.txt"] {
        put(&tmp.path().join("src"), p, "src");
    }
    for p in edits {
        put(&t, p, "edited");
    }
    for p in ["cache_dir/sub_link", "link_parent"] {
        symlink(outside.path(), t.join(p)).unwrap();
    }
    let read = |p: &str| fs::read_to_string(t.join(p)).unwrap();
    run_init(&t, &WtEnv::empty(), &copy()).unwrap();
    for p in edits {
        assert_eq!(read(p), "edited");
    }
    assert_eq!(read("cache_dir/b.txt"), "src");
    let empty = || assert_eq!(outside.path().read_dir().unwrap().count(), 0);
    empty();
    let env = WtEnv::empty();
    copy().run_with_force(&t, &env, Quiet, true).unwrap();
    for p in [edits[0], edits[1], payload, item] {
        assert_eq!(read(p), "src");
    }
    for p in ["cache_dir/sub_link", "link_parent"] {
        assert!(!t.join(p).is_symlink());
    }
    empty();
}
#[test]
fn hydrate_excludes_nested_vcs_links_and_nested_worktrees_in_copy_and_symlink_modes() {
    let tmp = setup();
    let s = tmp.path().join("src");
    let v = s.join("vendor_cache");
    for p in ["pkg/ok.txt", "sub/.git/HEAD", "jj/.jj/repo"] {
        put(&v, p, "ok");
    }
    git(&s, &["worktree", "add", "vendor_cache/nested_wt"]);
    git(&s, &["worktree", "add", "../links"]);
    let alias = |name: &str, path: &str| symlink(path, v.join(name)).unwrap();
    alias("sneaky_git", "sub/.git");
    alias("alias_git", "sneaky_git");
    alias("loop_dir", "loop_dir");
    alias("parent_loop_alias", "loop_dir/item");
    alias("hop_40", "pkg/ok.txt");
    for i in 1..40 {
        symlink(format!("hop_{:02}", i + 1), v.join(format!("hop_{i:02}"))).unwrap();
    }
    for (name, mode) in [("target", LinkMode::Copy), ("links", LinkMode::Symlink)] {
        let t = tmp.path().join(name);
        let mut opts = copy();
        opts.link_mode = Some(mode);
        opts.from = Some(s.clone());
        run_init(&t, &WtEnv::empty(), &opts).unwrap();
        let d = t.join("vendor_cache");
        assert!(d.join("pkg/ok.txt").exists() && d.join("hop_02").exists());
        let excluded =
            "sub/.git jj/.jj sneaky_git alias_git loop_dir parent_loop_alias hop_01 nested_wt";
        for p in excluded.split_whitespace() {
            let err = fs::symlink_metadata(d.join(p)).unwrap_err();
            assert_eq!(err.kind(), std::io::ErrorKind::NotFound);
        }
    }
}
