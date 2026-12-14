use clap::Parser;
use vibe_wt::cli::WtCli;

#[test]
fn p1b_step0_cli_parses_vwt_branch_and_switch_here() {
    assert!(WtCli::try_parse_from(["vwt", "branch", "list"]).is_ok());
    assert!(WtCli::try_parse_from(["vwt", "switch", "main", "--here"]).is_ok());
}

pub mod support {
    use std::{
        collections::BTreeMap,
        fs,
        path::{Path, PathBuf},
        process::Command,
    };
    pub use vibe_wt::family::*;
    pub use vibe_wt::ops_journal::branch_payload::*;
    pub use vibe_wt::ops_journal::*;
    pub use vibe_wt::*;
    pub fn git(p: &Path, a: &[&str]) -> String {
        let out = Command::new("git").current_dir(p).args(a).output().unwrap();
        assert!(out.status.success(), "{a:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap().trim().into()
    }
    pub fn put(p: &Path, name: &str, value: &str) {
        fs::write(p.join(name), value).unwrap();
    }
    pub fn commit(p: &Path, name: &str, value: &str) -> String {
        put(p, name, value);
        git(p, &["add", "--", name]);
        git(p, &["commit", "-qm", "fixture"]);
        git(p, &["rev-parse", "HEAD"])
    }
    pub fn fixture() -> (tempfile::TempDir, PathBuf, WtEnv, RepoContext) {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("repo");
        fs::create_dir(&p).unwrap();
        git(&p, &["init", "-qb", "main"]);
        git(&p, &["config", "user.name", "Tester"]);
        git(&p, &["config", "user.email", "t@example.invalid"]);
        commit(&p, ".gitignore", "target/\ngen/\n*.gen\n");
        commit(&p, "base", "base\n");
        let r = RepoContext::discover(&p).unwrap();
        let mut env = WtEnv::empty();
        env.offline = true;
        (t, p, env, r)
    }
    pub fn opts(target: &str, create: bool) -> InPlaceSwitchOptions {
        InPlaceSwitchOptions {
            target: target.into(),
            in_place: None,
            create,
            base: None,
            execute: vec![],
            no_cd: true,
            yes: true,
            is_tty: false,
        }
    }
    pub fn undo(p: &Path, e: &WtEnv, id: Option<String>, dry: bool) -> UndoReport {
        run_undo(
            p,
            e,
            &UndoOptions {
                op_id: id,
                dry_run: dry,
                list: false,
            },
        )
        .unwrap()
    }
    pub fn doc(r: &RepoContext) -> FamilyDocument {
        FamilyStore::new(&r.git_common_dir).read().unwrap()
    }
    pub fn check(r: &RepoContext) {
        verify_family_invariants(r, &[]).unwrap();
    }
    pub fn snapshot(p: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut out = BTreeMap::new();
        if !p.exists() {
            return out;
        }
        for e in fs::read_dir(p).unwrap() {
            let p = e.unwrap().path();
            let m = fs::symlink_metadata(&p).unwrap();
            if m.is_symlink() {
                out.insert(
                    p.clone(),
                    fs::read_link(p)
                        .unwrap()
                        .as_os_str()
                        .as_encoded_bytes()
                        .to_vec(),
                );
            } else if m.is_dir() {
                out.insert(p.clone(), vec![]);
                out.extend(snapshot(&p));
            } else {
                out.insert(p.clone(), fs::read(&p).unwrap());
            }
        }
        out
    }
    pub fn marker(
        r: &RepoContext,
        path: &Path,
        target: &str,
        phase: PendingInPlacePhase,
    ) -> PendingInPlaceMarker {
        let d = doc(r);
        let place = d
            .places
            .values()
            .find(|p| Path::new(&p.path) == path)
            .unwrap();
        let old = place.attachment.attached_branch().unwrap();
        let oid = git(path, &["rev-parse", "HEAD"]);
        let from = d.branches.get(&local_branch_ref(old)).cloned();
        let to = d.branches.get(&local_branch_ref(target)).cloned();
        let op_id = next_op_id();
        PendingInPlaceMarker {
            idempotency_key: format!("in-place:{op_id}"),
            planned_source_shelf_id: format!("shelf-{op_id}-src"),
            op_id,
            kind: PendingInPlaceKind::Forward,
            phase,
            place_id: place.id.clone(),
            worktree_path: path.into(),
            from_dest: PendingCheckoutTarget::Branch {
                name: old.into(),
                target_oid: oid,
                create: false,
                created_parent_ref: None,
            },
            to_dest: PendingCheckoutTarget::Branch {
                name: target.into(),
                target_oid: git(path, &["rev-parse", target]),
                create: false,
                created_parent_ref: None,
            },
            rollback_place_attachment: place.attachment.clone(),
            rollback_place_head_cursor: place.head_cursor.clone(),
            rollback_from_branch_record: from.clone(),
            rollback_to_branch_record: to.clone(),
            historical_before_old_record: from,
            historical_before_new_record: to.clone(),
            source_shelf_outcome: SourceShelfOutcome::Pending,
            target_shelf_to_restore: to.and_then(|b| b.shelf_id),
            target_shelf_applied: false,
            delete_created_branch_on_undo: None,
            backup_ref: None,
            rollback_reason: None,
        }
    }
}
use std::fs;
use support::*;

#[test]
fn p1b_branch_list_handles_remote_only_and_deleted_ref_retained_shelf_zero_write_and_covers_create_set_target_adopt_journal_reader_floor_and_undo()
 {
    let (_t, p, env, r) = fixture();
    let before = snapshot(&p);
    assert_eq!(
        run_branch_list(&p, &env, false, false)
            .unwrap()
            .branches
            .len(),
        1
    );
    assert_eq!(snapshot(&p), before);
    let oid = git(&p, &["rev-parse", "HEAD"]);
    git(&p, &["update-ref", "refs/remotes/origin/remote-only", &oid]);
    assert!(
        run_branch_list(&p, &env, false, false)
            .unwrap()
            .branches
            .iter()
            .any(|b| b.name == "origin/remote-only" && b.integrated)
    );
    let before = snapshot(&p);
    run_branch_create(&p, &env, "a", None, None, true).unwrap();
    assert_eq!(snapshot(&p), before);
    let a = run_branch_create(&p, &env, "a", None, None, false).unwrap();
    check(&r);
    run_branch_create(&p, &env, "b", None, None, false).unwrap();
    for parent in [false, true] {
        let row = run_branch_set_target(&p, &env, "a", "b", parent, false).unwrap();
        assert_eq!(
            doc(&r).branches["refs/heads/a"].merge_target.as_deref(),
            Some("refs/heads/b")
        );
        undo(&p, &env, row.undo_id, false);
        check(&r);
    }
    let row = run_branch_adopt(&p, &env, "a", "b", false, true, false).unwrap();
    assert!(run_branch_adopt(&p, &env, "b", "a", false, false, false).is_err());
    undo(&p, &env, row.undo_id, false);
    assert!(
        undo(&p, &env, a.undo_id, false)
            .restored_branches
            .is_empty()
    );
    check(&r);
    let mut unknown = JournalEntry::new(JournalVerb::Other("copy_subtree".into()), true, "future");
    unknown.backup_refs.push(
        backup_refs::create_unified_backup_ref_at_common(&r.git_common_dir, "future", &oid)
            .unwrap(),
    );
    append_entry(&r.git_common_dir, &unknown).unwrap();
    assert!(
        run_undo(
            &p,
            &env,
            &UndoOptions {
                op_id: Some(unknown.op_id.clone()),
                ..Default::default()
            }
        )
        .unwrap_err()
        .to_string()
        .contains("requires a newer vwt version")
    );
    gc_expired_history(&r, 3600, false).unwrap();
    assert_eq!(
        list_entries(&r.git_common_dir).unwrap().last(),
        Some(&unknown)
    );
    #[derive(serde::Deserialize)]
    struct OldestSupportedReleaseJournalEntry {
        verb: OldestSupportedReleaseVerb,
        #[serde(default)]
        backup_refs: Vec<String>,
    }
    #[derive(Debug, PartialEq)]
    enum OldestSupportedReleaseVerb {
        Known,
        Other(String),
    }
    impl<'de> serde::Deserialize<'de> for OldestSupportedReleaseVerb {
        fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
            let s = <String as serde::Deserialize>::deserialize(d)?;
            Ok(
                if [
                    "squash",
                    "rebase",
                    "advance",
                    "swap",
                    "remove",
                    "merge",
                    "publish",
                    "relocate",
                    "branch_create",
                    "branch_rename",
                    "branch_delete",
                    "branch_set_target",
                    "branch_adopt",
                    "switch_in_place",
                ]
                .contains(&s.as_str())
                {
                    Self::Known
                } else {
                    Self::Other(s)
                },
            )
        }
    }
    let rows = fs::read_to_string(r.git_common_dir.join("vwt/ops-journal.jsonl")).unwrap();
    let rows: Vec<OldestSupportedReleaseJournalEntry> = rows
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert_eq!(
        rows.last().unwrap().verb,
        OldestSupportedReleaseVerb::Other("copy_subtree".into())
    );
    assert_eq!(rows.last().unwrap().backup_refs, unknown.backup_refs);
    let (_t2, p2, e2, r2) = fixture();
    fs::create_dir_all(r2.git_common_dir.join("vwt")).unwrap();
    let mut d = serde_json::to_value(FamilyDocument::default()).unwrap();
    d["schema"] = 99.into();
    fs::write(r2.git_common_dir.join("vwt/family.json"), d.to_string()).unwrap();
    assert!(
        run_undo(
            &p2,
            &e2,
            &UndoOptions {
                list: true,
                ..Default::default()
            }
        )
        .is_err()
    );
}

