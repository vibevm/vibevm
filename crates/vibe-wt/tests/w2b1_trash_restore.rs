use std::fs;
use vibe_wt::slots::{SlotAllocator, SlotEnvVars};

#[test]
fn write_env_file_preserves_user_bytes_and_custom_compose_and_refuses_symlinks() {
    let t = tempfile::tempdir().unwrap();
    let p = t.path();
    let env = p.join(".env.vwt");
    let a = SlotAllocator::new(p, "repo", 100);
    let v = SlotEnvVars {
        vwt_slot: 2,
        vwt_port_offset: 200,
        compose_project_name: "repo-wt-2".into(),
        vwt_base_branch: "main".into(),
    };
    let user = b"USER_CUSTOM_TOKEN=keepme\r\n#\xff\nCOMPOSE_PROJECT_NAME=custom";
    fs::write(&env, user).unwrap();
    a.write_env_file(p, &v).unwrap();
    assert!(
        fs::read(&env).unwrap().starts_with(user),
        "lost USER_CUSTOM_TOKEN=keepme"
    );
    assert_eq!(
        fs::read(&env).unwrap(),
        [
            user.as_slice(),
            b"\nVWT_SLOT=2\nVWT_PORT_OFFSET=200\nVWT_BASE_BRANCH=main\n"
        ]
        .concat()
    );
    #[cfg(unix)]
    {
        let other = p.join("other");
        fs::rename(&env, &other).unwrap();
        std::os::unix::fs::symlink(&other, &env).unwrap();
        assert!(a.write_env_file(p, &v).is_err());
        assert!(fs::read(other).unwrap().starts_with(user));
    }
}

