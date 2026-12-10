//! End-to-end family transfer witnesses on real Git indexes and working trees.
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use vibe_wt::{
    RepoContext, SwitchOptions, WtEnv,
    family::{FamilyStore, PendingPhase, TransferMode},
    ops_switch::{SwitchRuntime, run_switch_observed},
    run_switch,
};
fn command(p: &Path, args: &[&str]) -> Output {
    Command::new("git")
        .arg("--no-optional-locks")
        .args(args)
        .current_dir(p)
        .env_remove("GIT_INDEX_FILE")
        .output()
        .unwrap()
}
fn git(p: &Path, args: &[&str]) -> Vec<u8> {
    let o = command(p, args);
    assert!(
        o.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    o.stdout
}
fn text(p: &Path, args: &[&str]) -> String {
    String::from_utf8(git(p, args))
        .unwrap()
        .trim_end()
        .to_owned()
}
struct Fixture {
    dir: tempfile::TempDir,
    root: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("parent");
        fs::create_dir(&root).unwrap();
        git(&root, &["init", "-qb", "main"]);
        git(&root, &["config", "user.name", "Tester"]);
        git(&root, &["config", "user.email", "tester@example.invalid"]);
        for p in ["file", "bin", "deleted", "again", "script"] {
            fs::write(root.join(p), "A\n").unwrap();
        }
        git(&root, &["add", "."]);
        git(&root, &["commit", "-qm", "base"]);
        Self { dir, root }
    }
    fn opts(&self, name: &str) -> SwitchOptions {
        SwitchOptions {
            child: true,
            target: name.into(),
            path: Some(
                self.dir
                    .path()
                    .join(if name.is_empty() { "auto" } else { "child" }),
            ),
            ..Default::default()
        }
    }
    fn store(&self) -> FamilyStore {
        FamilyStore::new(&self.root.join(".git"))
    }
    fn conflict(&self) {
        git(&self.root, &["checkout", "-qb", "other"]);
        self.commit_file("other");
        git(&self.root, &["checkout", "-q", "main"]);
        self.commit_file("main");
        assert!(!command(&self.root, &["merge", "other"]).status.success());
    }
    fn commit_file(&self, data: &str) {
        fs::write(self.root.join("file"), data).unwrap();
        git(&self.root, &["commit", "-qam", data]);
    }
    fn fail(&self, needle: &str) {
        let e = run_switch(&self.root, &WtEnv::empty(), &self.opts("feature")).unwrap_err();
        assert!(e.to_string().contains(needle), "{e}");
        assert!(
            self.store()
                .read()
                .unwrap()
                .nodes
                .values()
                .all(|n| n.branch.as_deref() != Some("feature"))
        );
    }
}
#[test]
fn wtf_dirty_transfer_preserves_partial_staging_binary_exec_symlink_deletion_and_untracked() {
    let f = Fixture::new();
    let p = &f.root;
    fs::write(p.join("file"), b"B\n").unwrap();
    git(p, &["add", "file"]);
    fs::write(p.join("file"), b"C\r\n").unwrap();
    fs::write(p.join("bin"), b"\0\xff\0\r\n").unwrap();
    fs::remove_file(p.join("deleted")).unwrap();
    git(p, &["rm", "-q", "again"]);
    fs::write(p.join("again"), b"reborn").unwrap();
    fs::write(p.join("space name"), b"untracked").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::{PermissionsExt, symlink};
        symlink("file", p.join("link")).unwrap();
        fs::set_permissions(p.join("script"), fs::Permissions::from_mode(0o755)).unwrap();
    }
    // Seed a real stash ref: absence alone would not prove it was retained.
    let oid = text(p, &["rev-parse", "HEAD"]);
    git(p, &["update-ref", "refs/stash", &oid]);
    let status = |root: &Path| {
        git(
            root,
            &["status", "--porcelain=v1", "-z", "--untracked-files=all"],
        )
    };
    let before = status(p);
    assert!(before.windows(7).any(|s| s == b"MM file"));
    let hash = || Sha256::digest(fs::read(p.join(".git/index")).unwrap());
    let original = hash();
    let stash = git(p, &["rev-parse", "refs/stash"]);
    let result = run_switch(p, &WtEnv::empty(), &f.opts("feature")).unwrap();
    let c = &result.target_path;
    assert_eq!(result.transfer_mode, Some(TransferMode::DirtyCopy));
    assert_eq!(status(c), before);
    assert_eq!(git(c, &["show", ":file"]), b"B\n");
    for (name, data) in [
        ("file", b"C\r\n".as_slice()),
        ("bin", b"\0\xff\0\r\n"),
        ("again", b"reborn"),
        ("space name", b"untracked"),
    ] {
        assert_eq!(fs::read(c.join(name)).unwrap(), data);
        assert_eq!(fs::read(p.join(name)).unwrap(), data);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        assert_eq!(fs::read_link(c.join("link")).unwrap(), Path::new("file"));
        assert_ne!(fs::metadata(c.join("script")).unwrap().mode() & 0o111, 0);
        assert_ne!(
            fs::metadata(c.join("bin")).unwrap().ino(),
            fs::metadata(p.join("bin")).unwrap().ino()
        );
    }
    assert!(!c.join("deleted").exists());
    assert_eq!(text(p, &["rev-parse", "HEAD"]), oid);
    assert_eq!(hash(), original);
    assert_eq!(git(p, &["rev-parse", "refs/stash"]), stash);
    assert_eq!(status(p), before);
}
#[test]
fn wtf_no_stash_creates_clean_child_even_when_parent_has_unmerged_conflict() {
    let f = Fixture::new();
    f.conflict();
    let staged = git(&f.root, &["ls-files", "-u"]);
    assert!(!staged.is_empty());
    let mut opts = f.opts("feature");
    opts.no_stash = true;
    let c = run_switch(&f.root, &WtEnv::empty(), &opts).unwrap();
    assert_eq!(c.transfer_mode, Some(TransferMode::CommitsOnly));
    assert!(git(&c.target_path, &["status", "--porcelain"]).is_empty());
    assert_eq!(git(&f.root, &["ls-files", "-u"]), staged);
}
#[test]
fn wtf_child_rejects_invalid_input_before_mutation() {
    let f = Fixture::new();
    let p = &f.root;
    let mut env = WtEnv::empty();
    env.config_path = Some(f.dir.path().join("config.toml"));
    let reject = |cwd: &Path, opts: SwitchOptions| {
        let refs = git(cwd, &["show-ref", "--head"]);
        let work = git(cwd, &["worktree", "list", "--porcelain"]);
        assert!(run_switch(cwd, &env, &opts).is_err());
        assert_eq!(git(cwd, &["show-ref", "--head"]), refs);
        assert_eq!(git(cwd, &["worktree", "list", "--porcelain"]), work);
        assert!(!f.dir.path().join("child").exists());
        assert!(env.repos_registry_path().is_none_or(|p| !p.exists()));
    };
    for name in ["main", "@", "^", "{{invalid}}", "../outside"] {
        reject(p, f.opts(name));
    }
    let mut opt = f.opts("feature");
    opt.base = Some("main".into());
    reject(p, opt);
    let mut opt = f.opts("feature");
    opt.child = false;
    opt.no_stash = true;
    reject(p, opt);
    git(p, &["checkout", "-q", "--detach"]);
    reject(p, f.opts("feature"));
    for (name, args) in [
        ("new", vec!["init", "-q"]),
        ("bare", vec!["init", "--bare", "-q"]),
    ] {
        let dir = f.dir.path().join(name);
        fs::create_dir(&dir).unwrap();
        git(&dir, &args);
        assert!(run_switch(&dir, &env, &f.opts("feature")).is_err());
        assert!(git(&dir, &["branch", "--list"]).is_empty());
    }
    assert!(!p.join(".git/vwt/family.json").exists());
    assert!(!p.join(".git/vwt/family-store/family.db").exists());
    assert!(!p.join(".git/vwt/family-store/family.json").exists());
}
#[test]
fn wtf_transfer_rejects_unsafe_entries() {
    let f = Fixture::new();
    f.conflict();
    f.fail("unmerged");
    let f = Fixture::new();
    git(&f.root, &["update-index", "--split-index"]);
    f.fail("index");
    let f = Fixture::new();
    let oid = text(&f.root, &["rev-parse", "HEAD"]);
    git(
        &f.root,
        &[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("160000,{oid},sub"),
        ],
    );
    f.fail("gitlink");
    let f = Fixture::new();
    let inner = f.root.join("embedded");
    fs::create_dir(&inner).unwrap();
    git(&inner, &["init", "-q"]);
    f.fail(".git");
    #[cfg(unix)]
    {
        use std::os::unix::{fs::symlink, net::UnixListener};
        let f = Fixture::new();
        symlink("../outside", f.root.join("escape")).unwrap();
        f.fail("symlink");
        let f = Fixture::new();
        let d = f.root.join("dir");
        fs::create_dir(&d).unwrap();
        fs::write(d.join("file"), "x").unwrap();
        git(&f.root, &["add", "dir"]);
        fs::remove_dir_all(&d).unwrap();
        symlink("elsewhere", d).unwrap();
        f.fail("symlink ancestor");
        let f = Fixture::new();
        let _socket = UnixListener::bind(f.root.join("sock")).unwrap();
        f.fail("special file");
    }
}
#[test]
fn wtf_source_changed_keeps_partial() {
    let f = Fixture::new();
    let p = &f.root;
    let result = run_switch_observed(
        p,
        &WtEnv::empty(),
        &f.opts("feature"),
        &SwitchRuntime::default(),
        &|| {
            fs::write(p.join("file"), "late").unwrap();
            git(p, &["add", "file"]);
        },
    );
    assert!(result.unwrap_err().to_string().contains("source_changed"));
    let doc = f.store().read().unwrap();
    assert_eq!(doc.nodes.len(), 1);
    assert_eq!(
        doc.pending.values().next().unwrap().phase,
        PendingPhase::Partial
    );
    assert!(!f.dir.path().join("child/.env.vwt").exists());
    assert!(!p.join(".git/vwt/switch-history.json").exists());
}
#[test]
fn wtf_hydration_protection_and_host_defer_failure_keep_partial() {
    let f = Fixture::new();
    let p = &f.root;
    fs::create_dir(p.join("cache")).unwrap();
    fs::write(p.join("cache/deleted"), "tracked").unwrap();
    fs::write(p.join(".gitignore"), "cache/\n").unwrap();
    fs::write(p.join(".worktreeinclude"), "cache/\n").unwrap();
    git(
        p,
        &[
            "add",
            "-f",
            "cache/deleted",
            ".gitignore",
            ".worktreeinclude",
        ],
    );
    git(p, &["commit", "-qm", "cache"]);
    git(p, &["rm", "--cached", "cache/deleted"]);
    fs::write(p.join("cache/ignored"), "hydrate me").unwrap();
    let mut opts = f.opts("feature");
    opts.defer_family_publish = true;
    let rep = run_switch(p, &WtEnv::empty(), &opts).unwrap();
    assert!(rep.protected_paths.contains(Path::new("cache/deleted")));
    assert!(!rep.target_path.join("cache/deleted").exists());
    assert_eq!(
        fs::read(rep.target_path.join("cache/ignored")).unwrap(),
        b"hydrate me"
    );
    let id = rep.pending_op_id.unwrap();
    let repo = RepoContext::discover(p).unwrap();
    vibe_wt::mark_pending_child_partial(&repo, &id).unwrap();
    let doc = f.store().read().unwrap();
    assert_eq!(doc.pending[&id].phase, PendingPhase::Partial);
    assert_eq!(doc.nodes.len(), 1);
}
#[test]
fn wtf_switch_child_auto_petname_and_nested_grandchild_lineage() {
    let f = Fixture::new();
    let c = run_switch(&f.root, &WtEnv::empty(), &f.opts("")).unwrap();
    assert!(vibe_wt::is_valid_literal_branch_name(
        c.branch.as_ref().unwrap()
    ));
    let sub = c.target_path.join("sub");
    fs::create_dir(&sub).unwrap();
    let mut o = f.opts("grand");
    o.path = Some(f.dir.path().join("grand"));
    let g = run_switch(&sub, &WtEnv::empty(), &o).unwrap();
    assert_eq!(g.parent_family_id, c.family_id);
    assert_eq!(g.parent_branch, c.branch);
    assert_eq!(f.store().read().unwrap().nodes.len(), 3);
}
