use std::path::Path;
use vibe_wt::replay_core::{
    RebaseAction, RebaseOutcome, RebasePlan, RebaseStep, inspect_rewrite_safety,
    preview_interactive_rebase, read_interactive_rebase_state, recover_interactive_rebase,
    start_interactive_rebase,
};

#[test]
fn frozen_g5a1_replay_core_and_interactive_rebase_api_witness() {
    let _safety: fn(&vibe_wt::RepoContext, &Path, &str) -> vibe_wt::WtResult<_> =
        inspect_rewrite_safety;
    let _preview: fn(&Path, &RebasePlan) -> vibe_wt::WtResult<_> = preview_interactive_rebase;
    let _start: fn(&Path, &RebasePlan) -> vibe_wt::WtResult<RebaseOutcome> =
        start_interactive_rebase;
    let _read_state: fn(&Path) -> vibe_wt::WtResult<_> = read_interactive_rebase_state;
    let _recover: fn(&Path) -> vibe_wt::WtResult<Option<RebaseOutcome>> =
        recover_interactive_rebase;
    let step = RebaseStep {
        oid: "0".repeat(40),
        action: RebaseAction::Pick,
        new_message: None,
    };
    assert_eq!(step.action, RebaseAction::Pick);
}

use RebaseAction::*;
use serde_json::{Value, json};
use std::{fs, process::Command};
use vibe_wt::{RepoContext, family::*, replay_core::*, shelf::ShelfStore};
fn g(p: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(p)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}
fn head(p: &Path) -> String {
    g(p, &["rev-parse", "HEAD"])
}
fn write(p: &Path, name: &str, value: &str) {
    fs::write(p.join(name), value).unwrap()
}
fn commit(p: &Path, file: &str, name: &str) -> String {
    write(p, file, name);
    g(p, &["add", file]);
    g(
        p,
        &[
            "commit",
            "--author",
            &format!("{name} <{name}@example.org>"),
            "-m",
            name,
        ],
    );
    head(p)
}
fn setup() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    g(p, &["init", "-b", "main"]);
    for (k, v) in [
        ("user.name", "Tester"),
        ("user.email", "tester@example.org"),
        ("commit.gpgsign", "false"),
        ("rerere.enabled", "false"),
    ] {
        g(p, &["config", k, v]);
    }
    commit(p, "f", "root");
    d
}
fn plan(onto: &str, steps: &[(&str, RebaseAction)]) -> RebasePlan {
    RebasePlan {
        onto_oid: onto.into(),
        steps: steps
            .iter()
            .map(|(id, a)| RebaseStep {
                oid: id.to_string(),
                action: a.clone(),
                new_message: (*a == Reword).then(|| "rewritten".into()),
            })
            .collect(),
        allow_pushed: false,
    }
}
fn state(p: &Path) -> InteractiveRebaseState {
    read_interactive_rebase_state(p).unwrap().unwrap()
}
const SESSION: &str = ".git/vwt/interactive-rebase-session.json";
fn raw(p: &Path) -> Value {
    serde_json::from_slice(&fs::read(p.join(SESSION)).unwrap()).unwrap()
}
fn save(p: &Path, v: &Value) {
    write(p, SESSION, &v.to_string());
}
fn done(out: RebaseOutcome) -> String {
    let RebaseOutcome::Completed { after_oid, .. } = out else {
        panic!("{out:?}")
    };
    after_oid
}
fn recover(p: &Path) -> String {
    done(recover_interactive_rebase(p).unwrap().unwrap())
}
#[test]
fn reorder_fold_and_undo() {
    let d = setup();
    let p = d.path();
    let root = head(p);
    let ids = ["A", "B", "C", "D", "E"].map(|name| commit(p, name, name));
    let [a, b, c, dd, e] = ids.each_ref().map(String::as_str);
    let plan = plan(
        &root,
        &[(b, Pick), (a, Reword), (c, Squash), (dd, Fixup), (e, Drop)],
    );
    let preview = preview_interactive_rebase(p, &plan).unwrap();
    assert_eq!(preview.safety.affected_oids.len(), 5);
    assert!(read_interactive_rebase_state(p).unwrap().is_none());
    assert!(!p.join(".git/vwt").exists());
    let RebaseOutcome::Completed {
        op_id, backup_ref, ..
    } = start_interactive_rebase(p, &plan).unwrap()
    else {
        panic!()
    };
    assert_eq!(g(p, &["rev-parse", &backup_ref]), e);
    assert_eq!(g(p, &["log", "-2", "--format=%an %s"]), "A rewritten\nB B");
    assert_eq!(g(p, &["show", "-s", "--format=%B"]), "rewritten\n\nC");
    assert!(!p.join("E").exists());
    vibe_wt::run_undo(
        p,
        &vibe_wt::WtEnv::empty(),
        &vibe_wt::UndoOptions {
            op_id: Some(op_id),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(head(p), e);
}
fn conflict(action: RebaseAction, dirty: bool) -> tempfile::TempDir {
    let d = setup();
    let p = d.path();
    let root = head(p);
    let a = commit(p, "f", "A");
    let b = commit(p, "f", "B");
    let c = commit(p, "c", "C");
    let mut steps = vec![(a.as_str(), Pick), (b.as_str(), action.clone())];
    // B expects A; replay a divergent patch first instead.
    g(p, &["checkout", "--detach", &root]);
    let x = commit(p, "f", "X");
    g(p, &["checkout", "main"]);
    steps[0].0 = &x;
    if action == Squash {
        steps.push((&c, Fixup));
    }
    if dirty {
        write(p, "loose", "precious");
        write(p, "c", "edit");
    }
    assert!(matches!(
        start_interactive_rebase(p, &plan(&root, &steps)).unwrap(),
        RebaseOutcome::HaltedConflict { step_index: 1, .. }
    ));
    d
}
fn stage(p: &Path, value: &str) {
    write(p, "f", value);
    g(p, &["add", "f"]);
}
#[test]
fn reword_checks_index_and_accepts_deletion() {
    let d = conflict(Reword, false);
    let p = d.path();
    g(p, &["add", "f"]);
    write(p, "f", "clean");
    assert!(continue_interactive_rebase(p).is_err());
    g(p, &["rm", "-f", "f"]);
    done(continue_interactive_rebase(p).unwrap());
    assert_eq!(g(p, &["show", "-s", "--format=%s"]), "rewritten");
    assert!(!p.join("f").exists());
}
#[test]
fn conflicting_squash_and_fixup() {
    let d = conflict(Squash, false);
    let p = d.path();
    stage(p, "resolved");
    done(continue_interactive_rebase(p).unwrap());
    assert_eq!(g(p, &["show", "-s", "--format=%an:%B"]), "X:X\n\nB");
    assert_eq!(g(p, &["rev-list", "--count", "HEAD"]), "2");
    assert!(p.join("c").exists());
}
#[test]
fn conflicting_edit_amend() {
    let d = conflict(Edit, false);
    let p = d.path();
    stage(p, "resolved");
    let RebaseOutcome::HaltedEdit { step_index, .. } = continue_interactive_rebase(p).unwrap()
    else {
        panic!()
    };
    assert_eq!(step_index + 1, state(p).next_index);
    g(p, &["commit", "--amend", "-m", "amended"]);
    let id = head(p);
    assert_eq!(done(continue_interactive_rebase(p).unwrap()), id);
}
#[test]
fn abort_dirty_and_foreign() {
    let d = conflict(Pick, true);
    let p = d.path();
    let before = state(p).before_oid;
    let cp = ".git/CHERRY_PICK_HEAD";
    let original = fs::read_to_string(p.join(cp)).unwrap();
    write(p, cp, &before);
    assert!(abort_interactive_rebase(p).is_err());
    assert!(p.join(cp).exists());
    write(p, cp, &original);
    abort_interactive_rebase(p).unwrap();
    assert_eq!(head(p), before);
    assert_eq!(fs::read_to_string(p.join("loose")).unwrap(), "precious");
    assert_eq!(fs::read_to_string(p.join("c")).unwrap(), "edit");
}
fn edit(dirty: bool) -> tempfile::TempDir {
    let d = setup();
    let p = d.path();
    let base = head(p);
    let a = commit(p, "a", "A");
    commit(p, "b", "B");
    if dirty {
        write(p, "f", "dirty");
    }
    assert!(matches!(
        start_interactive_rebase(p, &plan(&base, &[(&a, Edit)])).unwrap(),
        RebaseOutcome::HaltedEdit { .. }
    ));
    d
}
#[test]
fn publication_guard_and_recovery() {
    let d = edit(false);
    let p = d.path();
    let s = state(p);
    let remote = "refs/remotes/origin/main";
    g(p, &["update-ref", remote, &s.before_oid]);
    assert!(continue_interactive_rebase(p).is_err());
    assert_eq!(state(p).phase, RebasePhase::Finalizing);
    assert!(abort_interactive_rebase(p).is_err());
    assert!(recover_interactive_rebase(p).is_err());
    g(p, &["update-ref", "-d", remote]);
    assert_eq!(recover(p), s.current_oid);
}
#[test]
fn prepare_and_post_cas() {
    let d = edit(true);
    let p = d.path();
    let mut v = raw(p);
    let s = state(p);
    g(p, &["checkout", "main"]);
    v["phase"] = json!("Preparing");
    v["next_index"] = json!(0);
    v["current_oid"] = json!(s.onto_oid);
    save(p, &v);
    assert!(matches!(
        recover_interactive_rebase(p).unwrap(),
        Some(RebaseOutcome::HaltedEdit { .. })
    ));
    let mut v = raw(p);
    v["phase"] = json!("Finalizing");
    save(p, &v);
    let tip = head(p);
    g(p, &["update-ref", "refs/heads/main", &tip]);
    assert_eq!(recover(p), tip);
    assert_eq!(fs::read_to_string(p.join("f")).unwrap(), "dirty");
}
#[test]
fn resolution_retries_exactly_once() {
    let d = conflict(Reword, false);
    let p = d.path();
    stage(p, "resolved");
    write(p, "f", "unstaged");
    assert!(continue_interactive_rebase(p).is_err());
    let v = raw(p);
    let s = state(p);
    assert_eq!(s.phase, RebasePhase::ResolvingConflict);
    stage(p, "newer");
    assert!(recover_interactive_rebase(p).is_err());
    assert_eq!(g(p, &["show", ":f"]), "newer");
    stage(p, "resolved");
    let id = recover(p);
    save(p, &v);
    g(p, &["checkout", "--detach", &id]);
    g(p, &["update-ref", "refs/heads/main", &s.before_oid]);
    assert_eq!(recover(p), id);
    assert_eq!(g(p, &["rev-parse", "HEAD^"]), s.current_oid);
}
#[test]
fn shelf_boundaries() {
    for abort in [false, true] {
        let d = edit(true);
        let p = d.path();
        let s = state(p);
        let mut v = raw(p);
        if !abort {
            g(p, &["update-ref", "refs/heads/main", &s.current_oid]);
        }
        g(p, &["checkout", "main"]);
        v["phase"] = json!(if abort {
            "AbortRestoringShelf"
        } else {
            "RestoringShelf"
        });
        save(p, &v);
        let repo = RepoContext::discover(p).unwrap();
        let store = ShelfStore::new(&repo.git_common_dir);
        let id = s.shelf_id.unwrap();
        assert!(
            store
                .unshelve_to_worktree(&repo, p, &id, false)
                .unwrap()
                .is_applied()
        );
        write(p, "f", "later edit");
        assert!(recover_interactive_rebase(p).is_err());
        assert!(store.read_manifest(&id).is_ok());
        if abort {
            store.drop_shelf(&repo, &id).unwrap();
            assert!(recover_interactive_rebase(p).unwrap().is_none());
        } else {
            v["shelf_restored"] = json!(true);
            save(p, &v);
            let tip = recover(p);
            assert!(store.read_manifest(&id).is_err());
            save(p, &v);
            assert_eq!(recover(p), tip);
        }
        assert_eq!(fs::read_to_string(p.join("f")).unwrap(), "later edit");
        assert!(!p.join(SESSION).exists());
    }
}
#[test]
fn pushed_reorder_sibling_and_child() {
    let d = setup();
    let p = d.path();
    let a = head(p);
    let b = commit(p, "B", "B");
    let c = commit(p, "C", "C");
    let mut plan = plan(&a, &[(&c, Pick), (&b, Pick)]);
    g(p, &["update-ref", "refs/remotes/origin/main", &b]);
    assert!(start_interactive_rebase(p, &plan).is_err());
    plan.allow_pushed = true;
    let extra = tempfile::tempdir().unwrap();
    let wt = extra.path().join("wt2");
    let w = wt.to_str().unwrap();
    g(p, &["worktree", "add", "--force", w, "main"]);
    assert!(start_interactive_rebase(p, &plan).is_err());
    g(&wt, &["switch", "-c", "child"]);
    let mut doc = FamilyDocument::default();
    doc.schema = 2;
    doc.revision = 1;
    for name in ["main", "child"] {
        let full = local_branch_ref(name);
        doc.branches.insert(
            full.clone(),
            BranchRecord {
                full_ref: full,
                name: name.into(),
                last_tip: Some(c.clone()),
                logical_parent: (name == "child").then(|| local_branch_ref("main")),
                merge_target: None,
                fork_frontier: vec![b.clone()],
                fork_confidence: ForkConfidence::Recorded,
                home: BranchHome::Shelved,
                shelf_id: None,
                remote_cache: None,
                updated_at_ms: 1,
            },
        );
    }
    write(
        p,
        ".git/vwt/family.json",
        &serde_json::to_string(&doc).unwrap(),
    );
    done(start_interactive_rebase(p, &plan).unwrap());
    assert_eq!(head(&wt), c);
    let doc = FamilyStore::new(&p.join(".git")).read().unwrap();
    assert_eq!(
        doc.branches["refs/heads/child"].fork_confidence,
        ForkConfidence::Rewritten
    );
}
