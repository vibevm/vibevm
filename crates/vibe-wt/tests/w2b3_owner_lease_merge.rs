#![deny(unsafe_code)]
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use vibe_wt::{WtEnv, error::WtError, lease::*, ops_merge::*};
fn cmd(p: &Path, bin: &str) -> Command {
    let home = p.parent().unwrap().join("home");
    let mut c = Command::new(bin);
    c.current_dir(p)
        .env_clear()
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("XDG_CONFIG_HOME", &home)
        .env("VIBE_SETTINGS", home.join("settings"))
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", home.join("global"))
        .env("PATH", WtEnv::from_process().path.unwrap());
    c
}
fn git(p: &Path, args: &[&str]) -> String {
    let o = cmd(p, "git").args(args).output().unwrap();
    assert!(o.status.success(), "{o:?}");
    String::from_utf8(o.stdout).unwrap()
}
fn commit(p: &Path, name: &str) {
    fs::write(p.join(name), name).unwrap();
    git(p, &["add", name]);
    git(p, &["commit", "-m", name]);
}
fn repo() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let root = tempfile::tempdir().unwrap();
    let m = root.path().join("main");
    fs::create_dir(&m).unwrap();
    fs::create_dir(root.path().join("home")).unwrap();
    git(&m, &["init", "-b", "main"]);
    for (k, v) in [
        ("user.name", "Tester"),
        ("user.email", "tester@example.invalid"),
        ("commit.gpgsign", "false"),
    ] {
        git(&m, &["config", k, v]);
    }
    commit(&m, "base");
    (root, m.clone(), m.join(".git"))
}
fn linked(m: &Path, b: &str, file: &str) -> PathBuf {
    let p = m.with_file_name(b);
    git(m, &["worktree", "add", "-b", b, p.to_str().unwrap()]);
    commit(&p, file);
    p
}
#[test]
fn orchestrator_capability_proof_allows_target_merge_and_advance_and_keeps_destructive_blocks() {
    let (_root, main_dir, common) = repo();
    let sub1_dir = linked(&main_dir, "sub-1", "c1.txt");
    let parent_lease =
        acquire_agent_lease(&common, &main_dir, Some("main"), "claude-orch").unwrap();
    let res = run_merge(
        &sub1_dir,
        &WtEnv::empty(),
        &MergeOptions {
            target: Some("main".into()),
            ..Default::default()
        },
    );
    assert!(
        matches!(&res, Err(WtError::WorktreeLeased { worktree, .. }) if Path::new(worktree) == main_dir.canonicalize().unwrap()),
        "unexpected error: {res:?}"
    );
    preview_states();
    let proof = parent_lease.owner_proof();
    let orch_env = carrier(proof);
    let (sid, secret) = proof.split_once(':').unwrap();
    assert_eq!((sid.len(), secret.len()), (16, 32));
    assert!(
        sid.bytes()
            .chain(secret.bytes())
            .all(|b| b.is_ascii_hexdigit())
    );
    let m = &main_dir;
    let c = &common;
    let w = &sub1_dir;
    let json = json_path(c, m);
    let raw = fs::read_to_string(&json).unwrap();
    let mut rec: AgentLeaseRecord = serde_json::from_str(&raw).unwrap();
    assert_eq!(rec.scope_id, Some(sid.into()));
    assert_eq!(rec.owner_proof_sha256, Some(hash(proof.as_bytes())));
    assert!(rec.ancestry_ticks.is_none());
    assert!(!raw.contains(proof) && !raw.contains(secret));
    for debug in [
        format!("{parent_lease:?}"),
        format!("{parent_lease:#?}"),
        format!("{orch_env:?}"),
        format!("{orch_env:#?}"),
    ] {
        assert!(debug.contains("[REDACTED]") && !debug.contains(proof) && !debug.contains(secret));
    }
    let e = &orch_env;
    for env in [&WtEnv::empty(), e] {
        let ok = env.lease_owners.is_some();
        check_previews(c, w, env, ok, false);
    }
    let other = linked(m, "other", "other.txt");
    let sibling = direct(c, &other);
    let (_r2, m2, c2) = repo();
    let second = direct(&c2, &m2);
    for wrong in [
        &format!("{sid}:{:032x}", 0),
        sibling.owner_proof(),
        second.owner_proof(),
    ] {
        blocked(run_merge(w, &carrier(wrong), &merge()), m);
    }
    rec.scope_id = None;
    rec.owner_proof_sha256 = None;
    replace(&json, &serde_json::to_vec(&rec).unwrap());
    blocked(run_merge(w, e, &merge()), m);
    replace(&json, raw.as_bytes());
    fs::write(m.join(".env.local"), "PARENT_NOTE=keep\n").unwrap();
    let sub1_lease = direct(c, w);
    blocked(run_merge(w, e, &merge()), w);
    drop(sub1_lease);
    run_merge(w, e, &merge()).unwrap();
    assert!(m.join("c1.txt").exists() && !w.exists());
    let sub2 = linked(m, "sub-2", "c2.txt");
    run_advance(&sub2, e, &advance("main")).unwrap();
    assert!(m.join("c2.txt").exists());
    commit(&sub2, "c3.txt");
    run_merge(
        &sub2,
        e,
        &MergeOptions {
            keep: true,
            ..merge()
        },
    )
    .unwrap();
    assert!(m.join("c3.txt").exists() && sub2.exists());
    assert_eq!(
        fs::read_to_string(m.join(".env.local")).unwrap(),
        "PARENT_NOTE=keep\n"
    );
    drop(parent_lease);
    let ll = linked(m, "leased-linked", "ll.txt");
    let l = &ll;
    let ll_lease = acquire_agent_lease(c, l, Some("leased-linked"), "ll-agent").unwrap();
    let env = &carrier(ll_lease.owner_proof());
    let ctx = vibe_wt::git::RepoContext::discover(m).unwrap();
    blocked(preview_remove(l, env, &remove(), None), l);
    blocked(run_remove(l, env, &remove()), l);
    for flag in [true, false] {
        let opts = MergeOptions {
            keep: flag,
            ..merge()
        };
        blocked(preview_merge(l, env, &opts), l);
        blocked(run_merge(l, env, &opts), l);
        blocked(promote(&ctx, m, l, flag, Duration::ZERO), l);
        blocked(
            relocate(
                &ctx,
                l,
                &m.with_file_name("moved_ll"),
                Ownership::AttestedRelease,
                flag,
                false,
                Duration::ZERO,
                None,
            ),
            l,
        );
    }
    blocked(direct_result(c, l), l);
    blocked(acquire_agent_session_lease(c, l, None, "second"), l);
}
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    process::{Child, Stdio},
    sync::mpsc::channel,
    thread,
    time::{Duration, Instant},
};
use vibe_wt::{
    RemoveOptions, WtResult,
    ops_advance::*,
    ops_dry_run::{preview_merge, preview_remove},
    ops_promote::promote,
    ops_relocate::{Ownership, relocate},
    run_remove,
};
fn hash(b: &[u8]) -> String {
    format!("{:x}", Sha256::digest(b))
}
fn json_path(c: &Path, p: &Path) -> PathBuf {
    let id = hash(p.canonicalize().unwrap().as_os_str().as_encoded_bytes());
    c.join(format!("vwt/leases/{}.json", &id[..16]))
}
fn op(c: &Path, p: &Path) -> PathBuf {
    c.join("vwt/lease-ops")
        .join(json_path(c, p).file_name().unwrap())
        .with_extension("lock")
}
fn replace(p: &Path, b: &[u8]) {
    let tmp = tempfile::NamedTempFile::new_in(p.parent().unwrap()).unwrap();
    fs::write(tmp.path(), b).unwrap();
    tmp.persist(p).unwrap();
}
fn direct_result(c: &Path, p: &Path) -> WtResult<ActiveAgentLease> {
    acquire_agent_lease(c, p, None, "direct")
}
fn direct(c: &Path, p: &Path) -> ActiveAgentLease {
    direct_result(c, p).unwrap()
}
fn carrier(proof: &str) -> WtEnv {
    WtEnv {
        lease_owners: Some(proof.into()),
        ..WtEnv::empty()
    }
}
fn merge() -> MergeOptions {
    MergeOptions {
        target: Some("main".into()),
        ..Default::default()
    }
}
fn advance(b: &str) -> AdvanceOptions {
    AdvanceOptions {
        target: Some(b.into()),
        ..Default::default()
    }
}
fn remove() -> RemoveOptions {
    RemoveOptions {
        force_delete: true,
        ..Default::default()
    }
}
fn blocked<T: std::fmt::Debug>(r: WtResult<T>, p: &Path) {
    assert!(
        matches!(&r,Err(WtError::WorktreeLeased{worktree,..}) if Path::new(worktree)==p.canonicalize().unwrap()),
        "{r:?}"
    );
}
fn snapshot_tree(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut map = BTreeMap::new();
    if dir.exists() {
        for entry in fs::read_dir(dir).unwrap() {
            let e = entry.unwrap();
            let key = PathBuf::from(e.file_name());
            if e.path().is_dir() {
                map.insert(key.clone(), vec![]);
                for (p, b) in snapshot_tree(&e.path()) {
                    map.insert(key.join(p), b);
                }
            } else {
                map.insert(key, fs::read(e.path()).unwrap());
            }
        }
    }
    map
}
fn check_previews(c: &Path, w: &Path, e: &WtEnv, ok: bool, include_remove: bool) {
    let snap = || snapshot_tree(&c.join("vwt"));
    let before = snap();
    let check = |r: WtResult<()>| {
        assert_eq!(before, snap());
        if ok {
            r.unwrap()
        } else {
            assert!(
                matches!(&r,Err(WtError::WorktreeLeased{agent,..}) if !include_remove||agent=="vwt-mutation"),
                "{r:?}"
            );
        }
    };
    if include_remove {
        check(preview_remove(w, e, &remove(), None).map(drop));
    }
    check(preview_merge(w, e, &merge()).map(drop));
    check(preview_advance(w, e, &advance("main")).map(drop));
}
fn stale(c: &Path, p: &Path) {
    let tmp = acquire_agent_lease(c, p, None, "stale-agent").unwrap();
    let json = json_path(c, p);
    let bytes = fs::read(&json).unwrap();
    tmp.release();
    assert!(!json.exists());
    fs::write(&json, &bytes).unwrap();
    let dir = c.join("vwt");
    assert_eq!(snapshot_tree(&dir)[json.strip_prefix(&dir).unwrap()], bytes);
}
fn preview_states() {
    let (_root, m, c) = repo();
    let w = linked(&m, "prev-wt", "file");
    let e = &WtEnv::empty();
    let check = |ok| check_previews(&c, &w, e, ok, true);
    let ops = c.join("vwt/lease-ops");
    assert!(!ops.exists() && !c.join("vwt/leases").exists());
    check(true);
    stale(&c, &w);
    check(true);
    let json = json_path(&c, &w);
    fs::remove_file(&json).unwrap();
    let lock = fs::File::open(json.with_extension("lock")).unwrap();
    lock.try_lock().unwrap();
    check(false);
    drop(lock);
    let agent = direct(&c, &w);
    let guard = acquire_owner_serialized_lease_guard(
        &c,
        &w,
        &carrier(agent.owner_proof()),
        OWNER_SYNC_WAIT,
        "wait",
    )
    .unwrap();
    drop(agent);
    check(false);
    drop(guard);
    let source_op = op(&c, &w);
    fs::remove_dir_all(&ops).unwrap();
    check(false);
    assert!(!ops.exists());
    run_merge(&w, e, &merge()).unwrap();
    assert!(source_op.exists());
    for b in ["leg-advance", "leg-merge"] {
        let src = linked(&m, b, b);
        stale(&c, &m);
        let path = op(&c, &m);
        fs::remove_file(&path).unwrap();
        check_previews(&c, &src, e, false, false);
        if b == "leg-advance" {
            run_advance(&src, e, &advance("main")).unwrap();
        } else {
            run_merge(&src, e, &merge()).unwrap();
        }
        assert!(path.exists());
    }
}

