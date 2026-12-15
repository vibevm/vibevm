specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use std::path::{Path, PathBuf};
use std::{fs, process::Command};
use vibe_wt::family::WorktreeTreeOracle as Tree;
use vibe_wt::{RepoContext, UndoOptions, WtEnv, WtError, family::*, ops_merge::*};
fn git_bytes(p: &Path, args: &[&str]) -> Vec<u8> {
    let o = Command::new("git")
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(p)
        .output()
        .unwrap();
    assert!(o.status.success(), "git {args:?}: {o:?}");
    o.stdout
}
fn git(p: &Path, args: &[&str]) -> String {
    String::from_utf8(git_bytes(p, args)).unwrap().trim().into()
}
struct Fixture {
    _dir: tempfile::TempDir,
    main: PathBuf,
    src: PathBuf,
    repo: RepoContext,
    env: WtEnv,
}
impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let main = dir.path().join("main");
        let src = dir.path().join("topic");
        fs::create_dir(&main).unwrap();
        git(&main, &["init", "-qb", "main"]);
        git(&main, &["config", "user.name", "Tester"]);
        git(&main, &["config", "user.email", "tester@example.org"]);
        git(&main, &["config", "commit.gpgsign", "false"]);
        for (name, bytes) in [
            ("base", "base\n"),
            ("other", "other\n"),
            (".gitignore", ".env.local\n.local-scratch.log\n"),
        ] {
            fs::write(main.join(name), bytes).unwrap();
        }
        git(&main, &["add", "."]);
        git(&main, &["commit", "-qm", "base"]);
        git(
            &main,
            &["worktree", "add", "-qb", "topic", src.to_str().unwrap()],
        );
        let repo = RepoContext::discover(&main).unwrap();
        ensure_initialized(&repo.git_common_dir).unwrap();
        reconcile(&FamilyStore::new(&repo.git_common_dir)).unwrap();
        let mut env = WtEnv::empty();
        env.home = Some(dir.path().join("home"));
        env.xdg_config_home = Some(dir.path().join("xdg"));
        Self {
            _dir: dir,
            main,
            src,
            repo,
            env,
        }
    }
    fn commit(&self, p: &Path, name: &str, bytes: &str) -> String {
        fs::write(p.join(name), bytes).unwrap();
        git(p, &["add", name]);
        git(p, &["commit", "-qm", name]);
        reconcile(&FamilyStore::new(&self.repo.git_common_dir)).unwrap();
        git(p, &["rev-parse", "HEAD"])
    }
    fn topic(&self) -> String {
        self.commit(&self.src, "topic-file", "topic\n")
    }
    fn options(&self) -> MergeOptions {
        MergeOptions {
            target: Some("main".into()),
            foreground: true,
            ..Default::default()
        }
    }
    fn green(&self, trees: &[(&Path, Tree)], oids: &[String]) {
        let doc = FamilyStore::new(&self.repo.git_common_dir).read().unwrap();
        let mut ex = SevenInvariantExpectations {
            must_reach_oids: oids.to_vec(),
            ..Default::default()
        };
        let places = &doc.places;
        for (path, tree) in trees {
            let place = places
                .values()
                .find(|p| Path::new(&p.path) == *path)
                .unwrap();
            ex.expected_places.push(ExpectedPlaceState {
                place_id: place.id.clone(),
                expected_oracle: Some(tree.clone()),
                ..Default::default()
            });
        }
        let report = verify_seven_invariants(&self.repo, &self.env, &ex).unwrap();
        assert_eq!(report.verified_oracles, trees.len());
    }
    fn undo(&self, r: &MergeReport) {
        assert!(r.undo_id.is_some());
        let opts = UndoOptions {
            op_id: r.undo_id.clone(),
            ..Default::default()
        };
        vibe_wt::run_undo(&self.main, &self.env, &opts).unwrap();
    }
    fn deleted(&self, branch: &str) {
        let r = format!("refs/heads/{branch}");
        assert!(git(&self.main, &["for-each-ref", "--format=%(refname)", &r]).is_empty());
    }
}
fn tree(p: &Path) -> Tree {
    capture_worktree_oracle(p).unwrap()
}
fn edit(mut t: Tree, name: &str, bytes: &[u8]) -> Tree {
    t.entries.insert(
        name.into(),
        WorktreeEntryKind::RegularFile {
            executable: false,
            bytes: bytes.to_vec(),
        },
    );
    t
}
impl Fixture {
    fn switch(&self, branch: &str) {
        let opts = vibe_wt::InPlaceSwitchOptions {
            target: branch.into(),
            in_place: None,
            create: false,
            base: None,
            execute: vec![],
            no_cd: true,
            yes: false,
            is_tty: false,
        };
        vibe_wt::run_switch_in_place(&self.src, &self.env, &opts).unwrap();
    }
    fn secondary(&self, unmerged: bool) -> Tree {
        git(&self.src, &["branch", "secondary"]);
        self.switch("secondary");
        if unmerged {
            self.commit(&self.src, "secondary-file", "unmerged\n");
        }
        let t = tree(&self.src);
        self.switch("topic");
        t
    }
    fn branch_options(&self) -> MergeBranchOptions {
        MergeBranchOptions {
            source_branch: "topic".into(),
            target: Some("main".into()),
            ..Default::default()
        }
    }
}
// Case 1: committed work is integrated, trashed reversibly and restored byte-exact.
#[test]
fn case_01_committed_single_branch() {
    let f = Fixture::new();
    let old = tree(&f.main);
    let oid = f.commit(&f.src, "topic-file", "topic bytes\n");
    let src = tree(&f.src);
    let r = run_merge(&f.src, &f.env, &f.options()).unwrap();
    assert!(r.worktree_removed && r.removed_trash_id.is_some());
    f.deleted("topic");
    assert!(!f.src.exists());
    f.green(&[(&f.main, src.clone())], &[oid.clone()]);
    f.undo(&r);
    f.green(&[(&f.main, old), (&f.src, src)], &[oid]);
}
// Case 2: zero commits ahead still deletes the branch and trashes the place.
#[test]
fn case_02_no_changes() {
    let f = Fixture::new();
    let before = tree(&f.main);
    let r = run_merge(&f.src, &f.env, &f.options()).unwrap();
    assert!(r.no_changes && r.worktree_removed && r.removed_trash_id.is_some());
    f.deleted("topic");
    f.green(&[(&f.main, before.clone())], &[]);
    f.undo(&r);
    f.green(&[(&f.main, before.clone()), (&f.src, before)], &[]);
}
// Case 3: dirty refusal, squash backup, and clean src undo without losing dirty bytes.
#[test]
fn case_03_dirty_squash_backup_and_undo() {
    const DIRTY: &[u8] = b"dirty\0exact\n";
    let f = Fixture::new();
    let main = tree(&f.main);
    let oid = f.commit(&f.src, "topic-file", "committed\n");
    let clean = tree(&f.src);
    fs::write(f.src.join("base"), DIRTY).unwrap();
    let dirty = tree(&f.src);
    assert!(matches!(
        run_merge(&f.src, &f.env, &f.options()),
        Err(WtError::DirtyWorktree { .. })
    ));
    f.green(
        &[(&f.main, main.clone()), (&f.src, dirty.clone())],
        &[oid.clone()],
    );
    let opts = MergeOptions {
        squash: true,
        ..f.options()
    };
    let r = run_merge(&f.src, &f.env, &opts).unwrap();
    let backup = r.backup_ref.as_ref().unwrap();
    assert!(backup.starts_with("refs/vwt/backup/"));
    assert!(r.worktree_removed);
    f.deleted("topic");
    let snapshot = format!("{backup}:base");
    assert_eq!(git_bytes(&f.main, &["show", &snapshot]), DIRTY);
    f.green(&[(&f.main, dirty)], &[oid.clone()]);
    f.undo(&r);
    assert_eq!(git(&f.src, &["rev-parse", "HEAD"]), oid);
    assert!(git(&f.src, &["status", "--porcelain"]).is_empty());
    assert_eq!(git_bytes(&f.main, &["show", &snapshot]), DIRTY);
    f.green(&[(&f.main, main), (&f.src, clean)], &[oid]);
}
// Case 4: all branches belonging to the removed place are restored by undo.
#[test]
fn case_04_secondary_merged_branch() {
    let f = Fixture::new();
    let main = tree(&f.main);
    f.secondary(false);
    let oid = f.topic();
    let src = tree(&f.src);
    let r = run_merge(&f.src, &f.env, &f.options()).unwrap();
    assert_eq!(r.also_deleted_branches, ["secondary"]);
    assert!(r.worktree_removed);
    f.deleted("topic");
    f.deleted("secondary");
    f.green(&[(&f.main, src.clone())], &[oid.clone()]);
    f.undo(&r);
    assert_eq!(git(&f.src, &["branch", "--show-current"]), "topic");
    git(&f.main, &["rev-parse", "--verify", "secondary"]);
    f.green(&[(&f.main, main), (&f.src, src)], &[oid]);
}
// Case 5: unmerged secondary branch retains the place and becomes its checkout.
#[test]
fn case_05_secondary_unmerged_branch() {
    let f = Fixture::new();
    let main = tree(&f.main);
    let secondary = f.secondary(true);
    let oid = f.topic();
    let src = tree(&f.src);
    let r = run_merge(&f.src, &f.env, &f.options()).unwrap();
    assert!(!r.worktree_removed);
    assert_eq!(r.switched_to_branch.as_deref(), Some("secondary"));
    assert!(r.preserved_reason.as_ref().unwrap().contains("secondary"));
    f.deleted("topic");
    assert_eq!(git(&f.src, &["branch", "--show-current"]), "secondary");
    f.green(
        &[(&f.main, src.clone()), (&f.src, secondary)],
        &[oid.clone()],
    );
    f.undo(&r);
    assert_eq!(git(&f.src, &["branch", "--show-current"]), "topic");
    f.green(&[(&f.main, main), (&f.src, src)], &[oid]);
}
// Case 6: living family children protect the merged src place.
#[test]
fn case_06_living_children() {
    let f = Fixture::new();
    let main = tree(&f.main);
    let oid = f.topic();
    let src = tree(&f.src);
    let child = f._dir.path().join("child");
    let path = child.to_str().unwrap();
    git(&f.main, &["worktree", "add", "-qb", "child", path, "topic"]);
    reconcile(&FamilyStore::new(&f.repo.git_common_dir)).unwrap();
    let store = FamilyStore::new(&f.repo.git_common_dir);
    let doc = store.read().unwrap();
    let places = &doc.places;
    let parent = places
        .values()
        .find(|p| Path::new(&p.path) == f.src)
        .unwrap();
    let child_place = places
        .values()
        .find(|p| Path::new(&p.path) == child)
        .unwrap();
    reparent_node(&store, &child_place.id, &parent.id).unwrap();
    let child_tree = tree(&child);
    let r = run_merge(&f.src, &f.env, &f.options()).unwrap();
    assert!(
        !r.worktree_removed && r.preserved_reason.as_ref().unwrap().contains("children"),
        "{r:?}"
    );
    assert_eq!(git(&f.main, &["rev-parse", "HEAD"]), oid);
    f.green(
        &[
            (&f.main, src.clone()),
            (&f.src, src.clone()),
            (&child, child_tree.clone()),
        ],
        &[oid.clone()],
    );
    f.undo(&r);
    f.green(
        &[(&f.main, main), (&f.src, src), (&child, child_tree)],
        &[oid],
    );
}
// Case 7: selected outside-Git bytes carry; ignored unselected bytes stay in trash.
#[test]
fn case_07_carry_and_trash() {
    let f = Fixture::new();
    let main = tree(&f.main);
    let oid = f.topic();
    let target = edit(
        edit(tree(&f.src), "notes", b"notes\0\n"),
        ".env.local",
        b"PRIVATE=exact\n",
    );
    for (p, b) in [
        ("notes", b"notes\0\n".as_slice()),
        (".env.local", b"PRIVATE=exact\n"),
        (".local-scratch.log", b"scratch\0\n"),
    ] {
        fs::write(f.src.join(p), b).unwrap();
    }
    let src = tree(&f.src);
    let opts = MergeOptions {
        carry_paths: vec!["notes".into(), ".env.local".into()],
        ..f.options()
    };
    let r = run_merge(&f.src, &f.env, &opts).unwrap();
    assert!(r.worktree_removed && r.removed_trash_id.is_some());
    fn find(p: &Path, found: &mut Vec<PathBuf>) {
        for e in fs::read_dir(p).unwrap() {
            let e = e.unwrap();
            if e.file_type().unwrap().is_dir() {
                find(&e.path(), found);
            } else if e.file_name() == ".local-scratch.log" {
                found.push(e.path());
            }
        }
    }
    let mut payloads = vec![];
    find(f._dir.path(), &mut payloads);
    assert_eq!(payloads.len(), 1);
    assert!(
        payloads[0]
            .to_string_lossy()
            .contains(r.removed_trash_id.as_ref().unwrap())
    );
    assert_eq!(fs::read(&payloads[0]).unwrap(), b"scratch\0\n");
    f.green(&[(&f.main, target)], &[oid.clone()]);
    f.undo(&r);
    f.green(&[(&f.main, main), (&f.src, src)], &[oid]);
}
// Case 8: unrelated target edits survive merge and undo byte-exact.
#[test]
fn case_08_nonoverlapping_target_edit() {
    let f = Fixture::new();
    fs::write(f.main.join("other"), b"target dirty\0\n").unwrap();
    let main = tree(&f.main);
    let oid = f.topic();
    let src = tree(&f.src);
    let target = edit(src.clone(), "other", b"target dirty\0\n");
    let r = run_merge(&f.src, &f.env, &f.options()).unwrap();
    f.green(&[(&f.main, target)], &[oid.clone()]);
    f.undo(&r);
    f.green(&[(&f.main, main), (&f.src, src)], &[oid]);
}
fn batch_item(p: &Path) -> MergeBatchItem {
    MergeBatchItem {
        worktree_path: Some(p.into()),
        branch: None,
        target: Some("main".into()),
        rebase: false,
        squash: false,
        keep: false,
        carry_paths: vec![],
    }
}
// Case 9: overlapping target edit rejects one item but does not stop the batch.
#[test]
fn case_09_overlap_batch_continues() {
    let f = Fixture::new();
    let good = f._dir.path().join("good");
    git(
        &f.main,
        &["worktree", "add", "-qb", "good", good.to_str().unwrap()],
    );
    f.commit(&f.src, "base", "overlap\n");
    let oid = f.commit(&good, "independent", "good\n");
    fs::write(f.main.join("base"), b"user dirty\n").unwrap();
    let (main, src) = (tree(&f.main), tree(&f.src));
    let good_tree = tree(&good);
    let r = run_merge_batch(&f.main, &f.env, &[batch_item(&f.src), batch_item(&good)]).unwrap();
    let error = r.results[0].outcome.as_ref().unwrap_err();
    assert!(error.contains("overlapping"));
    let success = r.results[1].outcome.as_ref().unwrap();
    assert_eq!(success.group_id.as_ref(), Some(&r.group_id));
    f.green(
        &[
            (&f.main, edit(good_tree.clone(), "base", b"user dirty\n")),
            (&f.src, src.clone()),
        ],
        &[oid.clone()],
    );
    f.undo(success);
    f.green(
        &[(&f.main, main), (&f.src, src), (&good, good_tree)],
        &[oid],
    );
}
// Case 10: owner capability permits syncing a self-leased parent.
#[test]
fn case_10_self_leased_parent() {
    let mut f = Fixture::new();
    let main = tree(&f.main);
    let oid = f.topic();
    let src = tree(&f.src);
    let lease =
        vibe_wt::lease::acquire_agent_lease(&f.repo.git_common_dir, &f.main, Some("main"), "owner")
            .unwrap();
    f.env.lease_owners = Some(lease.owner_proof().into());
    let r = run_merge(&f.src, &f.env, &f.options()).unwrap();
    assert_eq!(r.target_worktree_synced.as_deref(), Some(f.main.as_path()));
    f.green(&[(&f.main, src.clone())], &[oid.clone()]);
    lease.release();
    f.undo(&r);
    f.green(&[(&f.main, main), (&f.src, src)], &[oid]);
}
// Case 11: foreign src lease refuses with no ref or file changes.
#[test]
fn case_11_foreign_source_lease() {
    let f = Fixture::new();
    let oid = f.topic();
    let (main, src) = (tree(&f.main), tree(&f.src));
    let refs = git(&f.main, &["show-ref"]);
    let _lease = vibe_wt::lease::acquire_agent_lease(
        &f.repo.git_common_dir,
        &f.src,
        Some("topic"),
        "foreign",
    )
    .unwrap();
    assert!(matches!(
        run_merge(&f.src, &f.env, &f.options()),
        Err(WtError::WorktreeLeased { .. })
    ));
    assert_eq!(git(&f.main, &["show-ref"]), refs);
    f.green(&[(&f.main, main), (&f.src, src)], &[oid]);
}
// Case 12a: deferred ref-only merge never alters foreign files in the former place.
#[test]
fn case_12a_clean_deferred_branch() {
    let f = Fixture::new();
    let main = tree(&f.main);
    f.secondary(false);
    let oid = f.topic();
    let target = tree(&f.src);
    f.switch("secondary");
    fs::write(f.src.join("foreign"), b"foreign\0\n").unwrap();
    let foreign = tree(&f.src);
    let r = run_merge_branch(&f.main, &f.env, &f.branch_options()).unwrap();
    f.deleted("topic");
    f.green(
        &[(&f.main, target), (&f.src, foreign.clone())],
        &[oid.clone()],
    );
    f.undo(&r);
    assert_eq!(git(&f.main, &["rev-parse", "topic"]), oid);
    f.green(&[(&f.main, main), (&f.src, foreign)], &[oid]);
}
// Case 12b: staged, working and untracked shelf layers remain private and exact.
#[test]
fn case_12b_nonempty_shelf_refuses() {
    let f = Fixture::new();
    f.secondary(false);
    f.commit(&f.src, "topic-file", "topic\n");
    fs::write(f.src.join("base"), b"staged\n").unwrap();
    git(&f.src, &["add", "base"]);
    fs::write(f.src.join("base"), b"working\n").unwrap();
    fs::write(f.src.join("private"), b"private\0\n").unwrap();
    f.switch("secondary");
    let doc = FamilyStore::new(&f.repo.git_common_dir).read().unwrap();
    let id = doc.branches["refs/heads/topic"].shelf_id.clone().unwrap();
    let shelf_dir = vibe_wt::ShelfStore::new(&f.repo.git_common_dir)
        .shelves_dir()
        .join(&id);
    let shelf = tree(&shelf_dir);
    let (main, src) = (tree(&f.main), tree(&f.src));
    let refs = git(&f.main, &["show-ref"]);
    assert!(matches!(
        run_merge_branch(&f.main, &f.env, &f.branch_options()),
        Err(WtError::MergePrecondition { .. })
    ));
    assert_eq!(git(&f.main, &["show-ref"]), refs);
    assert_eq!(tree(&shelf_dir), shelf);
    let entry = |bytes: &[u8]| ExpectedShelfEntry::RegularFile {
        executable: false,
        bytes: bytes.into(),
    };
    verify_seven_invariants(
        &f.repo,
        &f.env,
        &SevenInvariantExpectations {
            expected_shelves: vec![ExpectedShelfState {
                branch_full_ref: "refs/heads/topic".into(),
                shelf_id: id,
                expected_staged: vec![("base".into(), entry(b"staged\n"))],
                expected_working: vec![("base".into(), entry(b"working\n"))],
                expected_untracked: vec![("private".into(), entry(b"private\0\n"))],
            }],
            ..Default::default()
        },
    )
    .unwrap();
    f.green(&[(&f.main, main), (&f.src, src)], &[]);
}
// Case 13: differing physical and logical parents require an explicit choice.
#[test]
fn case_13_diverged_target() {
    let f = Fixture::new();
    git(&f.main, &["branch", "other-parent"]);
    vibe_wt::run_branch_set_target(&f.main, &f.env, "topic", "other-parent", false, false).unwrap();
    let main = tree(&f.main);
    let oid = f.topic();
    let src = tree(&f.src);
    let doc = FamilyStore::new(&f.repo.git_common_dir).read().unwrap();
    assert!(matches!(
        resolve_merge_target_choice(&f.repo, &doc, &f.src, "topic", None, "main").unwrap(),
        MergeTargetChoice::Diverged { .. }
    ));
    let error = run_merge(&f.src, &f.env, &MergeOptions::default())
        .unwrap_err()
        .to_string();
    assert!(error.contains("vwt merge --target main"));
    assert!(error.contains("vwt merge --target other-parent"));
    f.green(
        &[(&f.main, main.clone()), (&f.src, src.clone())],
        &[oid.clone()],
    );
    let r = run_merge(&f.src, &f.env, &f.options()).unwrap();
    f.green(&[(&f.main, src.clone())], &[oid.clone()]);
    f.undo(&r);
    f.green(&[(&f.main, main), (&f.src, src)], &[oid]);
}
// Case 14: a detached place has nothing to merge; all refs and files stay put.
#[test]
fn case_14_detached_head() {
    let f = Fixture::new();
    git(&f.src, &["switch", "--detach"]);
    reconcile(&FamilyStore::new(&f.repo.git_common_dir)).unwrap();
    let (main, src) = (tree(&f.main), tree(&f.src));
    let refs = git(&f.main, &["show-ref"]);
    let e = run_merge(&f.src, &f.env, &f.options()).unwrap_err();
    assert!(matches!(e, WtError::MergePrecondition { .. }) && e.to_string().contains("detached"));
    assert_eq!(git(&f.main, &["show-ref"]), refs);
    f.green(&[(&f.main, main), (&f.src, src)], &[]);
}
// Case 15: cached tracking and open PR notices work offline without a remote URL.
#[test]
fn case_15_offline_remote_and_pr_notice() {
    let mut f = Fixture::new();
    f.env.offline = true;
    let main = tree(&f.main);
    let oid = f.topic();
    let src = tree(&f.src);
    git(&f.main, &["update-ref", "refs/remotes/origin/topic", &oid]);
    git(&f.main, &["config", "branch.topic.remote", "origin"]);
    git(
        &f.main,
        &["config", "branch.topic.merge", "refs/heads/topic"],
    );
    record_cached_pr_observation(
        &FamilyStore::new(&f.repo.git_common_dir),
        "topic",
        PullRequestObservation {
            number: 42,
            state: "open".into(),
            head_oid: oid.clone(),
            base_ref: "refs/heads/main".into(),
            observed_at_ms: 0,
            last_error: None,
        },
    )
    .unwrap();
    let r = run_merge(&f.src, &f.env, &f.options()).unwrap();
    let notice = r.remote_notice.as_ref().unwrap();
    assert!(
        notice.contains("cached remote observation")
            && notice.contains("PR #42")
            && notice.contains("tracking ref")
            && notice.contains("not checked online")
    );
    f.green(&[(&f.main, src.clone())], &[oid.clone()]);
    f.undo(&r);
    f.green(&[(&f.main, main), (&f.src, src)], &[oid]);
}
