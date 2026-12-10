specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-INTEGRATION");
use super::{dir_meta_cache::DirMeta, workspace_db::*, workspace_worker::WorkspaceWorker};
use crate::commands::workspace_tui::{Screen, WorkspaceApp};
use anyhow::{Context, Result};
use serde_json::{Value, json};
use std::{
    fs,
    path::Path,
    thread,
    time::{Duration, Instant},
};
fn row(path: &str) -> DirMeta {
    DirMeta {
        path: path.into(),
        ..Default::default()
    }
}
fn root() -> Result<tempfile::TempDir> {
    let mut builder = tempfile::Builder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o700));
    }
    Ok(builder.tempdir()?)
}
fn worker(root: &Path) -> Result<WorkspaceWorker> {
    WorkspaceWorker::start(root.into()).context("worker spawn")
}
fn observe(w: &mut WorkspaceWorker, n: usize) -> Result<Vec<DirMeta>> {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(8) {
        if let Some(rows) = w.try_drain_remote()
            && rows.len() == n
        {
            return Ok(rows);
        }
        thread::sleep(Duration::from_millis(10));
    }
    anyhow::bail!("no snapshot with {n} entries")
}
#[test]
fn d2_wsdb_legacy_array_migration_preserves_backup() -> Result<()> {
    let root = root()?;
    let legacy = root.path().join("dir_meta_cache.json");
    let mut latest = row("z");
    latest.worktree_branch = Some("new".into());
    let backup =
        serde_json::to_vec_pretty(&json!({"schema":1,"entries":[row("z"),row("a"),latest]}))?;
    fs::write(&legacy, &backup)?;
    let db = open_workspace(root.path(), Default::default())?;
    let (rev, doc) = db.snapshot()?;
    assert_eq!(doc["next_order"], 3);
    assert_eq!(doc["entries"]["a"]["last_seen_order"], 2);
    assert_eq!(doc["entries"]["z"]["last_seen_order"], 3);
    assert_eq!(
        read_if_newer(&db, 0).context("import")?.1,
        [row("a"), latest]
    );
    drop(db);
    let reopened = open_workspace(root.path(), Default::default())?;
    assert_eq!(reopened.snapshot()?, (rev, doc));
    assert_eq!(fs::read(legacy)?, backup);
    Ok(())
}
#[test]
fn d2_wsdb_two_clients_disjoint_merge_and_no_passive_churn() -> Result<()> {
    let root = root()?;
    let mut a = worker(root.path())?;
    observe(&mut a, 0)?;
    let mut b = worker(root.path())?;
    observe(&mut b, 0)?;
    a.enqueue_upsert(row("left"));
    b.enqueue_upsert(row("right"));
    for w in [&mut a, &mut b] {
        let rows = observe(w, 2)?;
        assert!(rows.contains(&row("left")) && rows.contains(&row("right")));
    }
    let db = open_workspace(root.path(), Default::default())?;
    let rev = db.revision()?;
    for _ in 0..3 {
        thread::sleep(Duration::from_millis(110));
        assert!(read_if_newer(&db, rev).is_none());
    }
    assert_eq!(rev, db.revision()?);
    assert!(a.try_drain_remote().is_none() && b.try_drain_remote().is_none());
    for w in [a, b] {
        w.shutdown_bounded(Duration::from_millis(250));
    }
    Ok(())
}
#[test]
fn d2_wsdb_eviction_enforces_entry_and_byte_caps() -> Result<()> {
    let root = root()?;
    let mut db = open_workspace(root.path(), Default::default())?;
    let count = WorkspaceLimits {
        max_entries: 2,
        ..Default::default()
    };
    upsert_batch(&mut db, &[row("z"), row("b"), row("a")], count)?;
    assert_eq!(
        read_if_newer(&db, 0).context("count")?.1,
        [row("b"), row("a")]
    );
    let mut large = row("new");
    large.family_id = Some("x".repeat(800));
    upsert_batch(
        &mut db,
        &[large.clone()],
        WorkspaceLimits {
            max_entries: 1,
            ..count
        },
    )?;
    let cap = serde_json::to_vec(&db.document()?)?.len();
    // The test uses equal-width orders: exactly the newest document fits.
    let budget = WorkspaceLimits {
        max_entries: 10,
        max_bytes: cap,
    };
    upsert_batch(&mut db, &[row("z"), row("b"), large.clone()], budget)?;
    assert_eq!(read_if_newer(&db, 0).context("bytes")?.1, [large]);
    assert_eq!(serde_json::to_vec(&db.document()?)?.len(), cap);
    Ok(())
}
#[test]
fn d2_wsdb_fts_search_and_noncreating_absent() -> Result<()> {
    let root = root()?;
    let absent = root.path().join("absent");
    assert!(search_entries(&workspace_db_path(&absent), "vibe-cli", 5).is_empty());
    assert!(!absent.exists());
    let mut db = open_workspace(root.path(), Default::default())?;
    let mut meta = row("unrelated");
    meta.vibe_coord = Some("org.test/vibe-cli".into());
    meta.worktree_branch = Some("feat/a-b".into());
    upsert_batch(&mut db, std::slice::from_ref(&meta), Default::default())?;
    for query in ["vibe-cli", "feat/a-b"] {
        assert_eq!(
            search_entries(&workspace_db_path(root.path()), query, 5),
            [meta.clone()]
        );
    }
    Ok(())
}
#[test]
fn d2_wsdb_shadow_projection_and_corrupt_shadow_resilience() -> Result<()> {
    let root = root()?;
    let mut w = worker(root.path())?;
    w.enqueue_upsert(row("survives"));
    observe(&mut w, 1)?;
    w.shutdown_bounded(Duration::from_millis(250));
    let path = workspace_shadow_path(root.path());
    let doc: Value = serde_json::from_slice(&fs::read(&path)?)?;
    assert!(doc.get("_projection").is_some());
    assert_eq!(doc["entries"]["survives"]["path"], "survives");
    fs::write(path, b"not json")?;
    let db = open_workspace(root.path(), Default::default())?;
    assert_eq!(
        read_if_newer(&db, 0).context("database snapshot")?.1,
        [row("survives")]
    );
    Ok(())
}
#[test]
fn d2_wsdb_nonblocking_under_held_lock_and_clean_app_new() -> Result<()> {
    use std::{
        io::{BufRead, BufReader},
        process::{Command, Stdio},
    };
    let root = root()?;
    let app = WorkspaceApp::new(Screen::Files, None, root.path().into(), None, true);
    assert!(app.workspace_worker.is_none());
    assert!(app.layout.is_none());
    assert!(!workspace_db_path(root.path()).exists());
    drop(app);
    let mut w = worker(root.path())?;
    observe(&mut w, 0)?;
    // A separate process holds a real SQLite transaction until the parent closes stdin.
    let mut lock=Command::new(if cfg!(windows) {"python"} else {"python3"}).args(["-I","-c","import sqlite3,sys; c=sqlite3.connect(sys.argv[1]); c.execute('BEGIN EXCLUSIVE'); print('locked', flush=True); sys.stdin.read(); c.rollback()"])
        .arg(workspace_db_path(root.path())).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
    let mut ack = String::new();
    BufReader::new(lock.stdout.take().context("lock stdout")?).read_line(&mut ack)?;
    assert_eq!(ack.trim(), "locked");
    let start = Instant::now();
    for i in 0..256 {
        w.enqueue_upsert(row(&i.to_string()));
        let _ = w.try_drain_remote();
    }
    assert!(start.elapsed() < Duration::from_millis(100));
    let start = Instant::now();
    w.shutdown_bounded(Duration::from_millis(150));
    assert!(start.elapsed() < Duration::from_millis(250));
    drop(lock.stdin.take());
    assert!(lock.wait()?.success());
    // Do not remove the temporary directory while the detached writer is still finishing.
    let start = Instant::now();
    while search_entries(&workspace_db_path(root.path()), "255", 1).is_empty() {
        anyhow::ensure!(
            start.elapsed() < Duration::from_secs(8),
            "pending batch not flushed after unlock"
        );
        thread::sleep(Duration::from_millis(20));
    }
    Ok(())
}
