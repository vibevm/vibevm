#![deny(unsafe_code)]
use rusqlite::Connection;
use std::{
    fs,
    sync::atomic::{AtomicBool, Ordering},
};
use vibe_agents::sessions::{history::*, journal::*, lock::*, session::*};
fn session() -> Session {
    Session {
        provider: "codex".into(),
        handles: vec!["initial".into()],
        workspace: "repo".into(),
        host: "local".into(),
        kind: Kind::Chat,
        staged: None,
    }
}
fn cmd<'a>(lease: &'a Lease, op: &'a str, event: Event) -> Command<'a> {
    Command {
        lease,
        op,
        timestamp_ms: 1000,
        event,
    }
}
fn send() -> Event {
    Event::Send {
        target: None,
        prompt: Prompt {
            role: "user".into(),
            blocks: vec![Block::Text {
                text: "retry".into(),
            }],
            skills: None,
        },
    }
}
#[test]
#[cfg(target_os = "linux")]
fn retire_only_matching_main() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("db");
    fs::write(&p, b"main").unwrap();
    let wal = dir.path().join("db-wal");
    fs::write(&wal, b"abc").unwrap();
    let l = Lock::acquire(&p).unwrap();
    assert!(matches!(Lock::acquire(&p), Err(Failure::Busy)));
    assert_eq!(l.retire(0), Err(Failure::CompanionMismatch));
    let rollback = dir.path().join("db-journal");
    fs::write(&rollback, []).unwrap();
    assert_eq!(
        Lock::acquire(&p).unwrap().retire(3),
        Err(Failure::CompanionMismatch)
    );
    fs::remove_file(rollback).unwrap();
    let l = Lock::acquire(&p).unwrap();
    fs::rename(&p, dir.path().join("old")).unwrap();
    fs::write(&p, b"successor").unwrap();
    assert!(l.retire(3).is_err());
    assert_eq!(fs::read(&p).unwrap(), b"successor");
    Lock::acquire(&p).unwrap().retire(3).unwrap();
    assert!(!p.exists());
    assert_eq!(fs::read(wal).unwrap(), b"abc");
    assert_eq!(probe(&p), Err(Failure::OpenOrStat("stat", "ENOENT")))
}
#[test]
fn schema_and_ahead_guard() -> Result<()> {
    let d = tempfile::tempdir()?;
    let p = d.path().join("db");
    drop(Journal::open(&p)?);
    let db = Connection::open(&p)?;
    assert_eq!(
        db.query_row("pragma auto_vacuum", [], |r| r.get::<_, i64>(0))?,
        2
    );
    assert_eq!(
        db.query_row("pragma journal_mode", [], |r| r.get::<_, String>(0))?,
        "wal"
    );
    db.execute_batch("PRAGMA user_version=9")?;
    drop(db);
    let bytes = fs::read(&p)?;
    let j = Journal::open(&p)?;
    assert!(j.read_only);
    assert_eq!(j.checkpoint(), Err(Error::ReadOnly));
    drop(j);
    assert_eq!(bytes, fs::read(&p)?);
    Connection::open(&p)?.execute_batch("pragma user_version=-1")?;
    assert!(matches!(Journal::open(&p), Err(Error::Unsupported)));
    Ok(())
}
#[test]
fn staged_rejections_and_replays() -> Result<()> {
    let d = tempfile::tempdir()?;
    let p = d.path().join("db");
    let j = Journal::open(&p)?;
    assert!(matches!(
        j.create(&session(), "me", Some("offline"), true),
        Err(Error::ChatDeclined(_))
    ));
    let l = j.create(&session(), "me", None, false)?;
    let c = AtomicBool::new(false);
    let apply = |id, e| j.apply(cmd(&l, id, e), &c, |s| s == "codex");
    apply("stage", Event::Stage(Some("other".into())))?;
    assert_eq!(apply("reject", send())?.result, Decision::DeniedTarget);
    apply("clear", Event::Stage(None))?;
    assert_eq!(apply("reject", send())?.result, Decision::DeniedTarget);
    assert_eq!(apply("accept", send())?.result, Decision::Accepted(3));
    apply("change", Event::Stage(Some("bad".into())))?;
    assert!(apply("accept", send())?.replayed);
    assert!(matches!(
        apply("accept", Event::Stage(None)),
        Err(Error::Conflict)
    ));
    assert!(matches!(j.attach(&l.id, "other"), Err(Error::Stale)));
    j.release(&l)?;
    let next = j.attach(&l.id, "other")?;
    assert!(matches!(apply("new", send()), Err(Error::Stale)));
    assert!(matches!(
        j.apply(cmd(&next, "withdraw", send()), &c, |_| {
            c.store(true, Ordering::Release);
            true
        }),
        Err(Error::Withdrawn)
    ));
    assert_eq!(j.replay(&l.id, 0, 10)?.boundary, 4);
    drop(j);
    assert!(
        Journal::open(&p)?
            .apply(cmd(&l, "accept", send()), &c, |_| false)?
            .replayed
    );
    Ok(())
}
#[test]
fn quarantine_preserves_prefix_and_outline() -> Result<()> {
    let d = tempfile::tempdir()?;
    let p = d.path().join("db");
    let j = Journal::open(&p)?;
    let l = j.create(&session(), "me", None, false)?;
    for op in ["1", "2", "3"] {
        j.apply(cmd(&l, op, send()), &AtomicBool::new(false), |_| true)?;
    }
    assert_eq!(j.outline(&l.id)?.len(), 3);
    j.checkpoint()?;
    let db = Connection::open(&p)?;
    db.execute_batch("UPDATE outlines SET version=2,body=x'00'")?;
    assert_eq!(j.outline(&l.id)?.len(), 3);
    db.execute_batch(
        "UPDATE events SET body=x'00ff' WHERE seq=2;UPDATE sessions SET record=x'fe'",
    )?;
    drop(j);
    let j = Journal::open(&p)?;
    let page = j.replay(&l.id, 0, 3)?;
    assert!(page.truncated);
    assert_eq!(page.boundary, 1);
    assert!(matches!(j.inspect(&l.id), Err(Error::Unreadable)));
    assert_eq!(
        db.query_row("SELECT body FROM events WHERE seq=2", [], |r| r
            .get::<_, Vec<u8>>(0))?,
        [0, 255]
    );
    Ok(())
}
#[test]
fn projection_bounds_and_approval_labels() {
    assert!(send().validate().is_ok());
    assert!(Event::Compact("я".repeat(131073)).validate().is_err());
    assert!(Event::Questions(vec![String::new(); 5]).validate().is_err());
    assert!(Event::Preview("x".repeat(98305)).validate().is_err());
    assert_eq!(approval_labels(&[], false), "1 Yes · 2 Always · 3 No");
    assert!(
        approval_labels(
            &["Да".into(), "Всегда".into(), "Нет и сказать…".into()],
            true
        )
        .ends_with("3 Нет и сказать…")
    );
    assert_eq!(Kind::default().toggle(false, true), None)
}
#[test]
fn isolated_snapshot_and_chunk_healing() -> Result<()> {
    let d = tempfile::tempdir()?;
    let p = d.path().join("state");
    let db = Connection::open(&p)?;
    db.execute_batch(
        "PRAGMA journal_mode=WAL;CREATE TABLE threads(id TEXT);INSERT INTO threads VALUES('500');",
    )?;
    let rollback = d.path().join("state-journal");
    fs::write(&rollback, [0; 8])?;
    let snap = Snapshot::inspect(&p).unwrap();
    assert!(
        snap.connection()
            .execute_batch("DELETE FROM threads")
            .is_err()
    );
    let ids = (0..502).map(|i| i.to_string()).collect::<Vec<_>>();
    let candidates = ids
        .iter()
        .map(|id| (id.as_str(), if id == "5" { "internal" } else { "subagent" }))
        .collect::<Vec<_>>();
    assert_eq!(heal(snap.connection(), &candidates)?.len(), 500);
    fs::write(rollback, [1; 8])?;
    assert!(matches!(Snapshot::inspect(&p), Err(Diagnostic::Locked)));
    let mut r = Recovery::default();
    assert!(r.can_spawn(true, false));
    assert!(!r.can_spawn(false, true));
    assert!(!r.can_spawn(true, false));
    Ok(())
}
#[test]
fn trusted_dated_rollout_and_twins() -> Result<()> {
    let d = tempfile::tempdir()?;
    let home = d.path().canonicalize()?;
    let base = home.join("sessions/2026/12/23");
    fs::create_dir_all(&base)?;
    let p = base.join("rollout-123.jsonl");
    fs::write(&p, "data")?;
    fs::write(p.with_extension("jsonl.zst"), [])?;
    assert_eq!(twin(&p), Some(p.clone()));
    assert_eq!(
        trusted_rollout(&p, std::slice::from_ref(&home)),
        Some(p.clone())
    );
    assert!(
        trusted_rollout(
            &base.join("../23/rollout-123.jsonl"),
            std::slice::from_ref(&home)
        )
        .is_none()
    );
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&base, base.with_file_name("24"))?;
        assert!(trusted_rollout(&base.join("../24/rollout-123.jsonl"), &[home]).is_none());
    }
    Ok(())
}
#[test]
fn opt_in_redacted_fts_retention_and_weekly_cost() -> Result<()> {
    // Isolate host settings without mutating process-global environment in a test.
    if std::env::var_os("VIBE_TEST_ISOLATED_HOST").is_none() {
        let host = tempfile::tempdir().unwrap();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "opt_in_redacted_fts_retention_and_weekly_cost"])
            .env("VIBE_TEST_ISOLATED_HOST", "1")
            .env("VIBE_SETTINGS", host.path())
            .current_dir(host.path())
            .status()
            .unwrap();
        assert!(status.success());
        return Ok(());
    }
    let settings = std::env::current_dir().unwrap().join("settings.toml");
    std::fs::File::create_new(&settings).unwrap();

    let d = tempfile::tempdir()?;
    let p = d.path().join("search");
    assert!(Index::open(&p, false)?.is_none() && !p.exists());
    let mut index = Index::open(&p, true)?.unwrap();
    let now = 40 * 86400000_i64;
    for i in [1, 8, 31] {
        index.put(Entry {
            id: i.to_string(),
            started_ms: now - i * 86400000,
            cents: 41,
            text: "http://login:pw@host?token=hidden ретраи".into(),
            summary: "auth".into(),
            prompt: "please".into(),
            repo: "main".into(),
            path: "/docs".into(),
            ..Default::default()
        })?;
    }
    assert_eq!(index.weekly_cents(now)?, 41);
    assert_eq!(index.retain_month(now)?, 0);
    assert_eq!(index.search("ретраи", now)?.len(), 3);
    std::fs::write(&settings, "agents.session_history.retention_days=30")?;
    assert_eq!(index.retain_month(now)?, 1);
    let hits = index.search("repo:main path:docs ретраи auth please", now)?;
    assert_eq!(hits.len(), 2);
    assert!(!hits[0].text.contains("login"));
    assert!(index.search("hidden", now)?.is_empty());
    Ok(())
}

#[test]
fn native_history_respects_opt_in() -> Result<()> {
    let d = tempfile::tempdir()?;
    let p = d.path().join("sessions.sqlite");
    let j = Journal::open(&p)?;
    let l = j.create(&session(), "me", None, false)?;
    j.apply(cmd(&l, "send", send()), &AtomicBool::new(false), |_| true)?;
    assert!(native(&p, 0, false)?[0].text.is_empty());
    assert_eq!(native(&p, 0, true)?[0].text, "retry\n");
    Ok(())
}
