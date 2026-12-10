//! Real Git fixtures and independent OS processes sharing one family store.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY");
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use vibe_wt::family::*;

fn git(dir: &Path, args: &[&str]) -> String {
    let out = vibe_wt::run_git(dir, args, &[], None).unwrap();
    assert!(
        out.success,
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout_trimmed()
}
struct Fixture {
    dir: tempfile::TempDir,
    repo: PathBuf,
    s: FamilyStore,
    oid: String,
}
impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("repo");
        fs::create_dir(&repo).unwrap();
        git(&repo, &["init", "-b", "main"]);
        git(
            &repo,
            &[
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "--allow-empty",
                "-m",
                "base",
            ],
        );
        let oid = git(&repo, &["rev-parse", "HEAD"]);
        let s = FamilyStore::new(&repo.join(".git"));
        assert_eq!(
            reconcile(&s).unwrap().nodes["wt0"].branch.as_deref(),
            Some("main")
        );
        Self { dir, repo, s, oid }
    }
    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }
    fn add(&self, name: &str) {
        git(
            &self.repo,
            &[
                "worktree",
                "add",
                "-b",
                name,
                self.path(name).to_str().unwrap(),
                &self.oid,
            ],
        );
    }
    fn reserve(&self, parent: &str, name: &str) -> PendingOp {
        reserve_create(&self.s, parent, name, &self.path(name), &self.oid).unwrap()
    }
    fn child(&self, parent: &str, name: &str) -> FamilyNode {
        let op = self.reserve(parent, name);
        self.add(name);
        commit_create(&self.s, &op.op_id, TransferMode::CommitsOnly).unwrap()
    }
    fn remove(&self, name: &str) {
        git(
            &self.repo,
            &["worktree", "remove", self.path(name).to_str().unwrap()],
        );
    }
    fn unchanged(&self) {
        let path = self.s.shadow_path();
        let db = || {
            jsonslug::Store::open_existing(&self.s.db_path())
                .unwrap()
                .unwrap()
                .revision()
                .unwrap()
        };
        let engine_rev = db();
        let before = fs::read(&path).unwrap();
        let old = self.s.read().unwrap();
        assert_eq!(reconcile(&self.s).unwrap(), old);
        assert_eq!(fs::read(path).unwrap(), before);
        assert_eq!(self.s.read().unwrap(), old);
        assert_eq!(db(), engine_rev);
    }
}

