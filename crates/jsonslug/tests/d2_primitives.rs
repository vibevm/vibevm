//! Witnesses for existing-only access, atomic initialization and explicit durability.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use jsonslug::{
    CollectionSpec, Durability, EvalRunner, ExecutionPlan, InitOutcome, JsonslugError,
    ProjectionStatus, Store,
    daemon::{self, Operation, Options, Request},
};
use serde_json::json;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Barrier,
    thread,
    time::Duration,
};
fn location() -> (tempfile::TempDir, PathBuf) {
    let mut builder = tempfile::Builder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o700));
    }
    let d = builder.tempdir().unwrap();
    let p = d.path().join("private/store #%.db");
    (d, p)
}
fn specs() -> [CollectionSpec; 2] {
    ["nodes", "pending"].map(|n| CollectionSpec {
        name: n.into(),
        index_paths: vec!["rank".into()],
        fts_paths: vec!["title".into()],
    })
}
fn entries(dir: &Path) -> Vec<std::ffi::OsString> {
    let mut names: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    names.sort();
    names
}
#[test]
fn d2_prim_durability_full_and_normal() {
    let (_d, p) = location();
    for (mode, n) in [(Durability::Full, 2), (Durability::Normal, 1)] {
        assert_eq!(
            Store::open_with_durability(&p, mode)
                .unwrap()
                .synchronous_mode()
                .unwrap(),
            n
        );
    }
    assert_eq!(Store::open(&p).unwrap().synchronous_mode().unwrap(), 1);
}
#[test]
fn d2_prim_open_existing_noncreating_and_readonly() {
    let (_d, p) = location();
    let parent = p.parent().unwrap();
    assert!(Store::open_existing(&p).unwrap().is_none());
    assert!(!parent.exists());
    let mut writer = Store::open(&p).unwrap();
    writer.write_json(br#"{"n":1}"#, &[], None).unwrap();
    let mut live = Store::open_existing(&p).unwrap().unwrap();
    assert_eq!(live.snapshot().unwrap(), (1, json!({"n":1})));
    writer.write_json(br#"{"n":2}"#, &[], None).unwrap();
    assert_eq!(live.snapshot().unwrap(), (2, json!({"n":2})));
    assert!(live.write_json(b"{}", &[], None).is_err());
    drop(live);
    drop(writer);
    let clean = entries(parent);
    assert_eq!(clean, vec![p.file_name().unwrap()]);
    assert!(
        Store::open_existing(&parent.join("absent"))
            .unwrap()
            .is_none()
    );
    let check = || {
        let r = Store::open_existing(&p).unwrap().unwrap();
        assert_eq!(r.snapshot().unwrap(), (2, json!({"n":2})));
        assert_eq!(entries(parent), clean);
        drop(r);
        assert_eq!(entries(parent), clean);
    };
    check();
    #[cfg(unix)]
    {
        use std::os::unix::fs::{PermissionsExt, symlink};
        fs::set_permissions(parent, fs::Permissions::from_mode(0o500)).unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(0o400)).unwrap();
        check();
        fs::set_permissions(parent, fs::Permissions::from_mode(0o700)).unwrap();
        let link = parent.join("alias");
        symlink(&p, &link).unwrap();
        assert!(Store::open_existing(&link).is_err());
        symlink(parent, parent.join("ancestor")).unwrap();
        assert!(Store::open_existing(&parent.join("ancestor/absent")).is_err());
        for suffix in ["-wal", "-shm", "-journal"] {
            let mut side = p.as_os_str().to_owned();
            side.push(suffix);
            symlink(parent.join("absent"), &side).unwrap();
            assert!(Store::open_existing(&p).is_err());
            fs::remove_file(side).unwrap();
        }
    }
    let foreign = parent.join("foreign.db");
    jsonslug::replace_private(&foreign, b"").unwrap();
    assert!(matches!(
        Store::open_existing(&foreign),
        Err(JsonslugError::Schema)
    ));
    rusqlite::Connection::open(&foreign)
        .unwrap()
        .execute_batch("CREATE TABLE foreign_table(x)")
        .unwrap();
    assert!(matches!(
        Store::open_existing(&foreign),
        Err(JsonslugError::Schema)
    ));
}
#[test]
fn d2_prim_snapshot_marker_and_projection_rev() {
    let (_d, p) = location();
    let mut w = Store::open(&p).unwrap();
    let r = Store::open_existing(&p).unwrap().unwrap();
    assert_eq!(r.snapshot().unwrap(), (0, json!({})));
    assert!(!r.has_init_marker("seed").unwrap());
    assert_eq!(r.projection_revision().unwrap(), None);
    for key in ["", "\0", "bad key", "bad\n"] {
        assert!(w.initialize_once(b"{}", &[], key).is_err());
    }
    w.initialize_once(br#"{"n":1}"#, &[], "seed").unwrap();
    assert!(r.has_init_marker("seed").unwrap());
    assert_eq!(r.snapshot().unwrap(), (1, json!({"n":1})));
    assert_eq!(
        w.project(1, "view.json", false).1,
        ProjectionStatus::Published
    );
    assert_eq!(r.projection_revision().unwrap(), Some(1));
    fs::write(p.with_file_name("view.json"), b"edited").unwrap();
    w.write_json(br#"{"n":2}"#, &[], Some(1)).unwrap();
    assert_eq!(
        w.project(2, "view.json", false).1,
        ProjectionStatus::Conflict
    );
    assert_eq!(r.projection_revision().unwrap(), Some(1));
    assert!(matches!(
        w.initialize_once(b"{}", &[], "other"),
        Err(JsonslugError::Conflict {
            expected: 0,
            actual: 2
        })
    ));
    assert!(!r.has_init_marker("other").unwrap());
    thread::scope(|s| {
        s.spawn(move || {
            for i in 3..=128 {
                w.write_json(&serde_json::to_vec(&json!({"n":i})).unwrap(), &[], None)
                    .unwrap();
            }
        });
        loop {
            let (rev, doc) = r.snapshot().unwrap();
            assert_eq!(doc, json!({"n":rev}));
            if rev >= 128 {
                break;
            }
        }
    });
}
#[test]
fn d2_prim_initialize_once_concurrent_race() {
    let (_d, p) = location();
    const N: usize = 8;
    let barrier = Barrier::new(N);
    let results = thread::scope(|s| {
        let handles: Vec<_> = (0..N)
            .map(|i| {
                let (p, barrier) = (&p, &barrier);
                s.spawn(move || {
                    let row = json!({"rank":i,"title":"feat/a-b"});
                    let doc = json!({"nodes":{"a":row},"pending":{"b":row}});
                    barrier.wait();
                    Store::open(p)
                        .unwrap()
                        .initialize_once(&serde_json::to_vec(&doc).unwrap(), &specs(), "seed")
                        .unwrap()
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap())
            .collect::<Vec<_>>()
    });
    let winners: Vec<_> = results
        .iter()
        .enumerate()
        .filter(|(_, r)| **r == InitOutcome::Initialized { revision: 1 })
        .map(|(i, _)| i)
        .collect();
    assert_eq!(winners.len(), 1);
    assert_eq!(
        results
            .iter()
            .filter(|r| **r == InitOutcome::AlreadyInitialized { revision: 1 })
            .count(),
        N - 1
    );
    let i = winners[0];
    let row = json!({"rank":i,"title":"feat/a-b"});
    let mut r = Store::open_existing(&p).unwrap().unwrap();
    for n in ["nodes", "pending"] {
        let q = r
            .query(
                &format!(".{n}[] | select(.rank == {i})"),
                None,
                &EvalRunner::Unavailable,
                Default::default(),
            )
            .unwrap();
        assert_eq!(q.plan, ExecutionPlan::SqlIndex);
        assert_eq!(q.values, vec![row.clone()]);
        assert_eq!(r.search(n, "feat/a-b", 10).unwrap(), q.values);
    }
}
#[test]
fn d2_prim_store_search_on_readonly_handle() {
    let (_d, p) = location();
    Store::open(&p)
        .unwrap()
        .initialize_once(
            br#"{"nodes":{"a":{"title":"feat/a-b"}},"pending":{}}"#,
            &specs(),
            "seed",
        )
        .unwrap();
    let r = Store::open_existing(&p).unwrap().unwrap();
    assert_eq!(
        r.search("nodes", "feat/a-b", 10).unwrap(),
        vec![json!({"title":"feat/a-b"})]
    );
    for text in ["", "---"] {
        assert!(r.search("nodes", text, 10).unwrap().is_empty());
    }
    assert!(r.search("nodes", "a\0b", 10).is_err());
    assert!(r.search("nodes", &"a".repeat(4097), 10).is_err());
}
#[test]
fn d2_prim_evict_if_running_no_spawn_and_live() {
    let (d, p) = location();
    let run = d.path().join("runtime");
    let bin = d.path().join(if cfg!(windows) {
        "jsonslug.exe"
    } else {
        "jsonslug"
    });
    let mut o = Options::new(run.clone(), bin.clone());
    o.idle_exit = Some(Duration::from_secs(8));
    assert!(!daemon::evict_if_running(&o, &p).unwrap());
    assert!(!run.exists());
    fs::copy(env!("CARGO_BIN_EXE_jsonslug"), &bin).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&bin, fs::Permissions::from_mode(0o700)).unwrap();
    }
    o.mode = daemon::Mode::Daemon;
    daemon::execute(&o, &Request::new(p.clone(), Operation::Status)).unwrap();
    let result = daemon::evict_if_running(&o, &p);
    daemon::execute(&o, &Request::new(p, Operation::Shutdown)).unwrap();
    assert!(result.unwrap());
}
