specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);

use vibe_wt::ops_remove::{
    PruneBranchSkipped, PruneBranchesOptions, PruneBranchesReport, PrunedBranchEntry,
    run_prune_branches,
};

#[test]
fn p6a2_prune_branches_exports_exist() {
    let opts = PruneBranchesOptions::default();
    assert!(!opts.dry_run);
    let _ = (
        std::any::type_name::<PrunedBranchEntry>(),
        std::any::type_name::<PruneBranchSkipped>(),
        std::any::type_name::<PruneBranchesReport>(),
        run_prune_branches as fn(_, _, _) -> _,
    );
}

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    process::Command,
};
use vibe_wt::{
    UndoOptions, WtEnv,
    family::{FamilyStore, reconcile},
    run_undo,
};
fn git(root: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().into()
}
fn repo() -> tempfile::TempDir {
    let t = tempfile::tempdir().unwrap();
    git(t.path(), &["init", "-qb", "main"]);
    git(t.path(), &["config", "user.name", "Tester"]);
    git(
        t.path(),
        &["config", "user.email", "tester@example.invalid"],
    );
    git(t.path(), &["config", "commit.gpgsign", "false"]);
    git(t.path(), &["commit", "--allow-empty", "-qm", "init"]);
    t
}
fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                walk(root, &p, out);
            } else {
                out.insert(
                    p.strip_prefix(root).unwrap().into(),
                    std::fs::read(&p).unwrap(),
                );
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}
#[test]
fn preview_zero_write_and_live_prune_undo() {
    let t = repo();
    let root = t.path();
    let env = WtEnv::empty();
    git(root, &["checkout", "-qb", "merged"]);
    let store = FamilyStore::new(&root.join(".git"));
    reconcile(&store).unwrap();
    git(root, &["checkout", "main"]);
    let oid = git(root, &["rev-parse", "HEAD"]);
    vibe_wt::family::record_in_place_switch(
        &store,
        root,
        "main",
        &oid,
        Some("merged"),
        None,
        None,
        None,
        None,
    )
    .unwrap();
    assert!(matches!(
        store.read().unwrap().branches["refs/heads/merged"].home,
        vibe_wt::family::BranchHome::Deferred { .. }
    ));
    let before = snapshot(&root.join(".git"));
    let preview = run_prune_branches(
        root,
        &env,
        &PruneBranchesOptions {
            dry_run: true,
            min_age_secs: 0,
        },
    )
    .unwrap();
    assert_eq!(before, snapshot(&root.join(".git")));
    assert_eq!(
        preview
            .pruned
            .iter()
            .map(|b| b.branch.as_str())
            .collect::<Vec<_>>(),
        ["merged"]
    );
    assert!(!preview.pruned[0].removed);
    let report = run_prune_branches(
        root,
        &env,
        &PruneBranchesOptions {
            dry_run: false,
            min_age_secs: 0,
        },
    )
    .unwrap();
    let b = &report.pruned[0];
    assert!(b.removed);
    assert!(!git(root, &["show-ref", b.backup_ref.as_ref().unwrap()]).is_empty());
    assert!(!git(root, &["branch", "--list"]).contains("merged"));
    run_undo(
        root,
        &env,
        &UndoOptions {
            op_id: b.undo_id.clone(),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(git(root, &["branch", "--list"]).contains("merged"));
    assert!(
        FamilyStore::new(&root.join(".git"))
            .read()
            .unwrap()
            .branches
            .contains_key("refs/heads/merged")
    );
}
#[test]
fn safety_gates_and_age() {
    let t = repo();
    let root = t.path();
    let env = WtEnv::empty();
    for b in ["parent", "child", "shelf", "stale", "active", "young"] {
        git(root, &["branch", b]);
    }
    let wt = t.path().join("checkout");
    git(root, &["worktree", "add", wt.to_str().unwrap(), "active"]);
    git(root, &["checkout", "-qb", "unmerged"]);
    std::fs::write(root.join("unique"), "only here").unwrap();
    git(root, &["add", "unique"]);
    git(root, &["commit", "-qm", "unique"]);
    git(root, &["checkout", "main"]);
    let store = FamilyStore::new(&root.join(".git"));
    reconcile(&store).unwrap();
    vibe_wt::run_branch_adopt(root, &env, "child", "parent", false, false, false).unwrap();
    vibe_wt::family::set_branch_shelf_id(&store, "shelf", Some("test-shelf".into())).unwrap();
    git(root, &["branch", "missing"]);
    vibe_wt::run_branch_set_target(root, &env, "stale", "missing", false, false).unwrap();
    git(root, &["branch", "-D", "missing"]);
    let r = run_prune_branches(
        root,
        &env,
        &PruneBranchesOptions {
            dry_run: true,
            min_age_secs: 0,
        },
    )
    .unwrap();
    for (branch, reason) in [
        ("main", "default branch"),
        ("active", "active in worktree"),
        ("shelf", "has shelved uncommitted work"),
        ("parent", "has child branches"),
        ("stale", "stale merge target"),
        ("unmerged", "not integrated into `main`"),
    ] {
        assert!(
            r.skipped
                .iter()
                .any(|b| b.branch == branch && b.reason == reason),
            "{r:?}"
        );
    }
    let aged = run_prune_branches(
        root,
        &env,
        &PruneBranchesOptions {
            dry_run: true,
            min_age_secs: u64::MAX,
        },
    )
    .unwrap();
    assert!(
        aged.skipped
            .iter()
            .any(|b| b.branch == "young" && b.reason == "younger than min-age")
    );
    let live = run_prune_branches(
        root,
        &env,
        &PruneBranchesOptions {
            dry_run: false,
            min_age_secs: 0,
        },
    )
    .unwrap();
    for name in ["parent", "shelf", "stale", "active", "unmerged"] {
        assert!(live.skipped.iter().any(|b| b.branch == name), "{live:?}");
        assert!(!git(root, &["branch", "--list", name]).is_empty());
    }
    assert!(
        live.skipped
            .iter()
            .any(|b| b.branch == "stale" && b.reason == "stale merge target")
    );
}
fn cli(root: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_vwt"))
        .current_dir(root)
        .env("VIBE_SETTINGS", root.join("settings"))
        .args(args)
        .output()
        .unwrap()
}
#[test]
fn cli_human_json_preview_and_live() {
    let t = repo();
    let root = t.path();
    git(root, &["branch", "merged"]);
    let before = snapshot(&root.join(".git"));
    let args = ["prune", "--branches", "--min-age", "0s", "--dry-run"];
    let human = cli(root, &args);
    assert!(
        human.status.success(),
        "{}",
        String::from_utf8_lossy(&human.stderr)
    );
    assert!(String::from_utf8_lossy(&human.stdout).contains("Would prune merged"));
    let json = cli(
        root,
        &[
            "--json",
            "prune",
            "--branches",
            "--min-age",
            "0s",
            "--dry-run",
        ],
    );
    assert!(json.status.success());
    let value: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert!(value.get("candidates").is_some());
    assert_eq!(value["branches"]["pruned"][0]["branch"], "merged");
    assert_eq!(before, snapshot(&root.join(".git")));
    assert_prune_sections(&String::from_utf8_lossy(&human.stdout), &value, true);
    let live = cli(root, &["prune", "--branches", "--min-age", "0s"]);
    assert!(
        live.status.success(),
        "{}",
        String::from_utf8_lossy(&live.stderr)
    );
    assert!(String::from_utf8_lossy(&live.stdout).contains("Undo: vwt undo"));
    assert_prune_sections(&String::from_utf8_lossy(&live.stdout), &value, false);
    assert!(!git(root, &["branch", "--list"]).contains("merged"));
}

fn assert_prune_sections(output: &str, value: &serde_json::Value, dry: bool) {
    assert!(!output.contains("Prune ("), "{output}");
    let (worktrees, branches) = output.split_once("\n\n").expect(output);
    let action = if dry { "to prune" } else { "pruned" };
    for (section, report, label, rows, prefix) in [
        (
            worktrees,
            value,
            "Worktrees",
            "candidates",
            if dry { "Would remove " } else { "Removed " },
        ),
        (
            branches,
            &value["branches"],
            "Branches",
            "pruned",
            if dry { "Would prune " } else { "Pruned " },
        ),
    ] {
        let n = report[rows].as_array().unwrap().len();
        let m = report["skipped"].as_array().unwrap().len();
        assert_eq!(
            section.lines().next().unwrap(),
            format!("{label}: {n} {action}, {m} skipped")
        );
        assert_eq!(
            section
                .lines()
                .filter(|l| l.trim_start().starts_with(prefix))
                .count(),
            n,
            "{output}"
        );
        assert_eq!(
            section
                .lines()
                .filter(|l| l.trim_start().starts_with("Skipped "))
                .count(),
            m,
            "{output}"
        );
    }
}
