#![deny(unsafe_code)]
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};
use tempfile::TempDir;
use vibe_wt::{WtEnv, WtError, git_client::*, local_history::*};

const FILE: &str = "a.txt";
fn command(p: &Path, args: &[&str], input: &str) -> Vec<u8> {
    let mut child = Command::new("git")
        .current_dir(p)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", p.join(".git/no-global"))
        .env("LC_ALL", "C")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}
fn git(p: &Path, args: &[&str]) -> Vec<u8> {
    command(p, args, "")
}
fn fixture(base: &str, disk: &str) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    git(p, &["init", "-q"]);
    for (name, value) in [
        ("user.name", "Tester"),
        ("user.email", "tester@example.org"),
        ("core.autocrlf", "false"),
        ("commit.gpgsign", "false"),
    ] {
        git(p, &["config", name, value]);
    }
    fs::write(p.join(FILE), base).unwrap();
    fs::write(p.join("other.txt"), "base\n").unwrap();
    git(p, &["add", "."]);
    git(p, &["commit", "-qm", "base"]);
    fs::write(p.join("other.txt"), "foreign\n").unwrap();
    git(p, &["add", "other.txt"]);
    fs::write(p.join(FILE), disk).unwrap();
    dir
}
fn id(p: &Path) -> String {
    place_id::resolve_place_id(p, &p.join(".git"), None)
}
fn opts(p: &Path, immediate: bool) -> AcceptHunkOptions {
    AcceptHunkOptions {
        immediate_override: Some(immediate),
        interactive_tty: true,
        user_settings_path: Some(p.join(".git/settings.toml")),
        ..Default::default()
    }
}
fn state(p: &Path, file: &str) -> Vec<Vec<u8>> {
    vec![
        git(p, &["ls-files", "-s"]),
        git(p, &["diff", "--cached"]),
        fs::read(p.join(file)).unwrap(),
        fs::read(p.join("other.txt")).unwrap(),
    ]
}
fn text(edits: &[usize]) -> String {
    (1..=35)
        .map(|i| {
            if edits.contains(&i) {
                format!("edit {i}\n")
            } else {
                format!("line {i}\n")
            }
        })
        .collect()
}
fn stage_case(base: &str, disk: &str, n: usize, answers: &str) {
    let a = fixture(base, disk);
    let b = fixture(base, disk);
    let p = a.path();
    let q = b.path();
    accept_hunk(p, &id(p), FILE, &HunkTarget::Number(n), &opts(p, false)).unwrap();
    command(q, &["add", "-p", "--", FILE], answers);
    assert_eq!(state(p, FILE), state(q, FILE));
}
#[test]
fn split_and_adjacent() {
    stage_case(&text(&[]), &text(&[2, 3, 6]), 2, "s\nn\ny\n");
    stage_case(&text(&[]), &text(&[2, 3, 16]), 1, "y\nn\n");
}
#[test]
fn endings_and_eof_deletion() {
    stage_case("a\r\nb\r\n", "a\r\nB\r\n", 1, "y\n");
    stage_case("a\nb", "a\nB", 1, "y\n");
    stage_case("a\nb\n", "a\n", 1, "y\n");
}
#[test]
fn partial_then_reset() {
    let a = fixture(&text(&[]), &text(&[2]));
    let b = fixture(&text(&[]), &text(&[2]));
    let p = a.path();
    let q = b.path();
    for root in [p, q] {
        git(root, &["add", FILE]);
        fs::write(root.join(FILE), text(&[2, 15, 28])).unwrap();
    }
    accept_hunk(p, &id(p), FILE, &HunkTarget::Number(2), &opts(p, false)).unwrap();
    command(q, &["add", "-p", "--", FILE], "y\nn\n");
    assert_eq!(state(p, FILE), state(q, FILE));
    unstage_selection(
        p,
        &[StageSelection {
            path: FILE.into(),
            hunks: vec![2],
            lines: vec![],
        }],
    )
    .unwrap();
    command(q, &["reset", "-p", "--", FILE], "n\ny\n");
    assert_eq!(state(p, FILE), state(q, FILE));
}
#[test]
fn rename_and_intent_to_add() {
    for rename in [true, false] {
        let a = fixture(&text(&[]), &text(&[]));
        let b = fixture(&text(&[]), &text(&[]));
        let p = a.path();
        let q = b.path();
        let file = "new.txt";
        for root in [p, q] {
            if rename {
                git(root, &["mv", FILE, file]);
            }
            fs::write(root.join(file), text(&[4])).unwrap();
            if !rename {
                git(root, &["add", "-N", file]);
            }
        }
        accept_hunk(p, &id(p), file, &HunkTarget::Number(1), &opts(p, false)).unwrap();
        command(q, &["add", "-p", "--", file], "y\n");
        assert_eq!(state(p, file), state(q, file));
    }
}
fn env(p: &Path) -> WtEnv {
    let mut env = WtEnv::empty();
    env.config_path = Some(p.join(".git/config.toml"));
    env.vibe_settings = Some(p.join(".git"));
    env.home = Some(p.into());
    env
}
#[test]
fn checkout_parity() {
    let a = fixture(&text(&[]), &text(&[2, 15]));
    let b = fixture(&text(&[]), &text(&[2, 15]));
    let p = a.path();
    let q = b.path();
    revert_hunk_or_lines_reversible(
        p,
        &env(p),
        FILE,
        text(&[2, 15]).as_bytes(),
        text(&[15]).as_bytes(),
        "reject",
    )
    .unwrap();
    command(q, &["checkout", "-p", "--", FILE], "y\nn\n");
    assert_eq!(state(p, FILE), state(q, FILE));
}
fn targets(keys: &[HunkKey]) -> Vec<HunkTarget> {
    keys.iter().cloned().map(HunkTarget::Key).collect()
}
fn plan(p: &Path) -> BulkAcceptPlan {
    inspect_accept_all(
        p,
        &id(p),
        FILE,
        opts(p, false).user_settings_path.as_deref(),
    )
    .unwrap()
}
#[test]
fn bulk_and_one_undo() {
    let dir = fixture(&text(&[]), &text(&[2, 15, 28]));
    let p = dir.path();
    let initial = state(p, FILE);
    let head = git(p, &["rev-parse", "HEAD"]);
    let foreign = git(p, &["ls-files", "-s", "other.txt"]);
    let preview = plan(p);
    assert_eq!(preview.eligible_hunks.len(), 3);
    assert!(preview.list_breakdown.is_empty());
    assert_eq!(initial, state(p, FILE));
    let result = accept_hunks_bulk(
        p,
        &id(p),
        FILE,
        &targets(&preview.eligible_hunks),
        &opts(p, true),
    )
    .unwrap();
    assert!(matches!(result,BulkAcceptOutcome::Committed{hunk_keys,..} if hunk_keys.len()==3));
    assert_eq!(git(p, &["rev-list", "--count", "HEAD"]), b"2\n");
    assert_eq!(
        git(p, &["show", "HEAD:a.txt"]),
        text(&[2, 15, 28]).as_bytes()
    );
    assert_eq!(git(p, &["show", "HEAD:other.txt"]), b"base\n");
    assert_eq!(git(p, &["ls-files", "-s", "other.txt"]), foreign);
    vibe_wt::run_undo(p, &WtEnv::empty(), &vibe_wt::UndoOptions::default()).unwrap();
    assert_eq!(git(p, &["rev-parse", "HEAD"]), head);
    assert_eq!(initial, state(p, FILE));
}
#[test]
fn split_lists_commit_active_only() {
    let dir = fixture(&text(&[]), &text(&[2, 15, 28]));
    let p = dir.path();
    fs::write(p.join(".git/settings.toml"),"[vibe.git]\ncommit-mode='changelists'\naccept-commits-immediately=true\naccept-run-hooks=false\n").unwrap();
    let before = plan(p);
    let keys = before.eligible_hunks;
    assert_eq!(keys.len(), 3);
    let moved = move_to_changelist(p, &id(p), "later", Some("deferred"), &[], &keys[1..2]).unwrap();
    let preview = plan(p);
    assert!(preview.is_split_across_lists && preview.immediate);
    assert_eq!(
        preview.active_list_hunks,
        [keys[0].clone(), keys[2].clone()]
    );
    assert_eq!(preview.list_breakdown.len(), 2);
    assert_eq!(
        preview.list_breakdown[0].hunk_keys,
        preview.active_list_hunks
    );
    assert!(preview.list_breakdown[0].active);
    assert_eq!(
        preview.list_breakdown[1],
        BulkListSlice {
            list_id: moved.target_id,
            list_name: "later".into(),
            active: false,
            hunk_keys: keys[1..2].to_vec()
        }
    );
    let mut options = opts(p, true);
    options.immediate_override = None;
    let out = accept_hunks_bulk_checked(
        p,
        &id(p),
        FILE,
        &targets(&preview.active_list_hunks),
        &options,
        Some(&preview.file_revision),
    )
    .unwrap();
    assert!(
        matches!(out,BulkAcceptOutcome::Committed{run_hooks:false,message,..} if message==preview.message_proposal.message)
    );
    assert_eq!(git(p, &["show", "HEAD:a.txt"]), text(&[2, 28]).as_bytes());
    assert_eq!(git(p, &["show", ":a.txt"]), text(&[2, 28]).as_bytes());
    assert_eq!(
        fs::read(p.join(FILE)).unwrap(),
        text(&[2, 15, 28]).as_bytes()
    );
}
#[test]
fn bulk_stage_and_guards() {
    let a = fixture(&text(&[]), &text(&[2, 15, 28]));
    let b = fixture(&text(&[]), &text(&[2, 15, 28]));
    let p = a.path();
    let q = b.path();
    let preview = plan(p);
    let mut picks = targets(&preview.eligible_hunks);
    picks.remove(1);
    let before = state(p, FILE);
    let accept = |ts: &[HunkTarget]| accept_hunks_bulk(p, &id(p), FILE, ts, &opts(p, false));
    assert!(matches!(accept(&[]), Err(WtError::InvalidInput { .. })));
    assert!(matches!(
        accept(&[picks[0].clone(), HunkTarget::Number(1)]),
        Err(WtError::InvalidInput { .. })
    ));
    let lock = p.join(".git/index.lock");
    fs::write(&lock, []).unwrap();
    assert!(matches!(
        accept(&picks),
        Err(WtError::GitIndexLocked { .. })
    ));
    assert_eq!(state(p, FILE), before);
    fs::remove_file(lock).unwrap();
    fs::write(p.join(FILE), text(&[2, 28])).unwrap();
    let changed = state(p, FILE);
    assert!(matches!(
        accept_hunks_bulk_checked(
            p,
            &id(p),
            FILE,
            &picks,
            &opts(p, true),
            Some(&preview.file_revision)
        ),
        Err(WtError::InvalidInput { .. })
    ));
    assert!(matches!(
        accept(&targets(&preview.eligible_hunks)),
        Err(WtError::InvalidInput { .. })
    ));
    assert_eq!(state(p, FILE), changed);
    fs::write(p.join(FILE), text(&[2, 15, 28])).unwrap();
    assert!(
        matches!(accept(&picks).unwrap(),BulkAcceptOutcome::Staged{hunk_keys,..} if hunk_keys.len()==2)
    );
    command(q, &["add", "-p", "--", FILE], "y\nn\ny\n");
    assert_eq!(state(p, FILE), state(q, FILE));
}
#[test]
fn index_only_never_selects_neighbor() {
    let dir = fixture(&text(&[]), &text(&[2]));
    let p = dir.path();
    git(p, &["add", FILE]);
    fs::write(p.join(FILE), text(&[15])).unwrap();
    let file = file_changes(p, &id(p), FILE).unwrap();
    let target = HunkTarget::Key(file.hunks[0].key.clone());
    let preview = plan(p);
    assert_eq!(preview.excluded_ambiguous_count, 1);
    assert_eq!(preview.eligible_hunks.len(), 1);
    let before = state(p, FILE);
    assert!(matches!(
        accept_hunk(p, &id(p), FILE, &target, &opts(p, true)),
        Err(WtError::InvalidInput { .. })
    ));
    assert!(matches!(
        accept_hunks_bulk(p, &id(p), FILE, &[target], &opts(p, true)),
        Err(WtError::InvalidInput { .. })
    ));
    assert_eq!(state(p, FILE), before);
    assert_eq!(git(p, &["rev-list", "--count", "HEAD"]), b"1\n");
}
#[test]
fn excluded_history_writes_nothing_then_capture_reads_by_id() {
    use RevertExcludeReason::*;
    use RevertHistoryPreflight::*;
    let dir = fixture("a", "b");
    let p = dir.path();
    let env = env(p);
    let config = env.config_path.as_ref().unwrap();
    let check = |name, bytes: &[u8], ignored| {
        preflight_reversible_revert(p, &env, name, bytes, ignored).unwrap()
    };
    assert_eq!(check(".env", b"x", false), Excluded(SecretPath));
    assert_eq!(check(FILE, b"x", true), Excluded(IgnoredPath));
    fs::write(config, "[history]\nenabled=false").unwrap();
    assert_eq!(check(FILE, b"x", false), Excluded(Disabled));
    fs::write(config, "[history]\nmax_save_bytes=1024").unwrap();
    assert_eq!(
        check(FILE, &[65; 1025], false),
        Excluded(ExceedsMaxSize {
            bytes: 1025,
            limit: 1024
        })
    );
    assert_eq!(check(FILE, b"before", false), WillCapture);
    assert!(!p.join(".git/vwt").exists());
    let saved =
        capture_before_reversible_revert(p, &env, FILE, b"before", "reject", "review").unwrap();
    let store = LocalHistoryStore::open_git(&p.join(".git"), HistoryPrefs::default()).unwrap();
    let (entry, bytes) = store
        .show_revision(&saved.worktree_key, Path::new(FILE), saved.revision_id)
        .unwrap();
    assert_eq!(entry.reason, HistoryReason::BeforeRollback);
    assert_eq!(bytes, b"before");
}
