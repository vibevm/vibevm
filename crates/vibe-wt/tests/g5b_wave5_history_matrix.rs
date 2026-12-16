use std::path::Path;
use vibe_wt::replay_core::{RewritePlanOutcome, drop_commits, reword_commit, squash_commits};

#[test]
fn frozen_g5b1_wave5_shortcuts_and_cli_api_witness() {
    let _rw: fn(&Path, &str, &str, bool, bool) -> vibe_wt::WtResult<RewritePlanOutcome> =
        reword_commit;
    let _sq: fn(
        &Path,
        &[String],
        Option<&str>,
        bool,
        bool,
    ) -> vibe_wt::WtResult<RewritePlanOutcome> = squash_commits;
    let _dr: fn(&Path, &[String], bool, bool) -> vibe_wt::WtResult<RewritePlanOutcome> =
        drop_commits;
    let _ = (_rw, _sq, _dr);
}

use clap::Parser;
use serde_json::Value;
use std::{collections::BTreeMap, fs, path::PathBuf, process::Command, time::SystemTime};
use vibe_wt::{
    RepoContext, WtEnv, cli::WtCli, family::*, git_client::*, inspect_branch_tree_inventory,
};

const VWT: &str = env!("CARGO_BIN_EXE_vwt");
fn run(p: &Path, exe: &str, a: &[&str], success: bool) -> Vec<u8> {
    let o = Command::new(exe).current_dir(p).args(a).output().unwrap();
    assert_eq!(o.status.success(), success, "{a:?}: {o:?}");
    o.stdout
}
fn git(p: &Path, a: &[&str]) -> String {
    String::from_utf8(run(p, "git", a, true))
        .unwrap()
        .trim()
        .into()
}
fn cli(p: &Path, a: &[&str]) -> String {
    String::from_utf8(run(p, VWT, a, true)).unwrap()
}
fn oid(p: &Path, rev: &str) -> String {
    git(p, &["rev-parse", rev])
}
fn commit(p: &Path, file: &str, data: &[u8]) {
    fs::write(p.join(file), data).unwrap();
    git(p, &["add", file]);
    git(p, &["commit", "-m", file]);
}
fn repo() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    git(p, &["init", "-b", "main"]);
    git(p, &["config", "user.name", "Tester"]);
    git(p, &["config", "user.email", "tester@example.invalid"]);
    git(p, &["config", "commit.gpgsign", "false"]);
    git(p, &["config", "rerere.enabled", "false"]);
    commit(p, "base", b"base");
    git(p, &["branch", "topic"]);
    for f in ["A", "B", "C", "D"] {
        commit(p, f, f.as_bytes());
    }
    d
}
fn snapshot(dir: &Path) -> BTreeMap<PathBuf, (SystemTime, Vec<u8>)> {
    let mut files = BTreeMap::new();
    for e in fs::read_dir(dir).unwrap() {
        let path = e.unwrap().path();
        let time = path.metadata().unwrap().modified().unwrap();
        let bytes = if path.is_dir() {
            files.extend(snapshot(&path));
            vec![]
        } else {
            fs::read(&path).unwrap()
        };
        files.insert(path, (time, bytes));
    }
    files
}
fn preview(p: &Path, args: &[&str]) -> Value {
    let dir = p.join(".git");
    let before = snapshot(&dir);
    let human = cli(p, &[args, &["--dry-run"]].concat());
    assert!(!human.contains("Undo: vwt undo"));
    assert_eq!(before, snapshot(&dir), "{args:?}");
    let json = cli(p, &[args, &["--dry-run", "--json"]].concat());
    assert_eq!(before, snapshot(&dir), "{args:?}");
    serde_json::from_str(&json).unwrap()
}
#[derive(Debug, PartialEq)]
struct Checkout {
    refs: String,
    branch: String,
    index: String,
    files: BTreeMap<PathBuf, Vec<u8>>,
}
fn checkout(p: &Path) -> Checkout {
    let files = fs::read_dir(p)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|f| f.is_file())
        .map(|f| (f.clone(), fs::read(f).unwrap()))
        .collect();
    Checkout {
        refs: git(
            p,
            &[
                "for-each-ref",
                "--format=%(refname) %(objectname)",
                "refs/heads",
            ],
        ),
        branch: git(p, &["symbolic-ref", "HEAD"]),
        index: git(p, &["ls-files", "-s"]),
        files,
    }
}
fn family(repo: &RepoContext, p: &Path, expected: &[&str]) {
    let c = &repo.git_common_dir;
    let doc = FamilyStore::new(c).read().unwrap();
    verify_family_invariants(repo, &[]).unwrap();
    let worktrees = repo.list_worktrees().unwrap();
    for place in doc.places.values() {
        let path = fs::canonicalize(&place.path).unwrap();
        let w = worktrees
            .iter()
            .find(|w| fs::canonicalize(&w.path).unwrap() == path)
            .unwrap();
        assert_eq!(
            place.attachment.attached_branch().map(display_branch_name),
            w.branch.as_deref()
        );
        assert!(!matches!(place.attachment, PlaceAttachment::Missing));
    }
    let inventory = inspect_branch_tree_inventory(p, &WtEnv::empty()).unwrap();
    for b in doc.branches.values() {
        let tip = git(p, &["for-each-ref", "--format=%(objectname)", &b.full_ref]);
        if tip.is_empty() {
            assert!(matches!(
                b.home,
                BranchHome::Shelved | BranchHome::RemoteOnly { .. }
            ));
        } else {
            let node = inventory
                .nodes
                .iter()
                .find(|n| n.full_ref == b.full_ref)
                .unwrap();
            assert_eq!(node.tip_oid.as_ref(), Some(&tip));
        }
    }
    let flagged = inventory
        .nodes
        .iter()
        .filter(|n| n.needs_alignment)
        .map(|n| n.name.as_str())
        .collect::<Vec<_>>();
    assert_eq!(flagged, expected);
    for path in snapshot(c).keys() {
        let name = path.file_name().unwrap().to_string_lossy();
        assert!(
            !name.starts_with("pending-") && name != "interactive-rebase-session.json",
            "{path:?}"
        );
        if path.extension().is_some_and(|x| x == "lock") {
            // Advisory lock files persist; no operation may still hold one.
            fs::File::open(path).unwrap().try_lock().unwrap();
        }
    }
}
fn assert_seven_family_invariants(repo: &RepoContext, wt: &Path, before: &Checkout, tip: &str) {
    family(repo, wt, &[]);
    let entries = vibe_wt::ops_journal::list_entries(&repo.git_common_dir).unwrap();
    assert!(
        entries
            .iter()
            .filter(|e| e.undone_at_ms.is_none())
            .flat_map(|e| &e.backup_refs)
            .any(|r| oid(wt, r) == tip),
        "{entries:?}"
    );
    cli(wt, &["undo", "--yes"]);
    assert_eq!(&checkout(wt), before);
    family(repo, wt, &[]);
}
fn matrix(args: &[&str]) {
    let d = repo();
    let p = d.path();
    if args.contains(&"--hard") {
        fs::write(p.join("A"), "staged").unwrap();
        git(p, &["add", "A"]);
        fs::write(p.join("A"), "unstaged").unwrap();
    }
    if args[0] == "cherry-pick" {
        git(p, &["switch", "topic"]);
        commit(p, "E", b"extra");
        git(p, &["switch", "main"]);
    }
    let r = RepoContext::discover(p).unwrap();
    let tip = oid(p, "HEAD");
    let before = checkout(p);
    cli(p, &["list"]);
    family(&r, p, &[]);
    preview(p, args);
    for json in [false, true] {
        if json {
            let out = cli(p, &[args, &["--json"]].concat());
            serde_json::from_str::<Value>(&out).unwrap();
        } else {
            let out = cli(p, args);
            assert_eq!(
                out.lines().last(),
                Some("Undo: vwt undo"),
                "{args:?}: {out}"
            );
            if args.contains(&"--hard") {
                assert!(out.contains("Working tree changes saved to shelf (restored by vwt undo)"));
                assert!(!out.contains("shelf-"));
            }
        }
        assert_ne!(oid(p, "HEAD"), tip);
        let log = git(p, &["log", "--format=%s"]);
        match args[0] {
            "drop" => assert_eq!(log, "D\nB\nbase"),
            "reword" => assert_eq!(log, "D\nC\nnew\nA\nbase"),
            "squash" => assert_eq!(log, "D\njoined\nA\nbase"),
            "reset" => {
                assert_eq!(oid(p, "HEAD"), oid(p, &format!("{tip}^")));
                assert_eq!(p.join("D").exists(), !args.contains(&"--hard"));
                assert_eq!(
                    !git(p, &["ls-files", "D"]).is_empty(),
                    args.contains(&"--soft")
                );
            }
            _ => {}
        }
        assert_seven_family_invariants(&r, p, &before, &tip);
    }
}
#[test]
fn rewrite_matrix() {
    matrix(&["reword", "HEAD~2", "-m", "new"]);
    matrix(&["squash", "--commits", "HEAD^", "HEAD~2", "-m", "joined"]);
    matrix(&["drop", "HEAD~3", "HEAD^"]);
    matrix(&["commit", "--amend", "-m", "new"]);
}
#[test]
fn reset_matrix() {
    matrix(&["reset", "HEAD^"]);
    for mode in ["--soft", "--mixed", "--hard"] {
        matrix(&["reset", "HEAD^", mode]);
    }
}
#[test]
fn sequence_matrix() {
    matrix(&["cherry-pick", "topic"]);
    matrix(&["revert", "HEAD"]);
}
#[test]
fn positional_legacy() {
    for verb in ["squash", "rebase"] {
        let d = repo();
        let p = d.path();
        if verb == "rebase" {
            git(p, &["switch", "topic"]);
            commit(p, "E", b"extra");
            git(p, &["switch", "main"]);
        }
        let args = [verb, "topic"];
        let old = oid(p, "HEAD");
        preview(p, &args);
        cli(p, &args);
        assert_ne!(old, oid(p, "HEAD"));
        if verb == "squash" {
            assert_eq!(oid(p, "HEAD^{tree}"), oid(p, &format!("{old}^{{tree}}")));
        } else {
            assert_eq!(oid(p, "HEAD~4"), oid(p, "topic"));
            assert!(p.join("E").exists());
        }
    }
}
#[test]
fn shortcut_previews_and_detached_guards() {
    let d = repo();
    let p = d.path();
    let dir = p.join(".git");
    let before = snapshot(&dir);
    let ids = ["HEAD~2".into(), "HEAD^".into()];
    let RewritePlanOutcome::Preview(v) = squash_commits(p, &ids, None, false, true).unwrap() else {
        panic!("executed preview")
    };
    use vibe_wt::replay_core::RebaseAction::*;
    assert_eq!(
        v.steps.iter().map(|s| s.action.clone()).collect::<Vec<_>>(),
        [Pick, Squash, Pick]
    );
    assert_eq!(v.onto_oid, oid(p, "HEAD~3"));
    assert!(squash_commits(p, &ids[..1], None, false, true).is_err());
    assert!(drop_commits(p, &[], false, true).is_err());
    assert!(matches!(
        drop_commits(p, &ids, false, true),
        Ok(RewritePlanOutcome::Preview(_))
    ));
    assert!(matches!(
        reword_commit(p, "HEAD", "new", false, true),
        Ok(RewritePlanOutcome::Preview(_))
    ));
    assert_eq!(snapshot(&dir), before);
    git(p, &["switch", "--detach"]);
    assert!(reword_commit(p, "HEAD", "new", false, true).is_err());
    assert!(squash_commits(p, &ids, None, false, true).is_err());
    assert!(drop_commits(p, &ids, false, true).is_err());
}
#[test]
fn guards() {
    let d = repo();
    let p = d.path();
    for args in [
        "reword topic -m msg",
        "drop topic",
        "squash --commits topic HEAD~3",
        "drop HEAD HEAD~0",
        "squash --commits HEAD HEAD~0",
        "squash --commits HEAD HEAD~2",
    ] {
        run(p, VWT, &args.split_whitespace().collect::<Vec<_>>(), false);
    }
    assert!(reword_commit(p, "HEAD", " ", false, true).is_err());
    git(p, &["switch", "topic"]);
    commit(p, "E", b"extra");
    git(p, &["switch", "main"]);
    run(p, VWT, &["drop", "topic"], false);
    git(p, &["merge", "--no-edit", "topic"]);
    run(p, VWT, &["drop", "HEAD^"], false);
    for args in [
        "rebase --continue --dry-run",
        "rebase --abort --dry-run",
        "rebase --recover --dry-run",
        "rebase --step pick:HEAD",
        "reset HEAD --hard --mixed",
        "squash topic --commits A B",
    ] {
        assert!(
            WtCli::try_parse_from(std::iter::once("vwt").chain(args.split_whitespace())).is_err()
        );
    }
}
#[test]
fn lifecycle() {
    let d = repo();
    let p = d.path();
    git(p, &["switch", "topic"]);
    commit(p, "base", b"topic");
    git(p, &["switch", "main"]);
    commit(p, "base", b"main");
    let before = checkout(p);
    let tip = oid(p, "HEAD");
    let r = RepoContext::discover(p).unwrap();
    cli(p, &["list"]);
    family(&r, p, &[]);
    assert_eq!(
        preview(p, &["rebase", "-i", "topic"])["steps"]
            .as_array()
            .unwrap()
            .len(),
        5
    );
    let args = ["rebase", "-i", "topic", "--step", "pick:HEAD"];
    preview(p, &args);
    assert!(cli(p, &args).contains("Rebase halted at step"));
    cli(p, &["rebase", "--abort"]);
    assert_eq!(before, checkout(p));
    assert!(cli(p, &args).contains("vwt conflicts resolve"));
    fs::write(p.join("base"), "resolved").unwrap();
    git(p, &["add", "base"]);
    let out = cli(p, &["rebase", "--continue"]);
    assert_eq!(out.lines().last(), Some("Undo: vwt undo"));
    assert_eq!(git(p, &["show", "HEAD:base"]), "resolved");
    assert_seven_family_invariants(&r, p, &before, &tip);
    cli(p, &["rebase", "-i", "HEAD^", "--step", "edit:HEAD"]);
    let session = p.join(".git/vwt/interactive-rebase-session.json");
    let mut v: Value = serde_json::from_slice(&fs::read(&session).unwrap()).unwrap();
    v["phase"] = "Finalizing".into();
    fs::write(&session, v.to_string()).unwrap();
    let result = cli(p, &["rebase", "--recover", "--json"]);
    assert!(serde_json::from_str::<Value>(&result).unwrap()["Completed"].is_object());
    assert!(!session.exists());
}
#[test]
fn sibling_pushed_and_child() {
    for args in [
        &["reset", "HEAD~2"][..],
        &["reword", "HEAD^", "-m", "new"],
        &["rebase", "-i", "HEAD~2", "--step", "pick:HEAD"],
    ] {
        let d = repo();
        let p = d.path();
        let tip = oid(p, "HEAD");

        let extra = tempfile::tempdir().unwrap();
        let wt = extra.path().join("wt2");
        git(
            p,
            &["worktree", "add", "--force", wt.to_str().unwrap(), "main"],
        );
        let allowed = [args, &["--allow-pushed"]].concat();
        run(p, VWT, &allowed, false);
        git(&wt, &["switch", "-c", "child"]);
        git(p, &["update-ref", "refs/remotes/origin/main", &tip]);
        run(p, VWT, args, false);
        assert_eq!(oid(p, "HEAD"), tip);
        cli(p, &["list"]);
        vibe_wt::run_branch_set_target(p, &WtEnv::empty(), "child", "main", true, false).unwrap();
        let preview = preview(p, args);
        assert!(preview.to_string().contains("origin/main"));
        let out = cli(p, &allowed);
        assert!(out.contains("child"), "{out}");
        assert_eq!(oid(&wt, "HEAD"), tip);
        family(&RepoContext::discover(p).unwrap(), p, &["child"]);
    }
}
#[test]
fn binary_modify_delete() {
    use ConflictResolution::*;
    use ConflictSide::*;
    let bytes = b"kept\0\xff\n";
    for side in [Ours, Theirs] {
        for choice in [AcceptOurs, AcceptTheirs, DeleteFile] {
            let d = repo();
            let p = d.path();
            for (branch, owner) in [("topic", Theirs), ("main", Ours)] {
                git(p, &["switch", branch]);
                if side == owner {
                    commit(p, "base", bytes);
                } else {
                    git(p, &["rm", "base"]);
                    git(p, &["commit", "-m", "delete"]);
                }
            }
            run(p, "git", &["merge", "topic"], false);
            let repo = RepoContext::discover(p).unwrap();
            let file = inspect_three_way_conflict(&repo, p, "base").unwrap();
            assert_eq!(
                file.kind,
                ConflictFileKind::ModifyDelete { kept_side: side }
            );
            assert_eq!(file.ours_size, (side == Ours).then_some(bytes.len() as u64));
            assert_eq!(
                file.theirs_size,
                (side == Theirs).then_some(bytes.len() as u64)
            );
            let keep = matches!((&choice, side), (AcceptOurs, Ours) | (AcceptTheirs, Theirs));
            save_resolved_conflict(p, "base", choice).unwrap();
            let index = git(p, &["ls-files", "-s", "--", "base"]);
            if keep {
                assert_eq!(
                    index,
                    format!("100644 {} 0\tbase", git(p, &["hash-object", "base"]))
                );
                assert_eq!(run(p, "git", &["cat-file", "-p", ":base"], true), bytes);
                assert_eq!(fs::read(p.join("base")).unwrap(), bytes);
            } else {
                assert!(index.is_empty());
                run(p, "git", &["cat-file", "-p", ":base"], false);
                assert!(!p.join("base").exists());
            }
        }
    }
}
