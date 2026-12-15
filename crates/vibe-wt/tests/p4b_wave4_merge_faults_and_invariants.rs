specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use vibe_wt::{RepoContext, UndoOptions, WtEnv, family::*, git_client::*, ops_merge::*};
fn git(p: &Path, args: &[&str]) -> String {
    let o = Command::new("git")
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(p)
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8(o.stdout).unwrap().trim().into()
}
fn tree(p: &Path) -> WorktreeTreeOracle {
    capture_worktree_oracle(p).unwrap()
}
fn edit(mut t: WorktreeTreeOracle, name: &str, bytes: &[u8]) -> WorktreeTreeOracle {
    t.entries.insert(
        name.into(),
        WorktreeEntryKind::RegularFile {
            executable: false,
            bytes: bytes.to_vec(),
        },
    );
    t
}
struct Fixture {
    _dir: tempfile::TempDir,
    main: PathBuf,
    source: PathBuf,
    repo: RepoContext,
    env: WtEnv,
}
impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let main = dir.path().join("main");
        let source = dir.path().join("topic");
        fs::create_dir(&main).unwrap();
        git(&main, &["init", "-qb", "main"]);
        git(&main, &["config", "user.name", "Tester"]);
        git(&main, &["config", "user.email", "tester@example.org"]);
        git(&main, &["config", "commit.gpgsign", "false"]);
        fs::write(main.join("base"), b"base\n").unwrap();
        fs::write(main.join(".gitignore"), b".env.local\n").unwrap();
        git(&main, &["add", "."]);
        git(&main, &["commit", "-qm", "base"]);
        git(
            &main,
            &["worktree", "add", "-qb", "topic", source.to_str().unwrap()],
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
            source,
            repo,
            env,
        }
    }
    fn commit(&self, p: &Path, file: &str, bytes: &[u8]) -> String {
        fs::write(p.join(file), bytes).unwrap();
        git(p, &["add", file]);
        git(p, &["commit", "-qm", file]);
        reconcile(&FamilyStore::new(&self.repo.git_common_dir)).unwrap();
        git(p, &["rev-parse", "HEAD"])
    }
    fn options(&self) -> MergeOptions {
        MergeOptions {
            target: Some("main".into()),
            foreground: true,
            ..Default::default()
        }
    }
    fn green(&self, trees: &[(&Path, WorktreeTreeOracle)], oids: &[String]) {
        let doc = FamilyStore::new(&self.repo.git_common_dir).read().unwrap();
        let expected_places = trees
            .iter()
            .map(|(p, t)| ExpectedPlaceState {
                place_id: doc
                    .places
                    .values()
                    .find(|r| Path::new(&r.path) == *p)
                    .unwrap()
                    .id
                    .clone(),
                expected_oracle: Some(t.clone()),
                ..Default::default()
            })
            .collect();
        let report = verify_seven_invariants(
            &self.repo,
            &self.env,
            &SevenInvariantExpectations {
                expected_places,
                must_reach_oids: oids.to_vec(),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(report.verified_oracles, trees.len());
    }
    fn undo(&self, r: &MergeReport) {
        vibe_wt::run_undo(
            &self.main,
            &self.env,
            &UndoOptions {
                op_id: Some(r.undo_id.clone().unwrap()),
                ..Default::default()
            },
        )
        .unwrap();
    }
    fn add(&self, name: &str) -> PathBuf {
        let p = self._dir.path().join(name);
        git(
            &self.main,
            &["worktree", "add", "-qb", name, p.to_str().unwrap()],
        );
        reconcile(&FamilyStore::new(&self.repo.git_common_dir)).unwrap();
        p
    }
}
// Fault 1: even a valid carry selection must not be copied before all paths validate.
#[test]
fn fault_01_invalid_carry_is_zero_mutation() {
    for invalid in ["../escape", "link"] {
        let f = Fixture::new();
        let oid = f.commit(&f.source, "topic-file", b"topic\n");
        fs::write(f.source.join("notes"), b"valid carry\0\n").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink("notes", f.source.join("link")).unwrap();
        #[cfg(not(unix))]
        if invalid == "link" {
            continue;
        }
        let main = tree(&f.main);
        let source = tree(&f.source);
        let refs = git(&f.main, &["show-ref"]);
        let indexes = [
            capture_index_oracle(&f.repo, &f.main).unwrap(),
            capture_index_oracle(&f.repo, &f.source).unwrap(),
        ];
        let error = run_merge(
            &f.source,
            &f.env,
            &MergeOptions {
                carry_paths: vec!["notes".into(), invalid.into()],
                ..f.options()
            },
        )
        .unwrap_err();
        assert!(error.to_string().contains("carry"));
        assert_eq!(git(&f.main, &["show-ref"]), refs);
        assert_eq!(capture_index_oracle(&f.repo, &f.main).unwrap(), indexes[0]);
        assert_eq!(
            capture_index_oracle(&f.repo, &f.source).unwrap(),
            indexes[1]
        );
        f.green(&[(&f.main, main), (&f.source, source)], &[oid]);
    }
}
// Fault 2: undo must not clobber an independent edit to a carried destination.
#[test]
fn fault_02_edited_carry_destination_blocks_undo() {
    let f = Fixture::new();
    let main = tree(&f.main);
    let oid = f.commit(&f.source, "topic-file", b"topic\n");
    fs::write(f.source.join(".env.local"), b"carried\0\n").unwrap();
    let source = tree(&f.source);
    let r = run_merge(
        &f.source,
        &f.env,
        &MergeOptions {
            carry_paths: vec![".env.local".into()],
            ..f.options()
        },
    )
    .unwrap();
    f.green(&[(&f.main, source.clone())], &[oid.clone()]);
    fs::write(f.main.join(".env.local"), b"new user edit\0\n").unwrap();
    let edited = edit(source.clone(), ".env.local", b"new user edit\0\n");
    let refs = git(&f.main, &["show-ref"]);
    let error = vibe_wt::run_undo(
        &f.main,
        &f.env,
        &UndoOptions {
            op_id: r.undo_id.clone(),
            ..Default::default()
        },
    )
    .unwrap_err();
    assert!(error.to_string().contains("carried target file changed"));
    assert_eq!(git(&f.main, &["show-ref"]), refs);
    assert!(!f.source.exists());
    f.green(&[(&f.main, edited)], &[oid.clone()]);
    fs::write(f.main.join(".env.local"), b"carried\0\n").unwrap();
    f.undo(&r);
    f.green(&[(&f.main, main), (&f.source, source)], &[oid]);
}
// Fault 3: an incoming sibling symlink retains its lender, preventing dangling links.
#[test]
#[cfg(unix)]
fn fault_03_symlink_borrower_protects_source() {
    let f = Fixture::new();
    let sibling = f.add("sibling");
    let main = tree(&f.main);
    let oid = f.commit(&f.source, "topic-file", b"topic\n");
    let source = tree(&f.source);
    std::os::unix::fs::symlink(f.source.join("topic-file"), sibling.join("borrowed")).unwrap();
    let borrower = tree(&sibling);
    let r = run_merge(&f.source, &f.env, &f.options()).unwrap();
    assert!(!r.worktree_removed, "{r:?}");
    assert!(r.preserved_reason.as_ref().unwrap().contains("sibling"));
    assert_eq!(git(&f.main, &["rev-parse", "HEAD"]), oid);
    assert_eq!(fs::read(sibling.join("borrowed")).unwrap(), b"topic\n");
    f.green(
        &[
            (&f.main, source.clone()),
            (&f.source, source.clone()),
            (&sibling, borrower.clone()),
        ],
        &[oid.clone()],
    );
    f.undo(&r);
    f.green(
        &[(&f.main, main), (&f.source, source), (&sibling, borrower)],
        &[oid],
    );
}
// Fault 4: two independent conflicts cover marker refusal/continue and abort.
// A child test process supplies GIT_EDITOR=false without a process-global env race.
#[test]
fn fault_04_conflict_continue_and_abort() {
    const CHILD: &str = "VWT_WAVE4_CONFLICT_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let o = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "fault_04_conflict_continue_and_abort",
                "--nocapture",
            ])
            .env(CHILD, "1")
            .env("GIT_EDITOR", "false")
            .output()
            .unwrap();
        assert!(
            o.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        );
        return;
    }
    assert_eq!(std::env::var("GIT_EDITOR").unwrap(), "false");
    for continuing in [true, false] {
        let f = Fixture::new();
        let source_oid = f.commit(&f.source, "base", b"topic\n");
        let source = tree(&f.source);
        let main_oid = f.commit(&f.main, "base", b"main\n");
        let main = tree(&f.main);
        let conflict = Command::new("git")
            .args(["-c", "commit.gpgsign=false", "merge", "topic"])
            .current_dir(&f.main)
            .output()
            .unwrap();
        assert!(!conflict.status.success());
        let set = ConflictSet::inspect(&f.repo, &f.main).unwrap();
        assert_eq!(set.in_progress, Some(ConflictOpKind::Merge));
        assert_eq!(set.entries.len(), 1);
        assert!(set.entries[0].has_markers);
        assert_eq!(set.entries[0].marker_lines, [1, 3, 5]);
        if continuing {
            let before = tree(&f.main);
            assert!(
                continue_in_progress_op(&f.main)
                    .unwrap_err()
                    .to_string()
                    .contains("markers")
            );
            assert_eq!(tree(&f.main), before);
            fs::write(f.main.join("base"), b"resolved\n").unwrap();
            assert_eq!(
                continue_in_progress_op(&f.main).unwrap(),
                ConflictOpKind::Merge
            );
            // External Git operations require explicit inventory reconciliation.
            reconcile(&FamilyStore::new(&f.repo.git_common_dir)).unwrap();
            f.green(
                &[
                    (&f.main, edit(main, "base", b"resolved\n")),
                    (&f.source, source),
                ],
                &[source_oid, main_oid],
            );
        } else {
            assert_eq!(
                abort_in_progress_op(&f.main).unwrap(),
                ConflictOpKind::Merge
            );
            assert_eq!(git(&f.main, &["rev-parse", "HEAD"]), main_oid);
            f.green(
                &[(&f.main, main), (&f.source, source)],
                &[source_oid, main_oid],
            );
        }
        assert!(
            ConflictSet::inspect(&f.repo, &f.main)
                .unwrap()
                .in_progress
                .is_none()
        );
    }
}
fn item(p: &Path, rebase: bool) -> MergeBatchItem {
    MergeBatchItem {
        worktree_path: Some(p.into()),
        branch: None,
        target: Some("main".into()),
        rebase,
        squash: false,
        keep: true,
        carry_paths: vec![],
    }
}
// Fault 5: the third mark rebases onto the first mark's new target despite a failed second mark.
#[test]
fn fault_05_sequential_batch_recalculates_target_and_journals_group() {
    let f = Fixture::new();
    let blocked = f.add("blocked");
    let third = f.add("third");
    let main = tree(&f.main);
    let first_oid = f.commit(&f.source, "first", b"first\n");
    let blocked_oid = f.commit(&blocked, "blocked", b"blocked\n");
    let third_oid = f.commit(&third, "third", b"third\n");
    let source = tree(&f.source);
    let blocked_tree = tree(&blocked);
    let third_tree = tree(&third);
    let _lease = vibe_wt::lease::acquire_agent_lease(
        &f.repo.git_common_dir,
        &blocked,
        Some("blocked"),
        "foreign",
    )
    .unwrap();
    let report = run_merge_batch(
        &f.main,
        &f.env,
        &[
            item(&f.source, false),
            item(&blocked, false),
            item(&third, true),
        ],
    )
    .unwrap();
    let first = report.results[0].outcome.as_ref().unwrap();
    assert!(report.results[1].outcome.is_err());
    let last = report.results[2].outcome.as_ref().unwrap();
    assert!(last.rebased);
    assert_eq!(last.old_target_oid, first.new_target_oid);
    assert_eq!(first.new_target_oid, first_oid);
    assert_eq!(git(&third, &["rev-parse", "HEAD^"]), first_oid);
    let merged = edit(source.clone(), "third", b"third\n");
    let entries = vibe_wt::ops_journal::list_entries(&f.repo.git_common_dir).unwrap();
    let serialized = serde_json::to_value(&entries).unwrap();
    let group: Vec<_> = serialized
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["group_id"] == report.group_id)
        .collect();
    assert_eq!(group.len(), 2);
    for r in [first, last] {
        assert_eq!(r.group_id.as_ref(), Some(&report.group_id));
        assert!(
            group
                .iter()
                .any(|e| e["op_id"] == *r.undo_id.as_ref().unwrap())
        );
    }
    let oids = [first_oid, blocked_oid, third_oid];
    f.green(
        &[
            (&f.main, merged.clone()),
            (&f.source, source.clone()),
            (&blocked, blocked_tree.clone()),
            (&third, merged),
        ],
        &oids,
    );
    f.undo(last);
    f.green(
        &[
            (&f.main, source.clone()),
            (&f.source, source.clone()),
            (&blocked, blocked_tree.clone()),
            (&third, third_tree.clone()),
        ],
        &oids,
    );
    f.undo(first);
    f.green(
        &[
            (&f.main, main),
            (&f.source, source),
            (&blocked, blocked_tree),
            (&third, third_tree),
        ],
        &oids,
    );
}
