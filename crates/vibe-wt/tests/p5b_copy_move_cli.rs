specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);

use vibe_wt::ops_subtree::{
    SubtreeCopyOptions, SubtreeCopyReport, SubtreeMoveOptions, SubtreeMoveReport, run_subtree_copy,
    run_subtree_move,
};

#[test]
fn p5b1_step0_copy_move_exports_compile() {
    let _copy: fn(
        &std::path::Path,
        &vibe_wt::WtEnv,
        &SubtreeCopyOptions,
    ) -> vibe_wt::WtResult<SubtreeCopyReport> = run_subtree_copy;
    let _move: fn(
        &std::path::Path,
        &vibe_wt::WtEnv,
        &SubtreeMoveOptions,
    ) -> vibe_wt::WtResult<SubtreeMoveReport> = run_subtree_move;
}

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use vibe_wt::{RepoContext, WtEnv, family::*, ops_subtree::*};
pub fn git(p: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(p)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().into()
}
pub struct Fixture {
    pub _tmp: tempfile::TempDir,
    pub main: PathBuf,
    pub a: PathBuf,
    pub b: PathBuf,
    pub c: PathBuf,
    pub common: PathBuf,
    pub before: FamilyDocument,
}
impl Fixture {
    pub fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let main = tmp.path().join("main");
        fs::create_dir(&main).unwrap();
        git(&main, &["init", "-b", "main"]);
        git(&main, &["config", "user.name", "Test"]);
        git(&main, &["config", "user.email", "test@example.org"]);
        fs::write(main.join("value"), "base\n").unwrap();
        fs::write(main.join(".gitignore"), "ignored\n").unwrap();
        git(&main, &["add", "."]);
        git(&main, &["commit", "-m", "base"]);
        let base = git(&main, &["rev-parse", "HEAD"]);
        let a = tmp.path().join("a");
        let b = tmp.path().join("b");
        let c = tmp.path().join("c");
        git(&main, &["worktree", "add", "-b", "A", a.to_str().unwrap()]);
        fs::write(a.join("earliest"), "early\n").unwrap();
        git(&a, &["add", "."]);
        git(&a, &["commit", "-m", "A-earliest"]);
        fs::write(a.join("ancestor-extra"), "ancestor\n").unwrap();
        git(&a, &["add", "."]);
        git(&a, &["commit", "-m", "A-first"]);
        fs::write(a.join("value"), "ancestor\n").unwrap();
        git(&a, &["commit", "-am", "A-change"]);
        let a_oid = git(&a, &["rev-parse", "HEAD"]);
        git(
            &main,
            &["worktree", "add", "-b", "B", b.to_str().unwrap(), "A"],
        );
        fs::write(b.join("owned"), "B\n").unwrap();
        git(&b, &["add", "."]);
        git(&b, &["commit", "-m", "B"]);
        let b_oid = git(&b, &["rev-parse", "HEAD"]);
        git(
            &main,
            &["worktree", "add", "-b", "C", c.to_str().unwrap(), "B"],
        );
        fs::write(c.join("child"), "C\n").unwrap();
        git(&c, &["add", "."]);
        git(&c, &["commit", "-m", "C"]);
        git(&a, &["revert", "--no-edit", &a_oid]);
        let common = main.join(".git");
        fs::create_dir_all(common.join("vwt")).unwrap();
        let mut d = FamilyDocument {
            revision: 1,
            next_id: 4,
            ..Default::default()
        };
        for (n, name, path, parent, frontier) in [
            (0, "main", &main, None, base.clone()),
            (1, "A", &a, Some(0), base),
            (2, "B", &b, Some(1), a_oid),
            (3, "C", &c, Some(2), b_oid),
        ] {
            let id = format!("wt{n}");
            let oid = git(path, &["rev-parse", "HEAD"]);
            let admin = PathBuf::from(git(path, &["rev-parse", "--absolute-git-dir"]));
            d.places.insert(
                id.clone(),
                PlaceRecord {
                    id: id.clone(),
                    reg_generation: 1,
                    git_id: if n == 0 {
                        "primary".into()
                    } else {
                        format!("worktrees/{}", admin.file_name().unwrap().to_str().unwrap())
                    },
                    path: path.to_string_lossy().into(),
                    label: name.into(),
                    parent_place: parent.map(|i| format!("wt{i}")),
                    created_from_oid: Some(frontier.clone()),
                    transfer_mode: if n == 0 {
                        TransferMode::Root
                    } else {
                        TransferMode::CommitsOnly
                    },
                    rainbow_slot: n,
                    reparented_from: None,
                    attachment: PlaceAttachment::Attached {
                        branch: name.into(),
                    },
                    head_cursor: Some(HeadCursor {
                        head_oid: Some(oid.clone()),
                        attached_branch: Some(name.into()),
                        reflog_tip_entry: None,
                    }),
                    created_at_ms: 0,
                },
            );
            let edge = parent.map(|i| local_branch_ref(["main", "A", "B"][i as usize]));
            d.branches.insert(
                local_branch_ref(name),
                BranchRecord {
                    full_ref: local_branch_ref(name),
                    name: name.into(),
                    last_tip: Some(oid),
                    logical_parent: edge.clone(),
                    merge_target: edge,
                    fork_frontier: vec![frontier],
                    fork_confidence: ForkConfidence::Recorded,
                    home: BranchHome::Active { place_id: id },
                    shelf_id: None,
                    remote_cache: None,
                    updated_at_ms: 0,
                },
            );
        }
        d.sync_legacy_nodes();
        d.validate().unwrap();
        fs::write(
            common.join("vwt/family.json"),
            serde_json::to_vec(&d).unwrap(),
        )
        .unwrap();
        Self {
            _tmp: tmp,
            main,
            a,
            b,
            c,
            common,
            before: d,
        }
    }
    pub fn copy(&self) -> SubtreeCopyOptions {
        SubtreeCopyOptions {
            selector: "B".into(),
            to: "main".into(),
            by: SubtreeBy::Branch,
            create_worktrees: true,
            ..Default::default()
        }
    }
    pub fn mov(&self) -> SubtreeMoveOptions {
        SubtreeMoveOptions {
            selector: "B".into(),
            to: "main".into(),
            by: SubtreeBy::Branch,
            ..Default::default()
        }
    }
    pub fn doc(&self) -> FamilyDocument {
        FamilyStore::new(&self.common).read().unwrap()
    }
    pub fn assert_rollback(&self) {
        let d = self.doc();
        assert_eq!(d.places, self.before.places);
        assert_eq!(d.branches, self.before.branches);
        for b in self.before.branches.values() {
            assert_eq!(
                git(&self.main, &["rev-parse", &b.full_ref]),
                b.last_tip.as_ref().unwrap().as_str()
            );
        }
        assert!(
            vibe_wt::ops_journal::read_pending_subtree_op_readonly(&self.common)
                .unwrap()
                .is_none()
        );
    }
    #[cfg(unix)]
    pub fn links(&self, tracked: bool) {
        fs::create_dir_all(self.b.join("ignored/sub")).unwrap();
        std::os::unix::fs::symlink(self.a.join("value"), self.b.join("ignored/sub/absolute"))
            .unwrap();
        std::os::unix::fs::symlink("../../../a/value", self.b.join("ignored/sub/relative"))
            .unwrap();
        if tracked {
            git(&self.b, &["add", "-f", "ignored"]);
            git(&self.b, &["commit", "-m", "links"]);
        }
    }
}
pub fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn walk(root: &Path, p: &Path, result: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for e in fs::read_dir(p).unwrap() {
            let p = e.unwrap().path();
            let m = fs::symlink_metadata(&p).unwrap();
            if m.is_dir() {
                walk(root, &p, result);
            } else if m.is_file() {
                result.insert(p.strip_prefix(root).unwrap().into(), fs::read(p).unwrap());
            }
        }
    }
    let mut result = BTreeMap::new();
    walk(root, root, &mut result);
    result
}
fn undo(f: &Fixture) -> vibe_wt::WtResult<vibe_wt::UndoReport> {
    vibe_wt::run_undo(&f.main, &WtEnv::empty(), &vibe_wt::UndoOptions::default())
}
#[test]
#[cfg(unix)]
fn p5b1_copy_as_is_and_accumulate_with_worktrees_uncommitted_symlinks_and_undo_gate() {
    for strategy in [SubtreeStrategy::AsIs, SubtreeStrategy::Accumulate] {
        let f = Fixture::new();
        fs::write(f.b.join("value"), "base\n").unwrap();
        git(&f.b, &["commit", "-am", "B-late-revert"]);
        git(&f.b, &["mv", "owned", "renamed"]);
        git(&f.b, &["rm", "ancestor-extra"]);
        fs::remove_file(f.b.join("earliest")).unwrap();
        use std::os::unix::fs::PermissionsExt;
        let hook = f.common.join("hooks/post-checkout");
        let receipt = f._tmp.path().join("hook-ran");
        fs::write(
            &hook,
            format!("#!/bin/sh\necho called > '{}'\n", receipt.display()),
        )
        .unwrap();
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
        std::os::unix::fs::symlink(f.a.join("value"), f.b.join("absolute")).unwrap();
        std::os::unix::fs::symlink("../a/value", f.b.join("relative")).unwrap();
        fs::write(f.b.join("dirty"), "local\n").unwrap();
        let mut o = f.copy();
        o.strategy = strategy;
        o.with_uncommitted = true;
        o.dry_run = true;
        let before = snapshot(&f.common);
        run_subtree_copy(&f.main, &WtEnv::empty(), &o).unwrap();
        assert_eq!(snapshot(&f.common), before);
        o.dry_run = false;
        let r = run_subtree_copy(&f.main, &WtEnv::empty(), &o).unwrap();
        assert_eq!(r.copied.len(), 2);
        let copy = r
            .copied
            .iter()
            .find(|e| e.source_branch == "B")
            .unwrap()
            .worktree_path
            .as_ref()
            .unwrap();
        assert_eq!(fs::read(copy.join("dirty")).unwrap(), b"local\n");
        assert_eq!(fs::read(f.b.join("dirty")).unwrap(), b"local\n");
        assert!(!receipt.exists());
        assert!(!copy.join("owned").exists());
        assert!(!copy.join("ancestor-extra").exists());
        assert!(!copy.join("earliest").exists());
        assert_eq!(fs::read(copy.join("renamed")).unwrap(), b"B\n");
        let trial = git(&f.main, &["merge-tree", "--write-tree", "main", "B-copy"]);
        assert_eq!(
            git(
                &f.main,
                &["show", &format!("{}:value", trial.lines().next().unwrap())]
            ),
            "base"
        );
        for name in ["absolute", "relative"] {
            assert!(
                !fs::symlink_metadata(copy.join(name))
                    .unwrap()
                    .file_type()
                    .is_symlink()
            );
            assert_eq!(fs::read(copy.join(name)).unwrap(), b"base\n");
            assert!(
                fs::symlink_metadata(f.b.join(name))
                    .unwrap()
                    .file_type()
                    .is_symlink()
            );
        }
        assert!(undo(&f).is_err());
        assert!(run_subtree_copy(&f.main, &WtEnv::empty(), &o).is_err());
        for e in &r.copied {
            git(e.worktree_path.as_ref().unwrap(), &["reset", "--hard"]);
            git(e.worktree_path.as_ref().unwrap(), &["clean", "-fdx"]);
        }
        undo(&f).unwrap();
        for e in &r.copied {
            assert!(!e.worktree_path.as_ref().unwrap().exists());
        }
        assert!(
            vibe_wt::slots::SlotAllocator::new(&f.common, "main", 100)
                .list()
                .unwrap()
                .is_empty()
        );
    }
}
#[test]
#[cfg(unix)]
fn p5b1_move_as_is_and_accumulate_backup_refs_lease_refusal_consecutive_move_and_undo() {
    let f = Fixture::new();
    f.links(false);
    let r = run_subtree_move(&f.main, &WtEnv::empty(), &f.mov()).unwrap();
    assert_eq!(r.moved_branches[0].materialized_symlinks.len(), 2);
    undo(&f).unwrap();
    assert_eq!(
        f.doc().branches["refs/heads/B"].logical_parent,
        Some("refs/heads/A".into())
    );
    let tracked = Fixture::new();
    tracked.links(true);
    let r = run_subtree_move(&tracked.main, &WtEnv::empty(), &tracked.mov()).unwrap();
    assert_eq!(r.moved_branches[0].materialized_symlinks.len(), 2);
    assert!(undo(&tracked).is_err());
    let mut f = Fixture::new();
    let entry = f.before.branches["refs/heads/B"].fork_frontier[0].clone();
    f.before
        .branches
        .get_mut("refs/heads/C")
        .unwrap()
        .fork_frontier = vec![entry.clone()];
    let earlier = git(&f.main, &["rev-parse", &format!("{entry}^")]);
    let tree = git(&f.main, &["rev-parse", &format!("{earlier}^{{tree}}")]);
    let tip = git(
        &f.main,
        &["commit-tree", &tree, "-p", &earlier, "-m", "second entry"],
    );
    git(&f.main, &["update-ref", "refs/heads/D", &tip]);
    let mut d = f.before.branches["refs/heads/C"].clone();
    d.full_ref = "refs/heads/D".into();
    d.name = "D".into();
    d.last_tip = Some(tip);
    d.fork_frontier = vec![earlier];
    d.home = BranchHome::Deferred {
        place_id: "wt2".into(),
    };
    f.before.branches.insert(d.full_ref.clone(), d);
    fs::write(
        f.common.join("vwt/family.json"),
        serde_json::to_vec(&f.before).unwrap(),
    )
    .unwrap();
    let mut o = f.mov();
    o.strategy = SubtreeStrategy::Accumulate;
    let lease = vibe_wt::lease::acquire_agent_lease(&f.common, &f.b, Some("B"), "test").unwrap();
    assert!(run_subtree_move(&f.main, &WtEnv::empty(), &o).is_err());
    drop(lease);
    let status = git(&f.b, &["status", "--porcelain=v1"]);
    let files = fs::read(f.b.join("value")).unwrap();
    let r = run_subtree_move(&f.main, &WtEnv::empty(), &o).unwrap();
    assert!(!r.backup_refs.is_empty());
    assert_eq!(git(&f.b, &["status", "--porcelain=v1"]), status);
    assert_eq!(fs::read(f.b.join("value")).unwrap(), files);
    let repo = RepoContext::discover(&f.main).unwrap();
    let selection =
        resolve_subtree_selection(&repo, &f.doc(), "B", SubtreeBy::Branch, "main", false).unwrap();
    plan_accumulate_rewrite(&repo, &selection, "main", false).unwrap();
    undo(&f).unwrap();
    for b in f.before.branches.values() {
        assert_eq!(
            git(&f.main, &["rev-parse", &b.full_ref]),
            b.last_tip.as_ref().unwrap().as_str()
        );
    }
}
#[test]
fn p5b1_cli_copy_move_and_family_reparent_alias_roundtrip() {
    use clap::Parser;
    let f = Fixture::new();
    for args in [
        vec![
            "copy",
            "B",
            "--to",
            "main",
            "--by",
            "branch",
            "--dry-run",
            "--json",
        ],
        vec![
            "move",
            "B",
            "--to",
            "main",
            "--by",
            "branch",
            "--dry-run",
            "--json",
        ],
        vec![
            "move",
            "B",
            "--to",
            "main",
            "--by",
            "branch",
            "--strategy",
            "accumulate",
        ],
        vec![
            "family",
            "reparent",
            "B",
            "--to",
            "main",
            "--strategy",
            "as-is",
        ],
    ] {
        let mut argv = vec!["vwt", "-C", f.main.to_str().unwrap()];
        argv.extend(args);
        let cli = vibe_wt::cli::WtCli::try_parse_from(argv).unwrap();
        vibe_wt::cli::run_from_args(cli, &WtEnv::empty()).unwrap();
    }
}