// The subprocess receives its fixture via cwd, not inherited environment variables.
#[test]
#[ignore = "invoked explicitly by the concurrency witness"]
fn wtf_subprocess_writer() {
    let here = std::env::current_dir().unwrap();
    let root = here.parent().unwrap();
    let label = here.file_name().unwrap().to_str().unwrap();
    let s = FamilyStore::new(&root.join("repo/.git"));
    for i in 0..4 {
        let n = format!("{label}-{i}");
        reserve_create(&s, "wt0", &n, &root.join(&n), "pinned").unwrap();
    }
}
#[test]
fn wtf_concurrent_threads_and_processes_preserve_all_updates_and_unique_ids() {
    let f = Fixture::new();
    let mut procs = Vec::new();
    for i in 0..3 {
        let cwd = f.path(&format!("process-{i}"));
        fs::create_dir(&cwd).unwrap();
        procs.push(
            Command::new(std::env::current_exe().unwrap())
                .args(["--ignored", "--exact", "wtf_subprocess_writer"])
                .current_dir(cwd)
                .spawn()
                .unwrap(),
        );
    }
    std::thread::scope(|scope| {
        for i in 0..3 {
            let f = &f;
            scope.spawn(move || {
                for j in 0..4 {
                    f.reserve("wt0", &format!("thread-{i}-{j}"));
                }
            });
        }
    });
    for mut p in procs {
        assert!(p.wait().unwrap().success())
    }
    let d = f.s.read().unwrap();
    assert_eq!(d.pending.len(), 24);
    assert_eq!(d.next_id, 25);
    assert_eq!(d.revision, 25);
    assert_eq!(
        d.pending
            .values()
            .map(|p| &p.node_id)
            .collect::<BTreeSet<_>>()
            .len(),
        24
    );
}
#[test]
fn wtf_reconcile_reparents_children_of_deleted_parent_idempotently() {
    let f = Fixture::new();
    let a = f.child("wt0", "a");
    let b = f.child(&a.id, "b");
    let c = f.child(&b.id, "c");
    f.remove("b");
    f.remove("a");
    let d = reconcile(&f.s).unwrap();
    let n = &d.nodes[&c.id];
    assert_eq!(n.parent_id.as_deref(), Some("wt0"));
    assert_eq!(n.reparented_from, Some(b.id));
    assert_eq!(n.rainbow_slot, c.rainbow_slot);
    assert_eq!(d.nodes.len(), 2);
    f.unchanged();
}
#[test]
fn wtf_reconcile_move_locked_offline_and_external_import() {
    let f = Fixture::new();
    f.add("external");
    let d = reconcile(&f.s).unwrap();
    let n = &d.nodes["wt1"];
    assert_eq!(n.transfer_mode, TransferMode::Discovered);
    let new = f.path("moved path");
    git(
        &f.repo,
        &[
            "worktree",
            "move",
            f.path("external").to_str().unwrap(),
            new.to_str().unwrap(),
        ],
    );
    git(&new, &["branch", "-m", "renamed"]);
    let d = reconcile(&f.s).unwrap();
    assert_eq!(d.nodes[&n.id].git_id, n.git_id);
    assert_eq!(d.nodes[&n.id].rainbow_slot, n.rainbow_slot);
    assert_eq!(d.nodes[&n.id].branch.as_deref(), Some("renamed"));
    assert!(d.nodes[&n.id].path.ends_with("moved path"));
    git(&f.repo, &["worktree", "lock", new.to_str().unwrap()]);
    fs::rename(new, f.path("offline")).unwrap();
    f.unchanged();
}
#[test]
fn wtf_pending_unfinished_child_stays_partial_and_never_auto_promotes() {
    let f = Fixture::new();
    let p = f.reserve("wt0", "part");
    f.add("part");
    mark_phase(&f.s, &p.op_id, PendingPhase::Transferring).unwrap();
    let d = reconcile(&f.s).unwrap();
    assert_eq!(d.nodes.len(), 1);
    assert_eq!(d.pending[&p.op_id].phase, PendingPhase::Partial);
    assert!(cancel_pending(&f.s, &p.op_id).is_err());
    f.unchanged();
    assert_eq!(
        commit_create(&f.s, &p.op_id, TransferMode::DirtyCopy)
            .unwrap()
            .id,
        p.node_id
    );
}
#[test]
fn wtf_remove_reservation_excludes_concurrent_child() {
    let f = Fixture::new();
    let n = f.child("wt0", "parent");
    let p = f.reserve(&n.id, "child");
    assert!(reserve_remove(&f.s, &n.id, true).is_err());
    cancel_pending(&f.s, &p.op_id).unwrap();
    let r = reserve_remove(&f.s, &n.id, false).unwrap();
    assert!(reserve_create(&f.s, &n.id, "child", &f.path("child"), &f.oid).is_err());
    let d = reconcile(&f.s).unwrap();
    assert!(d.nodes.contains_key(&n.id));
    assert_eq!(d.pending[&r.op_id].phase, PendingPhase::Partial);
    assert!(commit_remove(&f.s, &r.op_id).is_err());
    f.unchanged();
    cancel_pending(&f.s, &r.op_id).unwrap();
    let c = f.child(&n.id, "child");
    assert!(reserve_remove(&f.s, &n.id, false).is_err());
    let r = reserve_remove(&f.s, &n.id, true).unwrap();
    let d = reconcile(&f.s).unwrap();
    assert_eq!(d.nodes[&c.id].parent_id.as_ref(), Some(&n.id));
    f.remove("parent");
    let d = reconcile(&f.s).unwrap();
    assert!(!d.pending.contains_key(&r.op_id));
    assert!(!d.nodes.contains_key(&n.id));
    assert_eq!(d.nodes[&c.id].parent_id.as_deref(), Some("wt0"));
    f.unchanged();
    let r = reserve_remove(&f.s, &c.id, false).unwrap();
    f.remove("child");
    commit_remove(&f.s, &r.op_id).unwrap();
    f.unchanged();
}
#[test]
fn wtf_reparent_rejects_cycles_self_and_primary_while_preserving_rainbow_slot() {
    let f = Fixture::new();
    let a = f.child("wt0", "a");
    let b = f.child(&a.id, "b");
    let before = f.s.read().unwrap();
    for (n, p) in [
        (a.id.as_str(), b.id.as_str()),
        (&b.id, &b.id),
        ("wt0", &a.id),
    ] {
        assert!(reparent_node(&f.s, n, p).is_err());
    }
    assert_eq!(f.s.read().unwrap(), before);
    reparent_node(&f.s, &b.id, "wt0").unwrap();
    let d = f.s.read().unwrap();
    let n = &d.nodes[&b.id];
    assert_eq!(n.rainbow_slot, b.rainbow_slot);
    assert_eq!(n.parent_id.as_deref(), Some("wt0"));
    assert_eq!(n.reparented_from, Some(a.id));
    f.unchanged();
}