use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    process::Command,
    sync::Barrier,
};
use vibe_wt::{
    env::WtEnv,
    git::RepoContext,
    ops_trash::{TrashRestoreFailpoint as F, *},
};
fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{args:?} {out:?}");
    String::from_utf8(out.stdout).unwrap().trim().into()
}
fn read(p: impl AsRef<Path>) -> Vec<u8> {
    fs::read(p).unwrap()
}
fn tree(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = vec![];
    for e in fs::read_dir(root).unwrap() {
        let p = e.unwrap().path();
        if p.is_symlink() {
            out.push((
                p.clone(),
                p.read_link()
                    .unwrap()
                    .as_os_str()
                    .as_encoded_bytes()
                    .to_vec(),
            ))
        } else if p.is_dir() {
            out.push((p.clone(), vec![]));
            out.extend(tree(&p))
        } else {
            out.push((p.clone(), read(p)))
        }
    }
    out.sort();
    out
}
#[cfg(unix)]
fn identity(p: &Path) -> (u64, u64) {
    use std::os::unix::fs::MetadataExt;
    let m = p.metadata().unwrap();
    (m.dev(), m.ino())
}
#[cfg(not(unix))]
fn identity(p: &Path) -> std::time::SystemTime {
    p.metadata().unwrap().created().unwrap()
}
struct Fixture {
    _temp: tempfile::TempDir,
    root: PathBuf,
    common: PathBuf,
    src: PathBuf,
    payload: PathBuf,
    ledger: PathBuf,
    head: String,
    id: String,
}
impl Fixture {
    fn new(sibling: bool) -> Self {
        let t = tempfile::tempdir().unwrap();
        let base = t.path().canonicalize().unwrap();
        let root = base.join("repo");
        let src = base.join("feature");
        fs::create_dir(&root).unwrap();
        git(&root, &["init", "-q", "-b", "main"]);
        git(&root, &["config", "user.name", "Tester"]);
        git(&root, &["config", "user.email", "tester@example.invalid"]);
        fs::write(root.join("tracked"), b"clean\n").unwrap();
        git(&root, &["add", "tracked"]);
        git(&root, &["commit", "-qm", "base"]);
        let head = git(&root, &["rev-parse", "HEAD"]);
        let common = root.join(".git");
        git(
            &root,
            &["worktree", "add", "-b", "topic", src.to_str().unwrap()],
        );
        fs::write(src.join("tracked"), b"dirty\n").unwrap();
        fs::write(src.join(".env.vwt"), b"USER=1\n").unwrap();
        fs::write(src.join("untracked"), b"keep").unwrap();
        let payload = stage_worktree_with_options(
            &common,
            &src,
            "feature",
            &TrashStageOptions {
                branch: Some("topic".into()),
                head_oid: Some(head.clone()),
                slot: Some(3),
                force_exdev_for_test: sibling,
                ..Default::default()
            },
        )
        .unwrap()
        .staged_path;
        git(&root, &["worktree", "prune", "--expire", "now"]);
        git(&root, &["branch", "-D", "topic"]);
        let ledger = fs::read_dir(trash_root(&common).join("ledger"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .find(|p| p.extension().unwrap() == "json")
            .unwrap();
        let id = ledger.file_stem().unwrap().to_str().unwrap().to_owned();
        Self {
            _temp: t,
            root,
            common,
            src,
            payload,
            ledger,
            head,
            id,
        }
    }
    fn row(&self) -> Value {
        serde_json::from_slice(&read(&self.ledger)).unwrap()
    }
    fn set(&self, key: &str, value: Value) {
        let mut row = self.row();
        row[key] = value;
        fs::write(&self.ledger, row.to_string()).unwrap()
    }
    fn run(&self, dry: bool) -> Result<TrashRestoreReport, vibe_wt::error::WtError> {
        trash_restore(&self.root, &WtEnv::empty(), Some(&self.id), dry)
    }
    fn inject(&self, fp: F) -> Result<TrashRestoreReport, vibe_wt::error::WtError> {
        trash_restore_with_failpoint(&self.root, &WtEnv::empty(), Some(&self.id), false, fp)
    }
    fn alloc(&self) -> SlotAllocator {
        SlotAllocator::new(&self.common, "repo", 100)
    }
    fn slot(&self, want: bool) {
        let a = self.alloc();
        assert!(a.state_path().is_file());
        let rows = a.list().unwrap();
        assert_eq!(rows.len(), usize::from(want));
        if want {
            assert_eq!(rows[0].slot, 3);
            assert_eq!(rows[0].path, self.src)
        }
    }
    fn admin(&self) -> PathBuf {
        let text = fs::read_to_string(self.src.join(".git")).unwrap();
        let path = PathBuf::from(text.trim().strip_prefix("gitdir: ").unwrap());
        assert_eq!(path.parent().unwrap(), self.common.join("worktrees"));
        path
    }
    fn registered(&self) {
        let back = fs::read_to_string(self.admin().join("gitdir")).unwrap();
        assert_eq!(
            Path::new(back.trim()).canonicalize().unwrap(),
            self.src.join(".git").canonicalize().unwrap()
        );
        assert_eq!(git(&self.src, &["rev-parse", "HEAD"]), self.head);
        assert_eq!(
            git(&self.src, &["symbolic-ref", "-q", "HEAD"]),
            "refs/heads/topic"
        );
    }
    fn refuse(&self) {
        for dry in [true, false] {
            assert!(self.run(dry).is_err());
        }
        assert!(self.payload.exists())
    }
}
#[test]
fn trash_restore_dry_run_snapshots_default_ordering_and_live_restores_clean_dirty_env_and_slot() {
    let f = Fixture::new(false);
    fs::create_dir(&f.src).unwrap();
    f.set("created_at_ms", json!(10));
    f.set("preserved_outside_git", json!(["untracked"]));
    for (id, time, phase) in [("0", 10, "ready"), ("z", 9, "ready"), ("zz", 11, "blocked")] {
        let mut row = f.row();
        row["id"] = json!(id);
        row["created_at_ms"] = json!(time);
        row["phase"] = json!(phase);
        fs::write(
            f.ledger.with_file_name(format!("{id}.json")),
            row.to_string(),
        )
        .unwrap()
    }
    let before = tree(f._temp.path());
    let preview = trash_restore(&f.root, &WtEnv::empty(), None, true).unwrap();
    assert_eq!(preview.id, f.id);
    assert!(preview.dry_run);
    assert_eq!(preview.preserved_outside_git, ["untracked"]);
    assert_eq!(tree(f._temp.path()), before);
    let report = f.run(false).unwrap();
    assert_eq!(report.restored_slot, Some(3));
    assert_eq!(f.row()["phase"], "restored");
    f.registered();
    f.slot(true);
    assert_eq!(read(f.src.join("tracked")), b"dirty\n");
    assert_eq!(read(f.src.join("untracked")), b"keep");
    assert!(read(f.src.join(".env.vwt")).starts_with(b"USER=1\nVWT_SLOT=3\n"));
    assert_eq!(git(&f.src, &["diff", "--name-only"]), "tracked");
    assert!(f.run(false).is_err());
    let f = Fixture::new(true);
    f.set("branch", Value::Null);
    fs::write(f.payload.join("tracked"), b"clean\n").unwrap();
    fs::remove_file(f.payload.join(".env.vwt")).unwrap();
    f.run(false).unwrap();
    assert_eq!(git(&f.src, &["rev-parse", "--abbrev-ref", "HEAD"]), "HEAD");
    assert_eq!(git(&f.src, &["diff", "--name-only"]), "");
    assert!(read(f.src.join(".env.vwt")).starts_with(b"VWT_SLOT=3\n"));
}
#[test]
fn trash_restore_reservation_barrier_race_and_clobber_divergence_and_link_replay_guards() {
    let f = Fixture::new(false);
    let alloc = f.alloc();
    let repo = RepoContext::discover(&f.root).unwrap();
    let barrier = Barrier::new(2);
    std::thread::scope(|s| {
        let workers = ["one", "two"].map(|name| {
            let path = f.root.join(name);
            let (barrier, repo, alloc) = (&barrier, &repo, &alloc);
            s.spawn(move || {
                barrier.wait();
                if let Ok(r) = alloc.reserve_exact_slot(repo, &path, name, 3, false) {
                    r.commit();
                    true
                } else {
                    false
                }
            })
        });
        assert_eq!(
            workers
                .map(|w| w.join().unwrap())
                .iter()
                .filter(|&&b| b)
                .count(),
            1
        )
    });
    f.refuse();
    alloc.release(&alloc.list().unwrap()[0].path).unwrap();
    for id in ["../escape", "missing", "."] {
        assert!(trash_restore(&f.root, &WtEnv::empty(), Some(id), false).is_err())
    }
    f.set("phase", json!("blocked"));
    f.refuse();
    f.set("phase", json!("ready"));
    f.set("slot", json!(0));
    f.refuse();
    f.set("slot", json!(3));
    fs::write(&f.src, b"foreign").unwrap();
    f.refuse();
    assert_eq!(read(&f.src), b"foreign");
    fs::remove_file(&f.src).unwrap();
    git(&f.root, &["commit", "--allow-empty", "-qm", "more"]);
    git(&f.root, &["branch", "topic"]);
    f.refuse();
    git(&f.root, &["branch", "-D", "topic"]);
    for rel in [
        "../escape",
        ".env.evil",
        "my-credential.txt",
        "cert.pem",
        "tls.key",
        ".vwt-custom",
        "dir/.VwT-custom",
    ] {
        f.set(
            "evicted_symlinks",
            json!([{"rel_path":rel,"target":"cache"}]),
        );
        f.refuse()
    }
    #[cfg(unix)]
    {
        let dir = f.payload.join("dir");
        std::os::unix::fs::symlink(&f.root, &dir).unwrap();
        f.set(
            "evicted_symlinks",
            json!([{"rel_path":"dir/link","target":"cache"}]),
        );
        f.refuse();
        assert!(!f.root.join("link").is_symlink());
        fs::remove_file(&dir).unwrap();
        fs::create_dir(&dir).unwrap();
        f.set("evicted_symlinks_total", json!(3));
        assert!(f.inject(F::AfterPublishBeforeCommit).is_err());
        assert!(!dir.join("link").is_symlink());
        let report = f.run(false).unwrap();
        assert_eq!(report.restored_symlinks, 1);
        assert_eq!(report.omitted_truncated_symlinks, 2);
        assert_eq!(
            fs::read_link(f.src.join("dir/link")).unwrap(),
            Path::new("cache")
        );
    }
}
#[test]
fn trash_restore_clean_rollbacks_rollback_halt_on_tamper_and_post_save_outcomes() {
    for fp in [
        F::InjectPreAddForeignGitDir,
        F::SimulateMissingAdminProofAfterAdd,
        F::AfterGitRegister,
        F::InjectOccupiedDestBeforePublish,
        F::AfterEnvPersistBeforeSync,
        F::AfterPublishBeforeCommit,
        F::BeforeLedgerPersist,
    ] {
        let f = Fixture::new(false);
        let original = tree(&f.payload);
        let id = identity(&f.payload);
        assert!(f.inject(fp).is_err(), "{fp:?}");
        assert_eq!(f.row()["phase"], "ready");
        assert_eq!(identity(&f.payload), id);
        assert_eq!(tree(&f.payload), original);
        f.slot(false);
        let dot = f.src.join(".git");
        match fp {
            F::InjectPreAddForeignGitDir => {
                assert_eq!(read(&dot), b"FOREIGN_SENTINEL");
                fs::remove_file(dot).unwrap();
                fs::remove_dir(&f.src).unwrap()
            }
            F::SimulateMissingAdminProofAfterAdd => {
                assert_eq!(fs::read_dir(&f.src).unwrap().count(), 1);
                assert!(!f.admin().exists());
                fs::remove_file(dot).unwrap();
                fs::remove_dir(&f.src).unwrap();
                remove_tree_nofollow(&f.common.join("hidden-admin")).unwrap()
            }
            F::InjectOccupiedDestBeforePublish => fs::remove_dir(&f.src).unwrap(),
            _ => {}
        }
        assert!(!f.src.exists());
        assert_eq!(git(&f.root, &["branch", "--list", "topic"]), "");
        assert_eq!(
            git(&f.root, &["worktree", "list", "--porcelain"])
                .matches("worktree ")
                .count(),
            1
        );
        f.run(false).unwrap();
        f.registered();
    }
    for fp in [
        F::ReplaceAdminBeforeRollback,
        F::InjectLateEnvCreationBeforeEnvWrite,
        F::EditSourceEnvAfterTempSyncBeforePersist,
        F::ReplaceSourceEnvWithForeignRegularBeforeRollback,
        F::EditSourceEnvSameLengthInPlaceBeforeRollback,
    ] {
        let f = Fixture::new(false);
        let id = identity(&f.payload);
        let old_git = read(f.payload.join(".git"));
        let original = tree(&f.payload);
        if fp == F::InjectLateEnvCreationBeforeEnvWrite {
            fs::remove_file(f.payload.join(".env.vwt")).unwrap()
        }
        let err = f.inject(fp).unwrap_err();
        assert!(err.to_string().contains("rollback halted"), "{fp:?}: {err}");
        assert_eq!(f.row()["phase"], "ready");
        f.slot(true);
        assert_eq!(git(&f.root, &["rev-parse", "refs/heads/topic"]), f.head);
        if fp == F::ReplaceAdminBeforeRollback {
            assert_eq!(identity(&f.payload), id);
            assert_eq!(tree(&f.payload), original);
            assert!(!f.src.exists());
            let admin = f.common.join("worktrees/feature");
            assert_eq!(read(admin.join("sentinel.txt")), b"foreign");
            remove_tree_nofollow(&admin).unwrap();
            remove_tree_nofollow(&f.common.join("hidden-admin")).unwrap();
        } else {
            assert_eq!(identity(&f.src), id);
            assert!(!f.payload.exists());
            f.registered();
            let expected = match fp {
                F::InjectLateEnvCreationBeforeEnvWrite => b"LATE_USER_ENV=1\n".to_vec(),
                F::ReplaceSourceEnvWithForeignRegularBeforeRollback => {
                    b"FOREIGN_REGULAR_ENV=1\n".to_vec()
                }
                F::EditSourceEnvAfterTempSyncBeforePersist => b"TSER=1\n".to_vec(),
                _ => [
                    b"TSER=1\n".as_slice(),
                    f.alloc()
                        .env_vars_for(&f.alloc().list().unwrap()[0], "main")
                        .to_env_file_contents()
                        .as_bytes(),
                ]
                .concat(),
            };
            assert_eq!(read(f.src.join(".env.vwt")), expected);
            remove_tree_nofollow(&f.admin()).unwrap();
            fs::rename(&f.src, &f.payload).unwrap();
            fs::write(f.payload.join(".git"), old_git).unwrap();
            fs::write(f.payload.join(".env.vwt"), b"USER=1\n").unwrap();
        }
        f.alloc().release(&f.src).unwrap();
        git(&f.root, &["branch", "-D", "topic"]);
        f.run(false).unwrap();
    }
    for fp in [
        F::AfterLedgerPersistSyncError,
        F::IndeterminateLedgerReloadAfterSaveError,
    ] {
        let f = Fixture::new(false);
        assert_eq!(f.inject(fp).is_ok(), fp == F::AfterLedgerPersistSyncError);
        assert_eq!(f.row()["phase"], "restored");
        f.registered();
        f.slot(true);
        assert!(!f.payload.exists())
    }
    let f = Fixture::new(false);
    fs::rename(&f.payload, f.root.join("saved")).unwrap();
    fs::create_dir(&f.payload).unwrap();
    f.refuse();
    let f = Fixture::new(true);
    fs::write(f.payload.with_file_name("owner.json"), b"{}").unwrap();
    f.refuse();
}
