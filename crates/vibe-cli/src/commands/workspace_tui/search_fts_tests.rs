#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-INTEGRATION");
use super::{
    search_everywhere::{Category, Item, Target},
    search_fts::{Hits, Worker, eligible, lookup},
    search_worktrees::Checkout,
    tui_store::{
        dir_meta_cache::DirMeta, workspace_db::workspace_db_path, workspace_worker::WorkspaceWorker,
    },
    *,
};
use anyhow::Context;
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::{
    path::Path,
    sync::mpsc,
    time::{Duration, Instant},
};

fn key(app: &mut WorkspaceApp, code: KeyCode) -> Result<()> {
    let _ = shell::handle(&Event::Key(KeyEvent::new(code, KeyModifiers::NONE)), app)?;
    Ok(())
}
fn type_query(app: &mut WorkspaceApp, text: &str) -> Result<()> {
    for c in text.chars() {
        key(app, KeyCode::Char(c))?;
    }
    Ok(())
}
fn app(path: &Path) -> WorkspaceApp {
    WorkspaceApp::new(Screen::Files, None, path.into(), None, true)
}
fn meta(path: PathBuf) -> DirMeta {
    DirMeta {
        path,
        ..Default::default()
    }
}
fn install_hits(app: &mut WorkspaceApp, hits: Hits) -> Result<()> {
    let mut batch = Some(hits);
    app.search_fts.worker = Worker::with_backend(move |_, _| batch.take().unwrap_or_default());
    await_hits(app)
}
fn await_hits(app: &mut WorkspaceApp) -> Result<()> {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(5) {
        if app.sync_fts() {
            app.refresh_search_items();
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    anyhow::bail!("search did not publish")
}
#[test]
fn d2_fts_queries_punctuation_quotes_short_and_oversize() -> Result<()> {
    let root = tempfile::tempdir()?;
    let db = workspace_db_path(root.path());
    let mut writer = WorkspaceWorker::start(root.path().into()).context("test writer")?;
    let row = DirMeta {
        worktree_branch: Some("feat/a-b".into()),
        vibe_coord: Some("demo/vibe-cli".into()),
        family_id: Some("wt1".into()),
        ..meta(root.path().join("OR"))
    };
    writer.enqueue_upsert(row.clone());
    let start = Instant::now();
    while !writer
        .try_drain_remote()
        .is_some_and(|rows| rows.contains(&row))
    {
        anyhow::ensure!(
            start.elapsed() < Duration::from_secs(5),
            "fixture not committed"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    for q in ["feat/a-b", "vibe-cli", "wt1", "\"wt1\"", "wt1*", "\"OR\""] {
        assert!(eligible(q));
        assert_eq!(lookup(Some(&db), q, &[]).workspace, [row.clone()], "{q}");
    }
    for q in ["", "界", "界界", "OR", "*\"-", &"a".repeat(4097)] {
        assert!(!eligible(q));
        assert!(lookup(Some(&db), q, &[]).workspace.is_empty());
    }
    assert!(eligible("界界!"));
    Ok(())
}
#[test]
fn d2_fts_preserves_fuzzy_infix_subsequence_and_highlights() -> Result<()> {
    let root = tempfile::tempdir()?;
    for (query, title, ranges) in [
        ("wlk", "wal-locks", vec![(0, 1), (4, 5), (7, 8)]),
        ("all", "smallest", vec![(2, 3), (3, 4), (4, 5)]),
        ("éλx", "É-Λ-x", vec![(0, 1), (2, 3), (4, 5)]),
    ] {
        let mut app = app(root.path());
        let path = root.path().join(title);
        app.dir_cache.insert(meta(path.clone()));
        key(&mut app, KeyCode::F(1))?;
        type_query(&mut app, query)?;
        let target = Target::Dir { path };
        let before = app
            .omni
            .search
            .matches
            .iter()
            .find(|m| m.item.target == target)
            .context("fuzzy hit")?
            .clone();
        assert_eq!(before.highlights, ranges, "{title}");
        let other = root.path().join("token-only");
        install_hits(
            &mut app,
            Hits {
                workspace: vec![meta(other.clone())],
                ..Default::default()
            },
        )?;
        let after = app
            .omni
            .search
            .matches
            .iter()
            .find(|m| m.item.target == target)
            .context("still fuzzy")?;
        assert_eq!((after.score, &after.highlights), (before.score, &ranges));
        let matched: String = after
            .highlights
            .iter()
            .flat_map(|&(start, end)| title.chars().skip(start).take(end - start))
            .collect();
        assert_eq!(matched.to_lowercase(), query);
        let extra = app
            .omni
            .search
            .matches
            .iter()
            .find(|m| {
                m.item.target
                    == Target::Dir {
                        path: other.clone(),
                    }
            })
            .context("FTS only")?;
        assert!(extra.highlights.is_empty() && extra.score < after.score);
    }
    Ok(())
}
#[test]
fn d2_fts_live_precedence_and_no_removed_resurrection() -> Result<()> {
    let root = tempfile::tempdir()?;
    let root = root.path();
    std::fs::create_dir(root.join("child"))?;
    let mut app = app(root);
    app.worktrees.wtw5_seed_family(root)?;
    let active = root.join(".git");
    let external = root.join("outside.git");
    let checkout = |common: &Path, path: &Path, branch: &str| Checkout {
        common: common.into(),
        path: path.into(),
        branch: branch.into(),
        slot: Some(1),
        family_id: Some("wt1".into()),
    };
    let cached = |row: &Checkout| DirMeta {
        git_common_dir: Some(row.common.clone()),
        worktree_branch: Some("stale".into()),
        family_id: Some("wt1".into()),
        ..meta(row.path.clone())
    };
    let child = checkout(&active, &root.join("child"), "outdated");
    let gone = checkout(&active, &root.join("gone"), "removed");
    let ext = checkout(&external, &root.join("other"), "committed");
    app.dir_cache.insert(cached(&child));
    app.dir_cache.insert(cached(&gone));
    app.dir_cache.insert(cached(&ext));
    key(&mut app, KeyCode::F(1))?;
    type_query(&mut app, "wt1")?;
    let project = DirMeta {
        vibe_kind: Some("feat".into()),
        vibe_coord: Some("demo/project".into()),
        ..meta(root.join("project"))
    };
    install_hits(
        &mut app,
        Hits {
            workspace: vec![cached(&gone), cached(&child), cached(&ext), project.clone()],
            family: vec![gone.clone(), child.clone(), ext.clone()],
        },
    )?;
    let mut items = Vec::<Item>::new();
    app.checkout_search_items(&mut items);
    let wt = |r: &Checkout| Target::Worktree {
        common_dir: r.common.clone(),
        path: r.path.clone(),
    };
    assert!(!items.iter().any(|i| i.target == wt(&gone)));
    let live = app
        .worktrees
        .checkouts()
        .find(|r| r.path == child.path)
        .context("live row")?;
    assert_eq!(
        items.iter().find(|i| i.target == wt(&child)),
        Some(&live.item())
    );
    assert_eq!(
        items
            .iter()
            .filter(|i| i.target == wt(&ext))
            .collect::<Vec<_>>(),
        [&ext.item()]
    );
    assert!(
        app.omni
            .search
            .matches
            .iter()
            .any(|m| m.item.target == wt(&ext))
    );
    assert!(items.iter().any(|i| i.target
        == Target::Dir {
            path: child.path.clone()
        }));
    assert_eq!(app.search_dir_meta(&project.path), Some(&project));
    assert!(app.dir_cache.peek(&project.path).is_none());
    Ok(())
}
#[test]
fn d2_fts_stalled_worker_nonblocking_and_stale_session_discarded() -> Result<()> {
    let root = tempfile::tempdir()?;
    let mut app = app(root.path());
    let (started, calls) = mpsc::channel();
    let (release, gate) = mpsc::channel();
    let ghost = root.path().join("stale");
    let stale = meta(ghost.clone());
    app.search_fts.worker = Worker::with_backend(move |g, _| {
        let _ = started.send(g.query.clone());
        if gate.recv_timeout(Duration::from_secs(5)).is_err() {
            return Hits::default();
        }
        Hits {
            workspace: vec![stale.clone()],
            ..Default::default()
        }
    });
    key(&mut app, KeyCode::F(1))?;
    type_query(&mut app, "abc")?;
    assert_eq!(calls.recv_timeout(Duration::from_secs(2))?, "abc");
    let original = app.omni.search.palette_session;
    let start = Instant::now();
    type_query(&mut app, "d")?;
    key(&mut app, KeyCode::Backspace)?;
    key(&mut app, KeyCode::Esc)?;
    key(&mut app, KeyCode::F(1))?;
    type_query(&mut app, "abc")?;
    assert!(
        app.omni.search.palette_session != original && start.elapsed() < Duration::from_secs(1)
    );
    release.send(())?;
    assert_eq!(calls.recv_timeout(Duration::from_secs(2))?, "abc"); // first reply now queued
    assert!(!app.sync_fts());
    assert!(app.search_dir_meta(&ghost).is_none());
    // Same session and same text, but a different sequence number.
    type_query(&mut app, "z")?;
    key(&mut app, KeyCode::Backspace)?;
    release.send(())?;
    assert_eq!(calls.recv_timeout(Duration::from_secs(2))?, "abc");
    assert!(!app.sync_fts());
    assert!(app.search_dir_meta(&ghost).is_none());
    release.send(())?;
    await_hits(&mut app)?;
    assert!(
        app.omni
            .search
            .matches
            .iter()
            .any(|m| m.item.category == Category::Dir
                && m.item.target
                    == Target::Dir {
                        path: ghost.clone()
                    })
    );
    Ok(())
}
#[test]
fn d2_fts_absent_db_creates_nothing_and_falls_back() -> Result<()> {
    let root = tempfile::tempdir()?;
    let absent = root.path().join("absent");
    let db = workspace_db_path(&absent);
    let mut app = app(root.path());
    assert!(app.search_fts.worker.is_none());
    app.dir_cache.insert(DirMeta {
        git_common_dir: Some(absent.join("repo.git")),
        family_id: Some("wt1".into()),
        ..meta(root.path().join("wal-locks"))
    });
    app.search_fts.worker = Worker::start(Some(db));
    key(&mut app, KeyCode::F(1))?;
    type_query(&mut app, "wlk")?;
    let before = app
        .omni
        .search
        .matches
        .iter()
        .map(|m| m.item.clone())
        .collect::<Vec<_>>();
    assert!(before.iter().any(|i| i.title == "wal-locks"));
    await_hits(&mut app)?;
    assert_eq!(
        before,
        app.omni
            .search
            .matches
            .iter()
            .map(|m| m.item.clone())
            .collect::<Vec<_>>()
    );
    assert!(!absent.exists());
    Ok(())
}