#[test]
fn p1b_branch_rename_preserves_place_label_lineage_shelf_and_delete_protects_unmerged_and_shelved_with_full_undo()
 {
    let (_t, p, env, r) = fixture();
    run_branch_create(&p, &env, "a", None, None, false).unwrap();
    run_switch_in_place(&p, &env, &opts("a", false)).unwrap();
    let label = doc(&r).places["wt0"].label.clone();
    run_branch_create(&p, &env, "child", None, None, false).unwrap();
    let rename = run_branch_rename(&p, &env, "a", "renamed", false).unwrap();
    assert_eq!(doc(&r).places["wt0"].label, label);
    assert_eq!(
        doc(&r).branches["refs/heads/child"]
            .logical_parent
            .as_deref(),
        Some("refs/heads/renamed")
    );
    undo(&p, &env, rename.undo_id, false);
    check(&r);
    assert!(run_branch_delete(&p, &env, "a", true, false).is_err());
    commit(&p, "feature", "unique");
    put(&p, "private", "private bytes");
    run_switch_in_place(&p, &env, &opts("main", false)).unwrap();
    let sid = doc(&r).branches["refs/heads/a"].shelf_id.clone().unwrap();
    assert!(run_branch_delete(&p, &env, "a", false, false).is_err());
    let deleted = run_branch_delete(&p, &env, "a", true, false).unwrap();
    assert!(
        ShelfStore::new(&r.git_common_dir)
            .read_manifest(&sid)
            .is_ok()
    );
    assert_eq!(
        undo(&p, &env, deleted.undo_id, false).restored_branches,
        ["a"]
    );
    assert_eq!(
        doc(&r).branches["refs/heads/a"].shelf_id.as_deref(),
        Some(sid.as_str())
    );
    check(&r);
}

