specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);

#[test]
fn p5b3_step0_wave5_matrix_red_baseline() {
    let f = fixture("A-flat");
    verify_wave5_seven_invariants(&f.main, &baseline(&f));
}

#[path = "p5b_copy_move_cli.rs"]
mod support;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};
pub use support::Fixture;
use vibe_wt::{RepoContext, WtEnv, family::*, lease::*, ops_subtree::*};

pub fn output(p: &Path, args: &[&str]) -> Output {
    Command::new("git")
        .current_dir(p)
        .args(["--no-optional-locks", "-c", "commit.gpgsign=false"])
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .unwrap()
}
pub fn bytes(p: &Path, args: &[&str]) -> Vec<u8> {
    let o = output(p, args);
    assert!(o.status.success(), "git {args:?}: {o:?}");
    o.stdout
}
pub fn git(p: &Path, args: &[&str]) -> String {
    String::from_utf8(bytes(p, args)).unwrap().trim().into()
}
pub fn tree(p: &Path) -> WorktreeTreeOracle {
    capture_worktree_oracle(p).unwrap()
}
pub fn index(p: &Path) -> Vec<u8> {
    bytes(p, &["ls-files", "--stage", "-z"])
}
pub fn status(p: &Path) -> Vec<u8> {
    bytes(p, &["status", "--porcelain=v1", "-z"])
}
pub fn env(f: &Fixture) -> WtEnv {
    let mut e = WtEnv::empty();
    e.home = Some(f._tmp.path().join("home"));
    e.xdg_config_home = Some(f._tmp.path().join("xdg"));
    e
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeaseState {
    pub locked: bool,
    pub owner: Option<AgentLeaseRecord>,
}
// Integration tests cannot call the pub(crate) lock inspector. This approved
// read-only equivalent probes both permanent locks and retains legacy semantics.
pub fn lease_state(common: &Path, wt: &Path) -> LeaseState {
    let canon = fs::canonicalize(wt).unwrap();
    let hash = format!("{:x}", Sha256::digest(canon.as_os_str().as_encoded_bytes()));
    let path = |kind| {
        common
            .join("vwt")
            .join(kind)
            .join(format!("{}.lock", &hash[..16]))
    };
    let op = path("lease-ops");
    let lock = path("leases");
    let held = |p: &Path| {
        assert!(fs::symlink_metadata(p).unwrap().is_file());
        let file = fs::File::open(p).unwrap();
        match file.try_lock() {
            Ok(()) => {
                file.unlock().unwrap();
                false
            }
            Err(fs::TryLockError::WouldBlock) => true,
            Err(e) => panic!("lock probe: {e}"),
        }
    };
    let locked = if op.exists() {
        held(&op) || (lock.exists() && held(&lock))
    } else {
        lock.exists()
    };
    let record = inspect_worktree_lease_readonly(common, &canon).unwrap();
    if let Some((_, busy)) = &record {
        assert_eq!(*busy, locked);
    }
    LeaseState {
        locked,
        owner: record.map(|r| r.0),
    }
}
#[derive(Clone)]
pub struct Wave5InvariantOracle {
    pub expected_reachable_oids: Vec<String>,
    pub expected_files: Vec<(PathBuf, Vec<u8>)>,
    pub expected_indexes: Vec<(PathBuf, Vec<u8>)>,
    pub expected_status: Vec<(PathBuf, Vec<u8>)>,
    pub expected_ignored: Vec<(PathBuf, Vec<u8>)>,
    pub expected_leases: Vec<(PathBuf, LeaseState)>,
    pub expected_trees: Vec<(PathBuf, WorktreeTreeOracle)>,
    pub destination_oid: String,
    pub rewritten_tips: Vec<RewrittenBranchTip>,
    pub accumulate: bool,
}
pub fn baseline(f: &Fixture) -> Wave5InvariantOracle {
    let paths: Vec<_> = RepoContext::discover(&f.main)
        .unwrap()
        .list_worktrees()
        .unwrap()
        .into_iter()
        .map(|w| w.path)
        .collect();
    Wave5InvariantOracle {
        expected_reachable_oids: git(&f.main, &["rev-list", "--branches"])
            .lines()
            .map(str::to_owned)
            .collect(),
        expected_files: paths
            .iter()
            .map(|p| (p.join("value"), fs::read(p.join("value")).unwrap()))
            .collect(),
        expected_indexes: paths.iter().map(|p| (p.clone(), index(p))).collect(),
        expected_status: paths.iter().map(|p| (p.clone(), status(p))).collect(),
        expected_ignored: vec![(
            f.main.join("ignored/sentinel"),
            b"ignored baseline\0\n".to_vec(),
        )],
        expected_leases: paths
            .iter()
            .map(|p| (p.clone(), lease_state(&f.common, p)))
            .collect(),
        expected_trees: paths.iter().map(|p| (p.clone(), tree(p))).collect(),
        destination_oid: git(&f.main, &["rev-parse", "main"]),
        rewritten_tips: vec![],
        accumulate: false,
    }
}
pub fn trial(root: &Path, dst: &str, tip: &str) -> (i32, Vec<u8>) {
    let o = output(
        root,
        &[
            "merge-tree",
            "--write-tree",
            "--allow-unrelated-histories",
            dst,
            tip,
        ],
    );
    let code = o.status.code().unwrap();
    assert!(matches!(code, 0 | 1), "{o:?}");
    let oid = o.stdout.split(|b| *b == b'\n').next().unwrap().to_vec();
    assert!(is_valid_hex_oid(std::str::from_utf8(&oid).unwrap()));
    (code, oid)
}
pub fn verify_wave5_seven_invariants(root: &Path, o: &Wave5InvariantOracle) {
    let repo = RepoContext::discover(root).unwrap();
    let common = &repo.git_common_dir;
    let reachable = &o.expected_reachable_oids;
    assert!(!reachable.is_empty(), "invariant 1 coverage");
    let args = [
        "for-each-ref",
        "--format=%(refname)",
        "refs/heads/",
        "refs/vwt/backup/",
    ];
    let refs = git(root, &args);
    for oid in &o.expected_reachable_oids {
        assert!(
            refs.lines()
                .any(|r| output(root, &["merge-base", "--is-ancestor", oid, r])
                    .status
                    .success()),
            "lost {oid}"
        );
    }
    assert!(
        !o.expected_files.is_empty()
            && !o.expected_indexes.is_empty()
            && !o.expected_status.is_empty(),
        "invariant 2 coverage"
    );
    for (p, b) in &o.expected_files {
        assert_eq!(fs::read(p).unwrap(), *b, "file {p:?}");
    }
    for (p, b) in &o.expected_indexes {
        assert_eq!(index(p), *b, "index {p:?}");
    }
    for (p, b) in &o.expected_status {
        assert_eq!(status(p), *b, "status {p:?}");
    }
    assert!(!o.expected_ignored.is_empty(), "invariant 3 coverage");
    for (p, b) in &o.expected_ignored {
        assert_eq!(fs::read(p).unwrap(), *b, "ignored {p:?}");
    }
    let live: BTreeSet<_> = git(root, &["worktree", "list", "--porcelain"])
        .lines()
        .filter_map(|s| s.strip_prefix("worktree "))
        .map(|s| fs::canonicalize(s).unwrap())
        .collect();
    assert!(!live.is_empty());
    for p in &live {
        for (rel, kind) in tree(p).entries {
            if matches!(kind, WorktreeEntryKind::Symlink { .. }) {
                assert!(fs::metadata(p.join(&rel)).is_ok(), "dangling {rel}");
            }
        }
    }
    let doc = FamilyStore::new(common).read().unwrap();
    doc.validate().unwrap();
    assert!(
        !doc.places.is_empty() && !doc.branches.is_empty(),
        "invariant 4 coverage"
    );
    for p in doc.places.values() {
        let mut seen = BTreeSet::new();
        let mut cursor = Some(p.id.as_str());
        while let Some(id) = cursor {
            assert!(seen.insert(id), "place cycle");
            cursor = doc.places[id].parent_place.as_deref();
        }
    }
    let mut homes = BTreeSet::new();
    for b in doc.branches.values() {
        if let BranchHome::Active { place_id } = &b.home {
            assert!(homes.insert(place_id));
            assert_eq!(
                doc.places[place_id].attachment.attached_branch(),
                Some(b.name.as_str())
            );
        }
        for oid in &b.fork_frontier {
            assert!(
                output(root, &["merge-base", "--is-ancestor", oid, &b.full_ref])
                    .status
                    .success(),
                "frontier {oid} of {}",
                b.name
            );
        }
    }
    let places: BTreeSet<_> = doc
        .places
        .values()
        .filter(|p| !matches!(p.attachment, PlaceAttachment::Missing))
        .map(|p| fs::canonicalize(&p.path).unwrap())
        .collect();
    assert_eq!(live, places);
    let slots = vibe_wt::slots::SlotAllocator::new(common, &repo.repo_name, 100)
        .list()
        .unwrap();
    assert_eq!(
        slots.iter().map(|s| s.slot).collect::<BTreeSet<_>>().len(),
        slots.len()
    );
    assert_eq!(
        slots.iter().map(|s| &s.path).collect::<BTreeSet<_>>().len(),
        slots.len()
    );
    assert!(!o.expected_leases.is_empty(), "invariant 5 coverage");
    assert_eq!(
        o.expected_leases
            .iter()
            .map(|s| s.0.clone())
            .collect::<BTreeSet<_>>(),
        live
    );
    for (p, wanted) in &o.expected_leases {
        assert_eq!(lease_state(common, p), *wanted, "lease {p:?}");
    }
    bytes(
        root,
        &[
            "--git-dir",
            common.to_str().unwrap(),
            "fsck",
            "--strict",
            "--no-dangling",
        ],
    );
    let isolated = tempfile::tempdir().unwrap();
    let report = Command::new(env!("CARGO_BIN_EXE_vwt"))
        .arg("-C")
        .arg(root)
        .args(["doctor", "--json"])
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap())
        .env("HOME", isolated.path())
        .env("XDG_CONFIG_HOME", isolated.path())
        .env("VIBE_SETTINGS", isolated.path())
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .unwrap();
    assert!(report.status.success(), "doctor: {report:?}");
    let json: serde_json::Value = serde_json::from_slice(&report.stdout).unwrap();
    assert!(
        json["leaks"].as_array().unwrap().is_empty(),
        "doctor leaks: {json}"
    );
    assert!(!o.expected_trees.is_empty(), "invariant 7 coverage");
    for (p, t) in &o.expected_trees {
        assert_eq!(tree(p), *t, "tree {p:?}");
    }
    if o.accumulate {
        assert!(!o.rewritten_tips.is_empty(), "D-1 coverage");
        verify_accumulate_trial_merge_guard(&repo, &o.destination_oid, &o.rewritten_tips).unwrap();
        for t in &o.rewritten_tips {
            assert_eq!(
                trial(root, &o.destination_oid, &t.old_tip_oid),
                trial(root, &o.destination_oid, &t.new_tip_oid)
            );
        }
    }
}
pub fn save(f: &mut Fixture) {
    for b in f.before.branches.values_mut() {
        b.last_tip = Some(git(&f.main, &["rev-parse", &b.full_ref]));
    }
    for p in f.before.places.values_mut() {
        if let Some(c) = &mut p.head_cursor {
            c.head_oid = Some(git(Path::new(&p.path), &["rev-parse", "HEAD"]));
        }
    }
    f.before.sync_legacy_nodes();
    f.before.validate().unwrap();
    fs::write(
        f.common.join("vwt/family.json"),
        serde_json::to_vec(&f.before).unwrap(),
    )
    .unwrap();
}
pub fn node(f: &Fixture, tree_ref: &str, parents: &[&str], name: &str) -> String {
    let tree = git(&f.main, &["rev-parse", &format!("{tree_ref}^{{tree}}")]);
    let mut args = vec!["commit-tree", tree.as_str(), "-m", name];
    for p in parents {
        args.extend(["-p", *p]);
    }
    git(&f.main, &args)
}
pub fn set_tip(path: &Path, oid: &str) {
    git(path, &["reset", "--hard", oid]);
}
pub fn deferred(f: &mut Fixture, name: &str, oid: &str, parent: &str, place: &str, frontier: &str) {
    git(&f.main, &["branch", name, oid]);
    let mut b = f.before.branches["refs/heads/B"].clone();
    b.name = name.into();
    b.full_ref = local_branch_ref(name);
    b.last_tip = Some(oid.into());
    b.logical_parent = Some(local_branch_ref(parent));
    b.merge_target = b.logical_parent.clone();
    b.home = BranchHome::Deferred {
        place_id: place.into(),
    };
    b.fork_frontier = vec![frontier.into()];
    f.before.branches.insert(b.full_ref.clone(), b);
}
fn frontier(f: &mut Fixture, name: &str, oid: String) {
    let b = f.before.branches.get_mut(&local_branch_ref(name)).unwrap();
    b.fork_frontier = vec![oid];
}
pub fn fixture(graph: &str) -> Fixture {
    let mut f = Fixture::new();
    let a = f.before.branches["refs/heads/B"].fork_frontier[0].clone();
    let b = git(&f.b, &["rev-parse", "HEAD"]);
    let c = git(&f.c, &["rev-parse", "HEAD"]);
    match graph {
        "A-flat" => (),
        "A-late-revert" => {
            git(&f.main, &["merge", "--ff-only", &a]);
            git(&f.main, &["revert", "--no-edit", &a]);
        }
        "B" => {
            let c1 = node(&f, &c, &[&a], "parallel c1");
            let join = node(&f, &c, &[&c1, &b], "parallel join");
            let r = node(&f, &c, &[&b, &join], "internal merge-back r");
            set_tip(&f.b, &r);
            set_tip(&f.c, &join);
            frontier(&mut f, "C", a);
            assert_eq!(
                git(&f.main, &["show", "-s", "--format=%P", &r]),
                format!("{b} {join}")
            );
        }
        "C" => {
            let u = node(&f, &b, &[&a], "criss-cross u");
            let v = node(&f, &c, &[&a], "criss-cross v");
            let left = node(&f, &c, &[&u, &v], "criss-cross left");
            let right = node(&f, &c, &[&v, &u], "criss-cross right");
            set_tip(&f.main, &left);
            set_tip(&f.b, &right);
            let child = node(&f, &c, &[&right], "criss-cross child");
            set_tip(&f.c, &child);
            frontier(&mut f, "B", v.clone());
            frontier(&mut f, "C", right.clone());
            let bases: BTreeSet<_> = git(&f.main, &["merge-base", "--all", &left, &right])
                .lines()
                .map(str::to_owned)
                .collect();
            assert_eq!(bases, BTreeSet::from([u, v]));
            assert_eq!(bases.len(), 2);
        }
        "D" => {
            let base = f.before.branches["refs/heads/main"].fork_frontier[0].clone();
            let x = node(&f, &a, &[&base], "external x");
            deferred(&mut f, "x", &x, "main", "wt0", &base);
            let m = node(&f, &c, &[&b, &x], "external merge m");
            set_tip(&f.b, &m);
            let child = node(&f, &c, &[&m], "external child");
            set_tip(&f.c, &child);
            frontier(&mut f, "C", m);
        }
        _ => panic!("unknown graph"),
    }
    save(&mut f);
    fs::create_dir(f.main.join("ignored")).unwrap();
    fs::write(f.main.join("ignored/sentinel"), b"ignored baseline\0\n").unwrap();
    f
}
pub fn undo(f: &Fixture, id: &Option<String>) -> vibe_wt::WtResult<vibe_wt::UndoReport> {
    assert!(id.is_some());
    vibe_wt::run_undo(
        &f.main,
        &env(f),
        &vibe_wt::UndoOptions {
            op_id: id.clone(),
            ..Default::default()
        },
    )
}
fn duplicate<T: Clone>(items: &mut Vec<(PathBuf, T)>, source: &Path, target: &Path) {
    let value = items.iter().find(|x| x.0 == source).unwrap().1.clone();
    items.push((target.into(), value));
}
pub fn add_copy_expectations(f: &Fixture, o: &mut Wave5InvariantOracle, r: &SubtreeCopyReport) {
    for e in &r.copied {
        if let Some(p) = &e.worktree_path {
            let src = f
                .before
                .places
                .values()
                .find(|p| p.attachment.attached_branch() == Some(e.source_branch.as_str()))
                .unwrap();
            let source = Path::new(&src.path);
            duplicate(&mut o.expected_indexes, source, p);
            duplicate(&mut o.expected_status, source, p);
            duplicate(&mut o.expected_trees, source, p);
            o.expected_leases.push((
                p.clone(),
                LeaseState {
                    locked: false,
                    owner: None,
                },
            ));
        }
    }
}
fn matrix(graphs: &[&str], expected: usize) {
    let mut cells_verified = 0;
    for graph in graphs {
        for copy in [true, false] {
            for strategy in [SubtreeStrategy::AsIs, SubtreeStrategy::Accumulate] {
                let f = fixture(graph);
                let before = baseline(&f);
                verify_wave5_seven_invariants(&f.main, &before);
                let mut after = before.clone();
                let repo = RepoContext::discover(&f.main).unwrap();
                let selection = resolve_subtree_selection(
                    &repo,
                    &f.before,
                    "B",
                    SubtreeBy::Place,
                    "main",
                    false,
                )
                .unwrap();
                if strategy == SubtreeStrategy::Accumulate {
                    let plan = plan_accumulate_rewrite(&repo, &selection, "main", false).unwrap();
                    after.accumulate = true;
                    after.rewritten_tips = plan.rewritten_tips;
                    verify_wave5_seven_invariants(&f.main, &after);
                }
                let (id, preview, tips) = if copy {
                    let mut opts = f.copy();
                    opts.by = SubtreeBy::Place;
                    opts.strategy = strategy;
                    let r = run_subtree_copy(&f.main, &env(&f), &opts).unwrap();
                    add_copy_expectations(&f, &mut after, &r);
                    let tips: Vec<_> = r
                        .copied
                        .iter()
                        .map(|e| (e.source_branch.clone(), e.oid.clone()))
                        .collect();
                    (r.journal_op_id, r.preview, tips)
                } else {
                    let mut opts = f.mov();
                    opts.by = SubtreeBy::Place;
                    opts.strategy = strategy;
                    let r = run_subtree_move(&f.main, &env(&f), &opts).unwrap();
                    for e in &r.moved_branches {
                        if e.before_oid != e.after_oid {
                            let backup = e.backup_ref.as_ref().unwrap();
                            assert!(backup.starts_with("refs/vwt/backup/"));
                            assert_eq!(git(&f.main, &["rev-parse", backup]), e.before_oid);
                        }
                    }
                    let tips = r
                        .moved_branches
                        .iter()
                        .map(|e| (e.branch.clone(), e.after_oid.clone()))
                        .collect();
                    (r.journal_op_id, r.preview, tips)
                };
                assert_eq!(tips.len(), 2);
                if strategy == SubtreeStrategy::AsIs {
                    for (name, oid) in &tips {
                        assert_eq!(
                            Some(oid),
                            f.before.branches[&local_branch_ref(name)].last_tip.as_ref()
                        );
                    }
                } else {
                    for t in &after.rewritten_tips {
                        assert_eq!(
                            tips.iter().find(|x| x.0 == t.name).unwrap().1,
                            t.new_tip_oid
                        );
                    }
                }
                if *graph == "D" {
                    let m = f.before.branches["refs/heads/B"].last_tip.as_ref().unwrap();
                    let x = git(&f.main, &["rev-parse", "x"]);
                    assert!(
                        preview
                            .external_merges
                            .iter()
                            .any(|e| &e.merge_commit_oid == m && e.external_parent_oid == x)
                    );
                    let rewritten_m = &tips.iter().find(|x| x.0 == "B").unwrap().1;
                    assert_eq!(git(&f.main, &["rev-parse", &format!("{rewritten_m}^2")]), x);
                }
                if *graph == "A-late-revert" {
                    for (_, tip) in &tips {
                        let (_, tree) = trial(&f.main, &before.destination_oid, tip);
                        assert_eq!(
                            bytes(
                                &f.main,
                                &[
                                    "show",
                                    &format!("{}:value", String::from_utf8(tree).unwrap())
                                ]
                            ),
                            b"base\n"
                        );
                    }
                }
                verify_wave5_seven_invariants(&f.main, &after);
                undo(&f, &id).unwrap();
                let mut restored = before.clone();
                restored.accumulate = after.accumulate;
                restored.rewritten_tips = after.rewritten_tips;
                verify_wave5_seven_invariants(&f.main, &restored);
                for b in f.before.branches.values() {
                    assert_eq!(
                        git(&f.main, &["rev-parse", &b.full_ref]),
                        *b.last_tip.as_ref().unwrap()
                    );
                }
                cells_verified += 1;
            }
        }
    }
    assert!(cells_verified > 0);
    assert_eq!(cells_verified, expected);
}
#[test]
fn p5b3_matrix_family_a_and_late_revert_copy_move_and_undo() {
    matrix(&["A-flat", "A-late-revert"], 8);
}
#[test]
fn p5b3_matrix_family_b_parallel_roots_and_internal_merge_back() {
    matrix(&["B"], 4);
}
#[test]
fn p5b3_matrix_family_c_crisscross_multiple_merge_bases() {
    matrix(&["C"], 4);
}
#[test]
fn p5b3_matrix_family_d_external_second_parent_and_as_is_roundtrip() {
    matrix(&["D"], 4);
}
