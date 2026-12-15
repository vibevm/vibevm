specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);

#[path = "p5b_wave5_subtree_matrix.rs"]
pub mod support;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    process::Command,
};
pub use support::{Fixture, bytes, env, fixture, git, output};
use vibe_wt::{family::*, ops_subtree::*, *};

// Every assertion, including the independent oracle, has a reproducible boundary.
pub fn step<T>(seed: u64, n: usize, op: &str, action: impl FnOnce() -> T) -> T {
    eprintln!("seed={seed} step={n} op={op}");
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(action)) {
        Ok(v) => v,
        Err(e) => {
            let why = e
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()));
            panic!("seed={seed} step={n} op={op}: {why:?}");
        }
    }
}
pub fn cli(root: &Path, args: &[&str]) {
    let home = tempfile::tempdir().unwrap();
    let r = Command::new(env!("CARGO_BIN_EXE_vwt"))
        .arg("-C")
        .arg(root)
        .args(args)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap())
        .env("HOME", home.path())
        .env("XDG_CONFIG_HOME", home.path())
        .env("VIBE_SETTINGS", home.path())
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .unwrap();
    assert!(r.status.success(), "vwt {args:?}: {r:?}");
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct File {
    pub bytes: Vec<u8>,
    pub link: Option<PathBuf>,
    pub mode: u32,
}
pub fn files(root: &Path) -> BTreeMap<PathBuf, File> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<PathBuf, File>) {
        if !dir.exists() {
            return;
        }
        for e in fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.file_name().unwrap() == ".git" {
                continue;
            }
            let m = fs::symlink_metadata(&p).unwrap();
            if m.is_dir() {
                walk(root, &p, out);
                continue;
            }
            #[cfg(unix)]
            let mode = {
                use std::os::unix::fs::PermissionsExt;
                u32::from(m.permissions().mode() & 0o111 != 0)
            };
            #[cfg(not(unix))]
            let mode = u32::from(m.permissions().readonly());
            out.insert(
                p.strip_prefix(root).unwrap().into(),
                File {
                    bytes: fs::read(&p).unwrap(),
                    link: m.is_symlink().then(|| fs::read_link(&p).unwrap()),
                    mode,
                },
            );
        }
    }
    let mut result = BTreeMap::new();
    walk(root, root, &mut result);
    result
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Checkout {
    pub files: BTreeMap<PathBuf, File>,
    pub index: Vec<u8>,
    pub ignored: Vec<u8>,
    pub status: Vec<u8>,
    pub tree: String,
}
#[derive(Clone)]
pub struct Snapshot {
    pub checkouts: BTreeMap<PathBuf, Checkout>,
    pub reachable: BTreeSet<String>,
    pub refs: Vec<u8>,
    pub family: FamilyDocument,
    pub shelves: BTreeMap<PathBuf, File>,
}
pub fn snapshot(f: &Fixture) -> Snapshot {
    let repo = RepoContext::discover(&f.main).unwrap();
    let family = reconcile(&FamilyStore::new(&f.common)).unwrap();
    Snapshot {
        checkouts: repo
            .list_worktrees()
            .unwrap()
            .into_iter()
            .map(|w| {
                let p = w.path;
                let c = Checkout {
                    files: files(&p),
                    ignored: bytes(&p, &["ls-files", "-o", "-i", "--exclude-standard", "-z"]),
                    index: bytes(&p, &["ls-files", "--stage", "-z"]),
                    status: bytes(&p, &["status", "--porcelain=v1", "-z"]),
                    tree: git(&p, &["rev-parse", "HEAD^{tree}"]),
                };
                (p, c)
            })
            .collect(),
        reachable: git(&f.main, &["rev-list", "--all"])
            .lines()
            .map(str::to_owned)
            .collect(),
        refs: bytes(
            &f.main,
            &[
                "for-each-ref",
                "--format=%(refname) %(objectname)",
                "refs/heads",
            ],
        ),
        family,
        shelves: files(&f.common.join("vwt/shelves")),
    }
}
// Invariants 1–7: reachability, three dirty layers, ignored bytes/links,
// place bijection, unique slots, fsck/doctor, and independent tree expectations.
pub fn oracle(f: &Fixture, before: &Snapshot, touched: &[PathBuf]) {
    let repo = RepoContext::discover(&f.main).unwrap();
    let d = reconcile(&FamilyStore::new(&f.common)).unwrap();
    verify_family_invariants(&repo, &[]).unwrap();
    let reachable: BTreeSet<_> = git(&f.main, &["rev-list", "--all"])
        .lines()
        .map(str::to_owned)
        .collect();
    assert!(
        before.reachable.is_subset(&reachable),
        "lost commits: {:?}",
        before.reachable.difference(&reachable).collect::<Vec<_>>()
    );
    let live: BTreeSet<_> = git(&f.main, &["worktree", "list", "--porcelain"])
        .lines()
        .filter_map(|s| s.strip_prefix("worktree "))
        .map(|s| fs::canonicalize(s).unwrap())
        .collect();
    let places: BTreeSet<_> = d
        .places
        .values()
        .filter(|p| !matches!(p.attachment, PlaceAttachment::Missing))
        .map(|p| fs::canonicalize(&p.path).unwrap())
        .collect();
    assert_eq!(live, places);
    assert_eq!(
        d.places
            .values()
            .map(|p| p.rainbow_slot)
            .collect::<BTreeSet<_>>()
            .len(),
        d.places.len()
    );
    let slots = SlotAllocator::new(&f.common, &repo.repo_name, 100)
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
    let after = snapshot(f);
    for (p, old) in &before.checkouts {
        if let Some(new) = after.checkouts.get(p) {
            if !touched.contains(p) {
                assert_eq!(old, new, "untouched checkout {p:?}");
            }
            for name in old.ignored.split(|b| *b == 0).filter(|s| !s.is_empty()) {
                let name = Path::new(std::str::from_utf8(name).unwrap());
                if let Some(wanted) = old.files.get(name) {
                    assert_eq!(
                        new.files[name].bytes, wanted.bytes,
                        "ignored {p:?}/{name:?}"
                    );
                }
            }
        }
    }
    // files() reads every link target, detecting dangling links in new checkouts too.
    for (p, old) in &before.shelves {
        if let Some(new) = after.shelves.get(p) {
            assert_eq!(old, new, "shelf {p:?}");
        }
    }
    let fsck = output(&f.main, &["fsck", "--strict", "--no-dangling"]);
    assert!(fsck.status.success(), "fsck: {fsck:?}");
    assert!(fsck.stderr.is_empty(), "fsck diagnostics: {fsck:?}");
    let isolated = tempfile::tempdir().unwrap();
    let doctor = Command::new(env!("CARGO_BIN_EXE_vwt"))
        .arg("-C")
        .arg(&f.main)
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
    assert!(doctor.status.success(), "doctor: {doctor:?}");
    let report: serde_json::Value = serde_json::from_slice(&doctor.stdout).unwrap();
    assert_eq!(report["leaks"], serde_json::json!([]));
}
pub fn roundtrip(f: &Fixture, before: &Snapshot) {
    run_undo(&f.main, &env(f), &UndoOptions::default()).unwrap();
    oracle(f, before, &[]);
    let after = snapshot(f);
    assert_eq!(after.refs, before.refs);
    assert_eq!(after.checkouts, before.checkouts);
    assert_eq!(after.shelves, before.shelves);
    for (name, b) in &before.family.branches {
        assert_eq!(after.family.branches[name].fork_frontier, b.fork_frontier);
        assert_eq!(
            after.family.branches[name].fork_confidence,
            b.fork_confidence
        );
    }
}
pub fn dirty(p: &Path) {
    fs::write(p.join("owned"), b"staged\0\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(p.join("owned"), fs::Permissions::from_mode(0o755)).unwrap();
    }
    git(p, &["add", "owned"]);
    fs::write(p.join("owned"), b"working\0\n").unwrap();
    fs::write(p.join("локальный.txt"), b"untracked\0\n").unwrap();
    fs::create_dir_all(p.join("ignored")).unwrap();
    fs::write(p.join("ignored/cache"), b"cache\0\n").unwrap();
}
pub fn dirty_equal(before: &Snapshot, p: &Path) {
    for name in ["owned", "локальный.txt", "ignored/cache"] {
        assert_eq!(
            fs::read(p.join(name)).unwrap(),
            before.checkouts[p].files[Path::new(name)].bytes
        );
    }
    assert_eq!(bytes(p, &["show", ":owned"]), b"staged\0\n");
}
// Independent porcelain cherry-pick in an isolated clone, not the production
// merge-tree/replay planner; retain every intermediate tree and subject.
pub fn own_reference(
    f: &Fixture,
    names: &[String],
    dst: &str,
) -> BTreeMap<String, Vec<(String, String)>> {
    let dir = tempfile::tempdir().unwrap();
    git(
        dir.path(),
        &[
            "clone",
            "--shared",
            "--no-checkout",
            f.main.to_str().unwrap(),
            "reference",
        ],
    );
    let p = dir.path().join("reference");
    git(&p, &["config", "user.name", "Test"]);
    git(&p, &["config", "user.email", "test@example.org"]);
    let doc = f.doc();
    let mut tips = BTreeMap::<String, String>::new();
    let mut result = BTreeMap::new();
    for name in names {
        let b = &doc.branches[&local_branch_ref(name)];
        let base = b
            .logical_parent
            .as_ref()
            .and_then(|p| tips.get(p))
            .cloned()
            .unwrap_or_else(|| git(&f.main, &["rev-parse", dst]));
        git(&p, &["checkout", "--detach", &base]);
        let chain = git(&f.main, &["rev-list", "--first-parent", name]);
        let mut commits: Vec<_> = chain
            .lines()
            .take_while(|oid| !b.fork_frontier.iter().any(|f| f == oid))
            .collect();
        commits.reverse();
        let mut steps = vec![];
        for oid in commits {
            let parents = git(&f.main, &["show", "-s", "--format=%P", oid]);
            let mut args = vec!["cherry-pick", "--allow-empty", "--keep-redundant-commits"];
            if parents.split_whitespace().count() > 1 {
                args.extend(["-m", "1"]);
            }
            args.push(oid);
            git(&p, &args);
            steps.push((
                git(&p, &["rev-parse", "HEAD^{tree}"]),
                git(&p, &["show", "-s", "--format=%s", "HEAD"]),
            ));
        }
        if steps.is_empty() {
            steps.push((git(&p, &["rev-parse", "HEAD^{tree}"]), String::new()));
        }
        tips.insert(b.full_ref.clone(), git(&p, &["rev-parse", "HEAD"]));
        result.insert(name.clone(), steps);
    }
    result
}
pub fn tree_oid(root: &Path, revision: &str) -> String {
    git(root, &["rev-parse", &format!("{revision}^{{tree}}")])
}
pub fn verify_own(
    f: &Fixture,
    expected: &BTreeMap<String, Vec<(String, String)>>,
    suffix: &str,
    dst: &str,
) {
    let d = f.doc();
    for (name, states) in expected {
        let target = format!("{name}{suffix}");
        let mut cursor = git(&f.main, &["rev-parse", &target]);
        for (tree, subject) in states.iter().rev() {
            assert_eq!(
                git(&f.main, &["rev-parse", &format!("{cursor}^{{tree}}")]),
                *tree
            );
            if subject.is_empty() {
                continue;
            }
            assert_eq!(
                git(&f.main, &["show", "-s", "--format=%s", &cursor]),
                *subject
            );
            let parents = git(&f.main, &["show", "-s", "--format=%P", &cursor]);
            assert_eq!(parents.split_whitespace().count(), 1);
            cursor = parents;
        }
        let parent = d.branches[&local_branch_ref(&target)]
            .logical_parent
            .as_ref()
            .unwrap();
        let parent_name = parent.strip_prefix("refs/heads/").unwrap();
        assert!(
            parent_name == dst
                || expected
                    .keys()
                    .any(|n| format!("{n}{suffix}") == parent_name)
        );
        assert_eq!(cursor, git(&f.main, &["rev-parse", parent]));
    }
}
struct SplitMix64(u64);
impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
    fn pick(&mut self, n: usize) -> usize {
        self.next() as usize % n
    }
}
#[test]
fn p6b1_six_seeded_random_trees_and_operation_sequences() {
    for seed in [101, 202, 303, 404, 505, 606] {
        let f = fixture("A-flat");
        let mut rng = SplitMix64(seed);
        let mut paths = vec![f.main.clone(), f.a.clone(), f.b.clone(), f.c.clone()];
        let mut n = 0;
        for i in 0..4 {
            let parent = paths[rng.pick(paths.len())].clone();
            let name = format!("seed-{seed}-{i}");
            let before = snapshot(&f);
            let p = step(seed, n, "switch -c", || {
                let r = run_switch(
                    &parent,
                    &env(&f),
                    &SwitchOptions {
                        target: name.clone(),
                        create: true,
                        child: true,
                        no_stash: true,
                        path: Some(f._tmp.path().join(&name)),
                        ..Default::default()
                    },
                )
                .unwrap();
                oracle(&f, &before, &[]);
                r.target_path
            });
            n += 1;
            step(seed, n, "commit random child", || {
                let before = snapshot(&f);
                fs::write(p.join(format!("file-{i}.txt")), rng.next().to_le_bytes()).unwrap();
                git(&p, &["add", "."]);
                git(&p, &["commit", "-m", &name]);
                oracle(&f, &before, std::slice::from_ref(&p));
            });
            n += 1;
            paths.push(p);
        }
        let leaf = paths.last().unwrap();
        let leaf_name = git(leaf, &["branch", "--show-current"]);
        dirty(leaf);
        let dirty_before = snapshot(&f).checkouts[leaf].clone();
        for command in [
            format!("branch create deferred --from {leaf_name} --target {leaf_name}"),
            "switch --here deferred".into(),
            format!("switch --here {leaf_name}"),
            "branch rename deferred renamed".into(),
            "branch delete renamed".into(),
        ] {
            let op = command.as_str();
            let args: Vec<_> = command.split_whitespace().collect();
            let before = snapshot(&f);
            step(seed, n, op, || {
                cli(leaf, &args);
                oracle(
                    &f,
                    &before,
                    if op.starts_with("switch") {
                        std::slice::from_ref(leaf)
                    } else {
                        &[]
                    },
                );
                if op.starts_with("branch delete") {
                    roundtrip(&f, &before);
                }
            });
            n += 1;
        }
        assert_eq!(snapshot(&f).checkouts[leaf], dirty_before);
        // Mandatory strategy/selector tickets are shuffled, never silently skipped.
        let mut tickets: Vec<_> = (0..12).collect();
        for i in (1..tickets.len()).rev() {
            let j = rng.pick(i + 1);
            tickets.swap(i, j);
        }
        for ticket in tickets {
            let copy = ticket % 2 == 0;
            let by = if ticket % 4 < 2 {
                SubtreeBy::Place
            } else {
                SubtreeBy::Branch
            };
            let strategy = [
                SubtreeStrategy::AsIs,
                SubtreeStrategy::Accumulate,
                SubtreeStrategy::Own,
            ][ticket / 4];
            let op = format!("{} {strategy:?} {by:?}", if copy { "copy" } else { "move" });
            step(seed, n, &op, || {
                let before = snapshot(&f);
                let repo = RepoContext::discover(&f.main).unwrap();
                let selection =
                    resolve_subtree_selection(&repo, &f.doc(), "B", by, "main", false).unwrap();
                let names: Vec<_> = selection.branches.iter().map(|b| b.name.clone()).collect();
                let expected =
                    (strategy == SubtreeStrategy::Own).then(|| own_reference(&f, &names, "main"));
                let plan = (strategy == SubtreeStrategy::Accumulate)
                    .then(|| plan_accumulate_rewrite(&repo, &selection, "main", false).unwrap());
                let touched: Vec<_> = if copy {
                    vec![]
                } else {
                    selection.places.iter().map(|p| p.path.clone()).collect()
                };
                if copy {
                    let mut o = f.copy();
                    o.strategy = strategy;
                    o.by = by;
                    run_subtree_copy(&f.main, &env(&f), &o).unwrap();
                } else {
                    let mut o = f.mov();
                    o.strategy = strategy;
                    o.by = by;
                    run_subtree_move(&f.main, &env(&f), &o).unwrap();
                }
                oracle(&f, &before, &touched);
                if let Some(expected) = expected {
                    verify_own(&f, &expected, if copy { "-copy" } else { "" }, "main");
                }
                if let Some(plan) = plan {
                    verify_accumulate_trial_merge_guard(
                        &repo,
                        &git(&f.main, &["rev-parse", "main"]),
                        &plan.rewritten_tips,
                    )
                    .unwrap();
                }
                if strategy == SubtreeStrategy::AsIs {
                    for b in selection.branches {
                        let name = format!("{}{}", b.name, if copy { "-copy" } else { "" });
                        assert_eq!(tree_oid(&f.main, &name), tree_oid(&f.main, &b.tip_oid));
                    }
                }
                roundtrip(&f, &before);
            });
            n += 1;
        }
        step(seed, n, "move --catch-up dirty", || {
            dirty(&f.b);
            let before = snapshot(&f);
            let selection = resolve_subtree_selection(
                &RepoContext::discover(&f.main).unwrap(),
                &f.doc(),
                "B",
                SubtreeBy::Branch,
                "main",
                false,
            )
            .unwrap();
            let names: Vec<_> = selection.branches.iter().map(|b| b.name.clone()).collect();
            let expected = own_reference(&f, &names, "main");
            run_subtree_move_with_catch_up(
                &f.main,
                &env(&f),
                &SubtreeCatchUpOptions {
                    base: f.mov(),
                    catch_up: true,
                },
            )
            .unwrap();
            let touched: Vec<_> = selection.places.iter().map(|p| p.path.clone()).collect();
            oracle(&f, &before, &touched);
            dirty_equal(&before, &f.b);
            verify_own(&f, &expected, "", "main");
            roundtrip(&f, &before);
        });
        n += 1;
        step(seed, n, "prune --branches", || {
            let before = snapshot(&f);
            let r = run_prune_branches(
                &f.main,
                &env(&f),
                &PruneBranchesOptions {
                    min_age_secs: 0,
                    dry_run: false,
                },
            )
            .unwrap();
            assert!(!r.pruned.is_empty(), "{r:?}");
            oracle(&f, &before, &[]);
            roundtrip(&f, &before);
        });
        n += 1;
        step(seed, n, "merge eligible leaf", || {
            git(leaf, &["reset", "--hard"]);
            git(leaf, &["clean", "-fd"]);
            let before = snapshot(&f);
            let parent = before.family.branches[&local_branch_ref(&leaf_name)]
                .merge_target
                .as_ref()
                .unwrap();
            let target = before
                .family
                .places
                .values()
                .find(|p| {
                    p.attachment
                        .attached_branch()
                        .map(local_branch_ref)
                        .as_ref()
                        == Some(parent)
                })
                .unwrap();
            cli(leaf, &["merge", "--keep"]);
            oracle(&f, &before, &[PathBuf::from(&target.path)]);
        });
        n += 1;
        assert!(n >= 14);
    }
}
