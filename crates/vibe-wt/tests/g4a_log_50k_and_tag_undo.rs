specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);

use vibe_wt::{
    cli::{LogArgs, TagArgs, TagSubcommand},
    git_client::{
        CommitDetails, LogBatchConfig, LogCommitRow, LogFilter, LogRefsSnapshot, TagCreateOptions,
        TagEntry, create_tag, delete_tag, list_tags, load_commit_details, load_log_refs,
        resolve_commit_ref, stream_log_commits,
    },
};

#[test]
fn g4a_frozen_log_stream_and_tag_exports_exist() {
    let _ = (
        std::any::type_name::<LogArgs>(),
        std::any::type_name::<TagArgs>(),
        std::any::type_name::<TagSubcommand>(),
        std::any::type_name::<LogFilter>(),
        std::any::type_name::<LogBatchConfig>(),
        std::any::type_name::<LogCommitRow>(),
        std::any::type_name::<LogRefsSnapshot>(),
        std::any::type_name::<CommitDetails>(),
        std::any::type_name::<TagEntry>(),
        std::any::type_name::<TagCreateOptions>(),
        stream_log_commits
            as fn(
                &std::path::Path,
                &LogFilter,
                LogBatchConfig,
                &std::sync::atomic::AtomicBool,
                &mut dyn FnMut(Vec<LogCommitRow>) -> bool,
            ) -> vibe_wt::WtResult<usize>,
        load_log_refs as fn(&std::path::Path) -> vibe_wt::WtResult<LogRefsSnapshot>,
        load_commit_details as fn(&std::path::Path, &str) -> vibe_wt::WtResult<CommitDetails>,
        resolve_commit_ref as fn(&std::path::Path, &str) -> vibe_wt::WtResult<String>,
        list_tags as fn(&std::path::Path) -> vibe_wt::WtResult<Vec<TagEntry>>,
        create_tag
            as fn(
                &std::path::Path,
                &TagCreateOptions,
            ) -> vibe_wt::WtResult<vibe_wt::git_client::TagOpReport>,
        delete_tag
            as fn(
                &std::path::Path,
                &str,
                bool,
            ) -> vibe_wt::WtResult<vibe_wt::git_client::TagOpReport>,
    );
}
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
    sync::atomic::AtomicBool,
    time::Instant,
};
fn run(root: &Path, exe: &str, args: &[&str], ok: bool) -> String {
    let out = Command::new(exe)
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    assert_eq!(out.status.success(), ok, "{args:?} {out:?}");
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}
fn git(root: &Path, args: &[&str]) -> String {
    run(root, "git", args, true)
}
fn vwt(root: &Path, args: &[&str]) -> String {
    run(root, env!("CARGO_BIN_EXE_vwt"), args, true)
}
fn refuse(root: &Path, args: &[&str]) {
    run(root, env!("CARGO_BIN_EXE_vwt"), args, false);
}
fn repo() -> tempfile::TempDir {
    let t = tempfile::tempdir().unwrap();
    let p = t.path();
    git(p, &["init", "-b", "main"]);
    git(p, &["config", "user.name", "Tester"]);
    git(p, &["config", "user.email", "tester@example.org"]);
    for f in ["modify", "rename", "delete"] {
        fs::write(p.join(f), f).unwrap();
    }
    commit(p, "base");
    t
}
fn commit(p: &Path, msg: &str) {
    git(p, &["add", "-A"]);
    git(p, &["commit", "--allow-empty", "-m", msg]);
}
fn json(p: &Path, args: &[&str]) -> serde_json::Value {
    serde_json::from_str(&vwt(p, args)).unwrap()
}
#[test]
fn inspection_and_filters() {
    let t = repo();
    let p = t.path();
    git(p, &["branch", "old"]);
    fs::write(p.join("add"), "new").unwrap();
    fs::write(p.join("modify"), "changed").unwrap();
    fs::remove_file(p.join("delete")).unwrap();
    fs::rename(p.join("rename"), p.join("newname")).unwrap();
    commit(p, "Change\n\nbody");
    git(p, &["tag", "release", "-m", "tag"]);
    let index = fs::read(p.join(".git/index")).unwrap();
    assert!(!p.join(".git/vwt").exists());
    let head = git(p, &["rev-parse", "HEAD"]);
    assert_eq!(resolve_commit_ref(p, "release").unwrap(), head);
    assert!(resolve_commit_ref(p, "--all").is_err());
    assert!(load_commit_details(p, "-p").is_err());
    let refs = load_log_refs(p).unwrap();
    assert_eq!(refs.head_branch.as_deref(), Some("main"));
    assert!(
        refs.by_oid[&head]
            .iter()
            .any(|d| d.short_name == "main" && d.place_badge.as_deref() == Some("wt0"))
    );
    let details = load_commit_details(p, &head).unwrap();
    assert_eq!(details.body, "body");
    assert_eq!(details.contained_in_tags, ["release"]);
    assert_eq!(details.contained_in_branches, ["main"]);
    for status in ["A", "M", "D", "R"] {
        assert!(details.files.iter().any(|f| f.status == status));
    }
    assert!(
        details
            .files
            .iter()
            .any(|f| f.old_path.as_deref() == Some("rename") && f.path == "newname")
    );
    assert!(vwt(p, &["log", "--family"]).contains("Change"));
    assert!(!vwt(p, &["log", "--branch", "old"]).contains("Change"));
    assert!(vwt(p, &["log", "--author", "Nobody"]).is_empty());
    for filter in [["--grep", "change"], ["--path", "add"], ["--limit", "1"]] {
        let value = json(p, &["log", "--json", filter[0], filter[1]]);
        assert_eq!(value["commits"].as_array().unwrap().len(), 1);
        assert_eq!(value["refs"]["head_oid"], head);
    }
    refuse(p, &["log", "--branch=--all"]);
    refuse(p, &["log", "--branch", "missing"]);
    assert_eq!(fs::read(p.join(".git/index")).unwrap(), index);
    assert!(!p.join(".git/vwt").exists());
}
#[test]
fn lifecycle() {
    let t = repo();
    let p = t.path();
    git(p, &["tag", "-a", "first", "-m", "release"]);
    let obj = git(p, &["rev-parse", "refs/tags/first"]);
    assert!(!p.join(".git/vwt").exists());
    assert_eq!(json(p, &["tag", "list", "--json"])[0]["message"], "release");
    assert!(vwt(p, &["tag", "list"]).contains("annotated"));
    for args in [
        vec!["create", "new"],
        vec!["create", "new", "-m", "v1"],
        vec!["delete", "first"],
    ] {
        let mut cmd = vec!["tag"];
        cmd.extend(args);
        cmd.push("--dry-run");
        assert!(vwt(p, &cmd).starts_with("Would "));
    }
    assert!(!p.join(".git/vwt").exists());
    assert!(vwt(p, &["tag", "delete", "first"]).ends_with("Undo: vwt undo"));
    let entries = vibe_wt::ops_journal::list_entries(&p.join(".git")).unwrap();
    let entry = entries.last().unwrap();
    let backup = &entry.backup_refs[0];
    assert!(backup.starts_with("refs/vwt/backup/"));
    assert_eq!(git(p, &["rev-parse", backup]), obj);
    assert_eq!(
        entry.worktree_path.as_ref().unwrap(),
        &p.canonicalize().unwrap()
    );
    vwt(p, &["undo", "--dry-run"]);
    assert!(list_tags(p).unwrap().is_empty());
    git(p, &["tag", "first"]);
    refuse(p, &["undo"]);
    git(p, &["tag", "-d", "first"]);
    git(p, &["update-ref", backup, "HEAD"]);
    vwt(p, &["undo"]);
    assert_eq!(git(p, &["rev-parse", "refs/tags/first"]), obj);
    assert!(vwt(p, &["tag", "create", "lite"]).ends_with("Undo: vwt undo"));
    assert!(
        !list_tags(p)
            .unwrap()
            .iter()
            .find(|t| t.name == "lite")
            .unwrap()
            .annotated
    );
    let guard = vibe_wt::lease::acquire_mutation_lease_guard(
        &p.join(".git"),
        &p.canonicalize().unwrap(),
        "held",
    )
    .unwrap();
    refuse(p, &["undo"]);
    drop(guard);
    git(p, &["switch", "-c", "other"]);
    commit(p, "advance");
    vwt(p, &["undo"]);
    assert_eq!(git(p, &["tag", "-l", "lite"]), "");
    vwt(p, &["tag", "create", "ann", "HEAD", "-m", "a"]);
    let before = git(p, &["rev-parse", "refs/tags/ann"]);
    git(p, &["tag", "-f", "-a", "ann", "-m", "different"]);
    refuse(p, &["undo"]);
    assert_ne!(git(p, &["rev-parse", "refs/tags/ann"]), before);
    git(p, &["symbolic-ref", "refs/tags/ann", "refs/heads/other"]);
    refuse(p, &["undo"]);
    refuse(p, &["tag", "delete", "ann"]);
    refuse(p, &["tag", "create", "ann"]);
    assert_eq!(
        git(p, &["rev-parse", "other"]),
        git(p, &["rev-parse", "HEAD"])
    );
    git(p, &["update-ref", "--no-deref", "refs/tags/ann", &before]);
    vwt(p, &["undo"]);
    assert_eq!(git(p, &["tag", "-l", "ann"]), "");
}
#[test]
fn detached_linked_and_bare() {
    let t = repo();
    let p = t.path();
    let dir = tempfile::tempdir().unwrap();
    let linked = dir.path().join("linked");
    let bare = dir.path().join("bare");
    git(
        p,
        &["worktree", "add", "-b", "side", linked.to_str().unwrap()],
    );
    git(p, &["clone", "--bare", ".", bare.to_str().unwrap()]);
    git(p, &["switch", "--detach"]);
    for root in [p, &linked, &bare] {
        assert!(vwt(root, &["log"]).contains("base"));
        vwt(root, &["tag", "create", "v", "-m", "note"]);
        let obj = git(root, &["rev-parse", "refs/tags/v"]);
        vwt(root, &["tag", "delete", "v"]);
        vwt(root, &["undo"]);
        assert_eq!(git(root, &["rev-parse", "refs/tags/v"]), obj);
        vwt(root, &["undo"]);
        assert!(list_tags(root).unwrap().is_empty());
    }
}
#[test]
fn benchmark_50k() {
    let t = tempfile::tempdir().unwrap();
    let p = t.path();
    git(p, &["init", "-b", "main"]);
    let mut child = Command::new("git")
        .args(["fast-import", "--quiet"])
        .current_dir(p)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let mut pipe = std::io::BufWriter::new(child.stdin.take().unwrap());
        for i in 0..=50_000 {
            let branch = if i == 0 {
                "refs/vwt/backup/private"
            } else {
                "refs/heads/main"
            };
            writeln!(
                pipe,
                "commit {branch}\ncommitter A <a@example.org> {} +0000\ndata 5\nrow!!\n",
                1700000000 + i
            )
            .unwrap();
        }
        pipe.flush().unwrap();
    }
    assert!(child.wait().unwrap().success());
    let hidden = git(p, &["rev-parse", "refs/vwt/backup/private"]);
    let cancel = AtomicBool::new(false);
    let mut sizes = vec![];
    let start = Instant::now();
    let emitted = stream_log_commits(
        p,
        &LogFilter::default(),
        LogBatchConfig::default(),
        &cancel,
        &mut |batch| {
            if sizes.is_empty() {
                let ms = start.elapsed().as_millis();
                println!("50k first batch: {ms} ms");
                assert!(ms < 5000);
            }
            sizes.push(batch.len());
            sizes.len() < 2
        },
    )
    .unwrap();
    assert_eq!(sizes, [100, 500]);
    assert_eq!(emitted, 600);
    let mut count = 0;
    assert_eq!(
        stream_log_commits(
            p,
            &LogFilter::default(),
            LogBatchConfig::default(),
            &cancel,
            &mut |batch| {
                assert!(batch.iter().all(|row| row.oid != hidden));
                count += batch.len();
                true
            }
        )
        .unwrap(),
        50000
    );
    assert_eq!(count, 50000);
    assert!(!p.join(".git/vwt").exists());
}
