specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);

use vibe_wt::ops_subtree::{
    AccumulatePlan, SubtreeBy, SubtreePreview, SubtreeSelection, SubtreeStrategy,
    plan_accumulate_rewrite, resolve_subtree_selection, verify_accumulate_trial_merge_guard,
};

#[test]
fn p5a1_subtree_planner_exports_exist() {
    let _ = (
        SubtreeBy::Place,
        SubtreeStrategy::Accumulate,
        std::any::type_name::<SubtreeSelection>(),
        std::any::type_name::<SubtreePreview>(),
        std::any::type_name::<AccumulatePlan>(),
        resolve_subtree_selection as usize,
        plan_accumulate_rewrite as usize,
        verify_accumulate_trial_merge_guard as usize,
    );
}

use std::{
    collections::BTreeMap,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};
use vibe_wt::{RepoContext, WtError, family::*, ops_subtree::*};

struct Fixture {
    dir: tempfile::TempDir,
    repo: RepoContext,
}
impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        run(dir.path(), &["init", "-q"], None);
        run(dir.path(), &["config", "user.name", "Test"], None);
        run(
            dir.path(),
            &["config", "user.email", "test@example.test"],
            None,
        );
        let repo = RepoContext::discover(dir.path()).unwrap();
        Self { dir, repo }
    }
    fn g(&self, args: &[&str]) -> String {
        run(self.dir.path(), args, None)
    }
    fn raw(&self, args: &[&str], data: &str) -> String {
        run(self.dir.path(), args, Some(data))
    }
    fn commit(&self, label: &str, ps: &[&str], changes: &[(&str, &str)]) -> String {
        let mut files = BTreeMap::<String, String>::new();
        if let Some(p) = ps.first() {
            for line in self.g(&["ls-tree", p]).lines() {
                let (meta, name) = line.split_once('\t').unwrap();
                files.insert(name.into(), meta.split_whitespace().nth(2).unwrap().into());
            }
        }
        for (name, value) in changes {
            files.insert(
                (*name).into(),
                self.raw(&["hash-object", "-w", "--stdin"], value),
            );
        }
        let input: String = files
            .iter()
            .map(|(n, o)| format!("100644 blob {o}\t{n}\n"))
            .collect();
        let tree = self.raw(&["mktree"], &input);
        self.tree_commit(label, ps, &tree)
    }
    fn tree_commit(&self, label: &str, ps: &[&str], tree: &str) -> String {
        let mut args = vec!["commit-tree", tree, "-m", label];
        for p in ps {
            args.extend(["-p", p]);
        }
        self.g(&args)
    }
    fn merge(&self, label: &str, a: &str, b: &str) -> String {
        let tree = self.g(&["merge-tree", "--write-tree", a, b]);
        self.tree_commit(label, &[a, b], tree.lines().next().unwrap())
    }
    fn branch(&self, name: &str, oid: &str) {
        self.g(&["update-ref", &local_branch_ref(name), oid]);
    }
    fn selection(
        &self,
        rows: &[(&str, &str, &str, Option<&str>)],
        cut: &[&str],
    ) -> SubtreeSelection {
        let branches = rows
            .iter()
            .map(|(name, tip, frontier, parent)| {
                self.branch(name, tip);
                SelectedBranch {
                    full_ref: local_branch_ref(name),
                    name: (*name).into(),
                    tip_oid: (*tip).into(),
                    place_id: None,
                    logical_parent: parent.map(local_branch_ref),
                    merge_target: None,
                    fork_frontier: vec![(*frontier).into()],
                    fork_confidence: ForkConfidence::Recorded,
                    has_shelf: false,
                }
            })
            .collect();
        SubtreeSelection {
            by: SubtreeBy::Branch,
            root_id: local_branch_ref(rows[0].0),
            places: vec![],
            branches,
            cut_off_ancestor_refs: cut.iter().map(|n| local_branch_ref(n)).collect(),
            external_dependents: vec![],
        }
    }
    fn plan(&self, s: &SubtreeSelection) -> AccumulatePlan {
        plan_accumulate_rewrite(&self.repo, s, "refs/heads/main", false).unwrap()
    }
    fn parents(&self, oid: &str) -> Vec<String> {
        self.g(&["show", "-s", "--format=%P", oid])
            .split_whitespace()
            .map(str::to_owned)
            .collect()
    }
    fn objects(&self) -> String {
        self.g(&[
            "cat-file",
            "--batch-all-objects",
            "--batch-check=%(objectname)",
            "--unordered",
        ])
    }
    fn verify(&self, p: &AccumulatePlan) {
        self.g(&["read-tree", &p.destination_oid]);
        let index = self.repo.git_common_dir.join("index");
        let before = std::fs::read(&index).unwrap();
        let dirty = self.dir.path().join("dirty-untracked");
        std::fs::write(&dirty, "keep this").unwrap();
        verify_accumulate_trial_merge_guard(&self.repo, &p.destination_oid, &p.rewritten_tips)
            .unwrap();
        assert_eq!(before, std::fs::read(index).unwrap());
        assert_eq!(std::fs::read_to_string(dirty).unwrap(), "keep this");
        for (old, new) in &p.rewritten_commits {
            assert_eq!(
                self.g(&["show", "-s", "--format=%T|%an|%ae|%aI|%cn|%ce|%cI", old]),
                self.g(&["show", "-s", "--format=%T|%an|%ae|%aI|%cn|%ce|%cI", new])
            );
        }
    }
}
fn run(dir: &Path, args: &[&str], input: Option<&str>) -> String {
    let mut cmd = Command::new("git");
    cmd.current_dir(dir)
        .args(args)
        .env("GIT_AUTHOR_DATE", "2000-01-01T00:00:00+00:00")
        .env("GIT_COMMITTER_DATE", "2000-01-02T00:00:00+00:00")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().unwrap();
    if let Some(s) = input {
        child.stdin.take().unwrap().write_all(s.as_bytes()).unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().into()
}

#[test]
fn p5a1_family_a_flat_and_a_late_revert_bridge_prevents_silent_resurrection() {
    for late in [false, true] {
        let f = Fixture::new();
        let o = f.commit("O", &[], &[("B", "0\n")]);
        let a = f.commit("a", &[&o], &[("A", "a")]);
        let b = f.commit("b", &[&a], &[("B", "B\n")]);
        let c = f.commit("c", &[&b], &[("C", "c")]);
        let w1 = f.commit("w1", &[&a], &[("W1", "1")]);
        let w2 = f.commit("w2", &[&c], &[("W2", "2")]);
        let w3 = f.merge("w3", &w2, &w1);
        let main = if late {
            f.commit("revert b", &[&b], &[("B", "0\n")])
        } else {
            o
        };
        f.branch("main", &main);
        f.branch("ancestor", &c);
        let s = f.selection(
            &[
                ("w1", &w1, &a, None),
                ("w2", &w2, &c, None),
                ("w3", &w3, &c, Some("w2")),
            ],
            &["ancestor"],
        );
        let p = f.plan(&s);
        f.verify(&p);
        let entry_c = p
            .entries
            .iter()
            .find(|e| e.original_entry_oid == c)
            .unwrap();
        if late {
            assert!(entry_c.parent_oids.contains(&b));
            for name in ["w2", "w3"] {
                let tip = p.rewritten_tips.iter().find(|t| t.name == name).unwrap();
                let tree = f.g(&["merge-tree", "--write-tree", &main, &tip.new_tip_oid]);
                assert_eq!(
                    f.g(&["show", &format!("{}:B", tree.lines().next().unwrap())]),
                    "0"
                );
            }
            let acc_a = &p
                .entries
                .iter()
                .find(|e| e.original_entry_oid == a)
                .unwrap()
                .accumulated_oid;
            let bad_c = f.tree_commit(
                "bad c",
                &[acc_a],
                &f.g(&["rev-parse", &format!("{c}^{{tree}}")]),
            );
            let bad_w2 = f.tree_commit(
                "bad w2",
                &[&bad_c],
                &f.g(&["rev-parse", &format!("{w2}^{{tree}}")]),
            );
            let bad = RewrittenBranchTip {
                full_ref: local_branch_ref("w2"),
                name: "w2".into(),
                old_tip_oid: w2.clone(),
                new_tip_oid: bad_w2,
            };
            assert!(matches!(
                verify_accumulate_trial_merge_guard(&f.repo, &main, &[bad]),
                Err(WtError::MergePrecondition { .. })
            ));
        }
        for oid in ["not-an-oid".into(), "f".repeat(40)] {
            let bad = RewrittenBranchTip {
                full_ref: local_branch_ref("bad"),
                name: "bad".into(),
                old_tip_oid: oid.clone(),
                new_tip_oid: oid,
            };
            assert!(matches!(
                verify_accumulate_trial_merge_guard(&f.repo, &main, &[bad]),
                Err(WtError::MergePrecondition { .. })
            ));
        }
    }
}

#[test]
fn p5a1_family_b_parallel_roots_and_join_preserves_merge_and_trees() {
    let f = Fixture::new();
    let o = f.commit("O", &[], &[]);
    let a1 = f.commit("a1", &[&o], &[("A1", "1")]);
    let a2 = f.commit("a2", &[&o], &[("A2", "2")]);
    let w1 = f.commit("w1", &[&a1], &[("W1", "1")]);
    let w2 = f.commit("w2", &[&a2], &[("W2", "2")]);
    let w3 = f.merge("w3", &w1, &w2);
    f.branch("main", &o);
    f.branch("a1", &a1);
    f.branch("a2", &a2);
    let s = f.selection(
        &[
            ("w1", &w1, &a1, None),
            ("w2", &w2, &a2, None),
            ("w3", &w3, &a1, Some("w1")),
        ],
        &["a1", "a2"],
    );
    let p = f.plan(&s);
    f.verify(&p);
    assert_eq!(
        f.parents(&p.rewritten_commits[&w3]),
        vec![
            p.rewritten_commits[&w1].clone(),
            p.rewritten_commits[&w2].clone()
        ]
    );
    let q = f.commit("q", &[&a1], &[("Q", "q")]);
    let r1 = f.commit("r1", &[&q], &[("R", "r")]);
    let c1 = f.commit("c1", &[&q], &[("Child", "c")]);
    let m = f.merge("merge-back", &r1, &c1);
    let s = f.selection(
        &[("r", &m, &a1, None), ("child", &c1, &q, Some("r"))],
        &["a1"],
    );
    let p = f.plan(&s);
    f.verify(&p);
    assert!(p.rewritten_commits.contains_key(&c1));
    assert!(p.external_merges.is_empty());
    assert_eq!(
        f.parents(&p.rewritten_commits[&m])[1],
        p.rewritten_commits[&c1]
    );
    assert_eq!(p.rewritten_tips[1].new_tip_oid, p.rewritten_commits[&c1]);
    for frontier in [&a1, &o] {
        let s = f.selection(&[("empty", frontier, frontier, None)], &[]);
        let p = f.plan(&s);
        f.verify(&p);
        assert!(p.rewritten_commits.is_empty());
        assert_eq!(p.entries.len(), 1);
        assert_eq!(p.entries[0].reused_identity, frontier == &o);
        assert_eq!(
            p.rewritten_tips[0].new_tip_oid,
            p.entries[0].accumulated_oid
        );
    }
}

#[test]
fn p5a1_family_c_crisscross_multiple_merge_bases_keeps_all_maximal_bases() {
    let f = Fixture::new();
    let o = f.commit("O", &[], &[]);
    let u = f.commit("u", &[&o], &[("U", "u")]);
    let v = f.commit("v", &[&o], &[("V", "v")]);
    let e = f.merge("e", &u, &v);
    let main = f.merge("main", &v, &u);
    let w = f.commit("w", &[&e], &[("W", "w")]);
    f.branch("main", &main);
    f.branch("e", &e);
    assert_eq!(f.g(&["merge-base", "--all", &e, &main]).lines().count(), 2);
    let s = f.selection(&[("w", &w, &e, None)], &["e"]);
    let p = f.plan(&s);
    f.verify(&p);
    assert_eq!(p.entries[0].parent_oids.len(), 2);
    assert!(p.entries[0].parent_oids.contains(&u));
    assert!(p.entries[0].parent_oids.contains(&v));
    assert_eq!(
        f.parents(&p.entries[0].accumulated_oid),
        p.entries[0].parent_oids
    );
}

#[test]
fn p5a1_family_d_external_second_parent_preserved_and_named_in_preview() {
    let f = Fixture::new();
    let o = f.commit("O", &[], &[]);
    let a = f.commit("a", &[&o], &[("A", "a")]);
    let w = f.commit("w", &[&a], &[("W", "w")]);
    let x = f.commit("x", &[&o], &[("X", "x")]);
    let m = f.merge("m", &w, &x);
    f.branch("main", &o);
    f.branch("a", &a);
    f.branch("ext", &x);
    let s = f.selection(&[("w", &m, &a, None)], &["a"]);
    let p = f.plan(&s);
    f.verify(&p);
    assert!(!p.rewritten_commits.contains_key(&x));
    assert_eq!(f.parents(&p.rewritten_commits[&m])[1], x);
    let preview = build_subtree_preview(
        &f.repo,
        &FamilyDocument::default(),
        &s,
        "main",
        SubtreeStrategy::Accumulate,
    )
    .unwrap();
    assert_eq!(preview.external_merges, p.external_merges);
    assert_eq!(preview.external_merges[0].merge_commit_oid, m);
    assert_eq!(preview.external_merges[0].external_parent_oid, x);
    assert_eq!(
        preview.external_merges[0].external_ref_hint.as_deref(),
        Some("refs/heads/ext")
    );
    assert!(preview.accumulate_remerge_warning.is_some());
}

#[test]
fn p5a1_provenance_fail_closed_and_force_moved_ancestor() {
    let f = Fixture::new();
    let o = f.commit("O", &[], &[]);
    let a = f.commit("a", &[&o], &[("A", "a")]);
    let w = f.commit("w", &[&a], &[("W", "w")]);
    let x = f.commit("x", &[&o], &[("X", "x")]);
    let m = f.merge("m", &w, &x);
    f.branch("main", &o);
    f.branch("ancestor", &x);
    let s = f.selection(&[("w", &w, &a, None)], &["ancestor"]);
    for (frontier, confidence, tip) in [
        (vec![], ForkConfidence::Recorded, &w),
        (vec![a.clone()], ForkConfidence::Unknown, &w),
        (
            vec![a.clone(), "malformed".into()],
            ForkConfidence::Recorded,
            &w,
        ),
        (vec!["f".repeat(40)], ForkConfidence::Recorded, &w),
        (vec![x.clone()], ForkConfidence::Recorded, &w),
        (vec![x.clone()], ForkConfidence::Recorded, &m),
    ] {
        let mut bad = s.clone();
        bad.branches[0].fork_frontier = frontier;
        bad.branches[0].fork_confidence = confidence;
        bad.branches[0].tip_oid = tip.clone();
        f.branch("w", tip);
        let before = f.objects();
        let err = plan_accumulate_rewrite(&f.repo, &bad, "main", false).unwrap_err();
        assert!(matches!(err, WtError::MergePrecondition { .. }));
        assert!(err.to_string().contains("refs/heads/w"));
        assert_eq!(before, f.objects());
    }
    f.branch("w", &w);
    let p = f.plan(&s);
    f.verify(&p);
    assert!(p.entries.iter().any(|e| e.original_entry_oid == a));
    assert!(!p.rewritten_commits.contains_key(&a));
}

fn record(
    name: &str,
    _tip: &str,
    frontier: &str,
    parent: Option<&str>,
    home: BranchHome,
) -> BranchRecord {
    BranchRecord {
        full_ref: local_branch_ref(name),
        name: name.into(),
        last_tip: Some("stale".into()),
        logical_parent: parent.map(local_branch_ref),
        merge_target: Some(local_branch_ref("main")),
        fork_frontier: vec![frontier.into()],
        fork_confidence: ForkConfidence::Recorded,
        home,
        shelf_id: None,
        remote_cache: None,
        updated_at_ms: 0,
    }
}
fn place(f: &Fixture, id: &str, parent: Option<&str>, branch: &str) -> PlaceRecord {
    let path = f.dir.path().join(id);
    std::fs::create_dir(&path).unwrap();
    PlaceRecord {
        id: id.into(),
        reg_generation: 1,
        git_id: id.into(),
        path: path.to_str().unwrap().into(),
        label: format!("label-{id}"),
        parent_place: parent.map(str::to_owned),
        created_from_oid: None,
        transfer_mode: TransferMode::Root,
        rainbow_slot: 0,
        reparented_from: None,
        attachment: PlaceAttachment::Attached {
            branch: branch.into(),
        },
        head_cursor: None,
        created_at_ms: 0,
    }
}
#[test]
fn p5a1_b8_selection_by_place_vs_by_branch_and_external_dependents() {
    let f = Fixture::new();
    let o = f.commit("O", &[], &[]);
    let a = f.commit("a", &[&o], &[("A", "a")]);
    let w = f.commit("w", &[&a], &[("W", "w")]);
    f.branch("main", &o);
    f.branch("ancestor", &a);
    let mut d = FamilyDocument::default();
    for (id, parent, b) in [
        ("p", None, "w"),
        ("child", Some("p"), "child"),
        ("sibling", Some("p"), "sibling"),
        ("outside", None, "dep"),
    ] {
        d.places.insert(id.into(), place(&f, id, parent, b));
    }
    for (name, parent, id) in [
        ("w", Some("ancestor"), "p"),
        ("child", Some("w"), "child"),
        ("sibling", Some("ancestor"), "sibling"),
        ("deferred", Some("ancestor"), "p"),
        ("dep", Some("child"), "outside"),
        ("grand", Some("dep"), ""),
    ] {
        let home = match (name, id) {
            (_, "") => BranchHome::Shelved,
            ("deferred", id) => BranchHome::Deferred {
                place_id: id.into(),
            },
            (_, id) => BranchHome::Active {
                place_id: id.into(),
            },
        };
        f.branch(name, &w);
        d.branches
            .insert(local_branch_ref(name), record(name, &w, &a, parent, home));
    }
    let by_place =
        resolve_subtree_selection(&f.repo, &d, "label-p", SubtreeBy::Place, "main", false).unwrap();
    let lease = vibe_wt::lease::acquire_agent_lease(
        &f.repo.git_common_dir,
        Path::new(&d.places["p"].path),
        Some("w"),
        "test",
    )
    .unwrap();
    for e in std::fs::read_dir(f.repo.git_common_dir.join("vwt/leases")).unwrap() {
        let p = e.unwrap().path();
        if p.extension().is_some_and(|ext| ext == "json") {
            std::fs::remove_file(p).unwrap();
        }
    }
    let locked =
        resolve_subtree_selection(&f.repo, &d, "p", SubtreeBy::Place, "main", false).unwrap();
    assert!(locked.places[0].is_leased);
    let preview =
        build_subtree_preview(&f.repo, &d, &by_place, "main", SubtreeStrategy::Accumulate).unwrap();
    assert_eq!(preview.leased_places, vec!["p"]);
    drop(lease);
    assert_eq!(by_place.places.len(), 3);
    assert_eq!(by_place.branches.len(), 4);
    assert_eq!(by_place.external_dependents.len(), 1);
    assert_eq!(by_place.external_dependents[0].name, "dep");
    assert_eq!(by_place.places[0].place_id, "p");
    for b in &by_place.branches {
        assert_eq!(b.tip_oid, w);
        assert_eq!(b.fork_frontier, vec![a.clone()]);
        assert_eq!(b.fork_confidence, ForkConfidence::Recorded);
    }
    let by_branch = resolve_subtree_selection(
        &f.repo,
        &d,
        "refs/heads/w",
        SubtreeBy::Branch,
        "refs/heads/main",
        false,
    )
    .unwrap();
    assert_eq!(by_branch.branches.len(), 4);
    assert_eq!(by_branch.places.len(), 3);
    assert!(!by_branch.places.iter().any(|p| p.place_id == "sibling"));
    assert_eq!(by_branch.branches[0].name, "w");
    let inclusive =
        resolve_subtree_selection(&f.repo, &d, "p", SubtreeBy::Place, "main", true).unwrap();
    assert_eq!(inclusive.branches.len(), 6);
    assert!(inclusive.external_dependents.is_empty());
    for selector in ["p", "w", d.places["p"].path.as_str()] {
        assert_eq!(
            resolve_subtree_selection(&f.repo, &d, selector, SubtreeBy::Place, "main", false)
                .unwrap()
                .root_id,
            "p"
        );
    }
    let before = f.objects();
    let refs = f.g(&["show-ref"]);
    let dry = plan_accumulate_rewrite(&f.repo, &by_place, "main", true).unwrap();
    assert!(
        dry.rewritten_tips
            .iter()
            .all(|t| t.new_tip_oid.starts_with("dry-run:"))
    );
    assert_eq!(before, f.objects());
    assert_eq!(refs, f.g(&["show-ref"]));
    for (by, selector, dst) in [
        (SubtreeBy::Place, "p", "sibling"),
        (SubtreeBy::Branch, "w", "w"),
        (SubtreeBy::Branch, "w", "grand"),
    ] {
        assert!(matches!(
            resolve_subtree_selection(&f.repo, &d, selector, by, dst, false),
            Err(WtError::InvalidInput { .. })
        ));
    }
    d.branches
        .get_mut(&local_branch_ref("w"))
        .unwrap()
        .logical_parent = Some(local_branch_ref("grand"));
    assert!(matches!(
        resolve_subtree_selection(&f.repo, &d, "w", SubtreeBy::Branch, "main", false),
        Err(WtError::InvalidInput { .. })
    ));
}