#[test]
fn remote_divergence_deleted_ref_shelf_and_attached_rename_shelf_are_preserved() {
    let (_t, p, env, r) = fixture();
    let base = git(&p, &["rev-parse", "HEAD"]);
    git(&p, &["switch", "--detach"]);
    let remote = commit(&p, "remote", "remote only");
    git(
        &p,
        &["update-ref", "refs/remotes/origin/remote-only", &remote],
    );
    git(&p, &["switch", "main"]);
    assert!(
        run_branch_list(&p, &env, false, true)
            .unwrap()
            .branches
            .iter()
            .any(|b| b.name == "origin/remote-only" && !b.integrated)
    );
    run_branch_create(&p, &env, "retained", None, None, false).unwrap();
    put(&p, "private", "private");
    let s = ShelfStore::new(&r.git_common_dir)
        .shelve_worktree(&r, &p, "retained", None, true)
        .unwrap()
        .unwrap();
    set_branch_shelf_id(
        &FamilyStore::new(&r.git_common_dir),
        "retained",
        Some(s.shelf_id.clone()),
    )
    .unwrap();
    git(&p, &["update-ref", "-d", "refs/heads/retained", &base]);
    let before = snapshot(&p);
    let list = run_branch_list(&p, &env, true, true).unwrap();
    assert!(list.branches.iter().any(|b| b.name == "retained"
        && b.tip_oid.is_none()
        && b.shelf_id.as_deref() == Some(&s.shelf_id)
        && !b.integrated));
    assert_eq!(snapshot(&p), before);
    set_branch_shelf_id(
        &FamilyStore::new(&r.git_common_dir),
        "main",
        Some(s.shelf_id.clone()),
    )
    .unwrap();
    let rename = run_branch_rename(&p, &env, "main", "renamed-main", false).unwrap();
    assert_eq!(
        doc(&r).branches["refs/heads/renamed-main"]
            .shelf_id
            .as_deref(),
        Some(s.shelf_id.as_str())
    );
    undo(&p, &env, rename.undo_id, false);
    check(&r);
}