const FIVE: Duration = Duration::from_secs(5);
const VWT: &str = env!("CARGO_BIN_EXE_vwt");
fn cli(p: &Path, args: &[&str], proof: Option<&str>, ok: bool) {
    let mut c = cmd(p, VWT);
    if let Some(token) = proof {
        c.env("VWT_LEASE_OWNERS", token);
    }
    let o = c.args(args).output().unwrap();
    assert_eq!(o.status.success(), ok, "{o:?}");
    if !ok {
        assert!(format!("{o:?}").contains("leased by agent"), "{o:?}");
    }
}
struct Reap(Child);
impl Drop for Reap {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn until(deadline: Instant, mut ready: impl FnMut() -> bool) {
    while !ready() {
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(10));
    }
}
#[cfg(target_os = "linux")]
#[test]
#[ignore]
fn child_session_holder_helper() {
    let e = WtEnv::from_process();
    let home = e.home.unwrap();
    let m = home.with_file_name("main");
    let _lease = acquire_agent_session_lease(
        &m.join(".git"),
        &std::env::current_dir().unwrap(),
        None,
        "kid",
    )
    .unwrap();
    fs::write(home.join("ready"), []).unwrap();
    until(Instant::now() + FIVE, || home.join("release").exists());
}
#[cfg(target_os = "linux")]
fn ancestry(m: &Path, c: &Path) {
    let session = acquire_agent_session_lease(c, m, Some("main"), "orch-session").unwrap();
    let w = linked(m, "sub-anc", "anc");
    let check = |ok| cli(&w, &["advance", "--dry-run"], None, ok);
    check(true);
    cli(&w, &["merge", "--dry-run"], None, true);
    let p = json_path(c, m);
    let original = fs::read(&p).unwrap();
    let (_root, _, other) = repo();
    let mut bytes = other
        .canonicalize()
        .unwrap()
        .as_os_str()
        .as_encoded_bytes()
        .to_vec();
    bytes.push(0);
    bytes.extend(m.canonicalize().unwrap().as_os_str().as_encoded_bytes());
    for i in 0..4 {
        let mut r: AgentLeaseRecord = serde_json::from_slice(&original).unwrap();
        match i {
            0 => r.scope_id = Some(hash(&bytes)[..16].into()),
            1 => r.ancestry_ticks = Some(r.ancestry_ticks.unwrap() + 999_999),
            2 => r.boot_id = Some("00000000-0000-0000-0000-000000000000".into()),
            _ => r.pid_ns_id = Some("0:0".into()),
        }
        replace(&p, &serde_json::to_vec(&r).unwrap());
        check(false);
        replace(&p, &original);
        check(true);
    }
    cli(&w, &["merge"], None, true);
    assert!(m.join("anc").exists());
    drop(session);
    let kid = linked(m, "active_kid", "kid");
    let home = m.with_file_name("home");
    let exe = std::env::current_exe().unwrap();
    let mut child = Reap(
        cmd(&kid, exe.to_str().unwrap())
            .args([
                "--exact",
                "child_session_holder_helper",
                "--ignored",
                "--nocapture",
            ])
            .spawn()
            .unwrap(),
    );
    until(Instant::now() + FIVE, || home.join("ready").exists());
    for f in [preview_advance, run_advance] {
        blocked(f(m, &WtEnv::empty(), &advance("active_kid")), &kid);
    }
    fs::write(home.join("release"), []).unwrap();
    until(Instant::now() + FIVE, || {
        child.0.try_wait().unwrap().is_some()
    });
    assert!(child.0.wait().unwrap().success());
}
#[test]
fn proof_only_subprocess_ancestry_controls_multi_path_immediacy_and_serialized_merges() {
    let (_root, m, c) = repo();
    let m = &m;
    let c = &c;
    let parent_direct = acquire_agent_lease(c, m, Some("main"), "direct-holder").unwrap();
    let w = linked(m, "sub-proof", "proof");
    cli(&w, &["merge"], Some("wrong"), false);
    cli(&w, &["merge"], Some(parent_direct.owner_proof()), true);
    assert!(m.join("proof").exists() && !w.exists());
    drop(parent_direct);
    #[cfg(target_os = "linux")]
    ancestry(m, c);
    let main_direct = acquire_agent_lease(c, m, Some("main"), "direct-orch").unwrap();
    let env = &carrier(main_direct.owner_proof());
    let z = linked(m, "zzz-foreign", "foreign");
    assert!(m.canonicalize().unwrap() < z.canonicalize().unwrap());
    let _foreign = acquire_agent_lease(c, &z, Some("zzz-foreign"), "foreign-agent").unwrap();
    let ctrl = linked(m, "sub-foreign-ctrl", "ctrl");
    let waiter = linked(m, "sub-waiter", "waiter");
    thread::scope(|s| {
        let (ready, rx) = channel();
        let (release, wait) = channel();
        s.spawn(move || {
            let _guard =
                acquire_owner_serialized_lease_guard(c, m, env, OWNER_SYNC_WAIT, "wait").unwrap();
            ready.send(()).unwrap();
            wait.recv_timeout(FIVE).unwrap();
        });
        rx.recv_timeout(FIVE).unwrap();
        blocked(run_merge(&ctrl, &WtEnv::empty(), &merge()), m);
        for legacy in [false, true] {
            if legacy {
                fs::remove_file(op(c, &z)).unwrap();
            }
            blocked(run_advance(m, env, &advance("zzz-foreign")), &z);
        }
        let (entered, start) = channel();
        let (done, result) = channel();
        s.spawn(move || {
            entered.send(()).unwrap();
            done.send(run_merge(&waiter, env, &merge())).unwrap();
        });
        start.recv_timeout(FIVE).unwrap();
        assert!(result.recv_timeout(Duration::from_millis(60)).is_err());
        release.send(()).unwrap();
        result.recv_timeout(FIVE).unwrap().unwrap();
    });
    let paths: Vec<_> = (1..=6)
        .map(|k| linked(m, &format!("par-{k}"), &format!("par_{k}.txt")))
        .collect();
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut children: Vec<_> = paths
        .iter()
        .map(|p| {
            Reap(
                cmd(p, VWT)
                    .args(["merge", "--rebase"])
                    .env("VWT_LEASE_OWNERS", main_direct.owner_proof())
                    .stdout(Stdio::null())
                    .spawn()
                    .unwrap(),
            )
        })
        .collect();
    until(deadline, || {
        children
            .iter_mut()
            .all(|kid| kid.0.try_wait().unwrap().is_some())
    });
    for mut kid in children {
        assert!(kid.0.wait().unwrap().success());
    }
    for (i, p) in paths.iter().enumerate() {
        assert!(!p.exists() && m.join(format!("par_{}.txt", i + 1)).exists());
    }
    assert!(git(m, &["status", "--porcelain"]).is_empty());
    blocked(direct_result(c, m), m);
}