#[test]
fn deferred_branches_share_a_place_without_becoming_active_copies() {
    for all in [false, true] {
        let mut f = Fixture::new();
        git(&f.main, &["worktree", "remove", f.c.to_str().unwrap()]);
        f.before.places.remove("wt3");
        f.before.branches.get_mut("refs/heads/C").unwrap().home = BranchHome::Deferred {
            place_id: "wt2".into(),
        };
        git(&f.main, &["branch", "D", "C"]);
        let mut d = f.before.branches["refs/heads/C"].clone();
        d.full_ref = "refs/heads/D".into();
        d.name = "D".into();
        f.before.branches.insert(d.full_ref.clone(), d);
        f.before.sync_legacy_nodes();
        f.before.validate().unwrap();
        fs::write(
            f.common.join("vwt/family.json"),
            serde_json::to_vec(&f.before).unwrap(),
        )
        .unwrap();
        let mut o = f.copy();
        o.all_living_branches = all;
        let r = run_subtree_copy(&f.main, &WtEnv::empty(), &o).unwrap();
        assert_eq!(
            r.copied
                .iter()
                .filter(|e| e.worktree_path.is_some())
                .count(),
            if all { 3 } else { 1 }
        );
        let d = f.doc();
        for name in ["C-copy", "D-copy"] {
            assert_eq!(
                matches!(
                    d.branches[&local_branch_ref(name)].home,
                    BranchHome::Active { .. }
                ),
                all
            );
        }
        undo(&f).unwrap();
    }
}

#[test]
#[cfg(unix)]
fn explicit_hooks_and_only_root_move() {
    use std::os::unix::fs::PermissionsExt;
    let f = Fixture::new();
    let receipt = f._tmp.path().join("explicit-hook");
    let hook = f.common.join("hooks/post-checkout");
    fs::write(
        &hook,
        format!("#!/bin/sh\necho called > '{}'\n", receipt.display()),
    )
    .unwrap();
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    let mut o = f.copy();
    o.run_hooks = true;
    run_subtree_copy(&f.main, &WtEnv::empty(), &o).unwrap();
    assert!(receipt.exists());
    undo(&f).unwrap();
    let mut o = f.mov();
    o.descendants_together = false;
    let report = run_subtree_move(&f.main, &WtEnv::empty(), &o).unwrap();
    assert_eq!(report.moved_branches.len(), 1);
    assert!(
        report
            .preview
            .external_dependents
            .iter()
            .any(|b| b.name == "C")
    );
    assert_eq!(
        f.doc().branches["refs/heads/C"],
        f.before.branches["refs/heads/C"]
    );
}
