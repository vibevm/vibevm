#![deny(unsafe_code)]
use std::{
    fs,
    path::Path,
    time::{Duration, Instant},
};
use tempfile::{TempDir, tempdir};
use vibe_wt::{fs_watch::*, staged_io::*};
fn receive(s: &Subscription) -> Event {
    s.recv_timeout(Duration::from_secs(4))
        .expect("event timeout")
}
fn ready(s: &Subscription) {
    assert_eq!(receive(s), Event::Started);
    assert_eq!(receive(s), Event::Subscribed)
}
#[test]
fn lifecycle_filter_generation() {
    let d = tempdir().unwrap();
    let mut w = Watcher::default();
    let p = d.path();
    let old = w.subscribe("a", "c", p, Options::default());
    ready(&old);
    let s = w.subscribe(
        "a",
        "c",
        p,
        Options {
            exclude: vec![glob::Pattern::new("*.tmp").unwrap()],
            ..Options::default()
        },
    );
    ready(&s);
    assert_ne!(old.generation, s.generation);
    assert_eq!(receive(&old), Event::Unsubscribed);
    fs::create_dir(p.join(".git")).unwrap();
    fs::write(p.join(".git/index"), "x").unwrap();
    fs::write(p.join("foo.tmp"), "x").unwrap();
    fs::write(p.join("a"), "hello").unwrap();
    assert_eq!(
        receive(&s),
        Event::Files(vec![Change {
            path: p.join("a"),
            directory: false,
            removed: false
        }])
    );
    w.disconnect("c");
    assert_eq!(receive(&s), Event::Unsubscribed);
    assert!(!w.unsubscribe("a"));
}
#[test]
fn overflow_collapses() {
    let d = tempdir().unwrap();
    let mut w = Watcher::default();
    let s = w.subscribe("a", "c", d.path(), Options::default());
    ready(&s);
    for _ in 0..33 {
        w.overflow("a")
    }
    assert_eq!(receive(&s), Event::Delivery(Health::Stalled));
    assert_eq!(receive(&s), Event::ResyncRequired);
    assert_eq!(receive(&s), Event::Delivery(Health::Unknown));
    w.shutdown();
    assert_eq!(receive(&s), Event::Shutdown)
}
#[test]
fn unsupported_snapshot() {
    let d = tempdir().unwrap();
    let p = d.path().join("file");
    fs::write(&p, "text").unwrap();
    let s = Watcher::default().subscribe(
        "n",
        "c",
        &p,
        Options {
            mode: Mode::File,
            remote: true,
            ..Options::default()
        },
    );
    assert_eq!(receive(&s), Event::Started);
    assert_eq!(receive(&s), Event::Delivery(Health::Paused));
    assert_eq!(receive(&s), Event::Unsupported(Some(b"text".to_vec())))
}
#[test]
fn health_reset() {
    let mut c = Canary::default();
    let t = Instant::now();
    let tick = |n| t + Duration::from_secs(n);
    assert_eq!(c.tick(t, true), Action::Probe);
    c.tick(tick(5), true);
    assert_eq!(c.health(), Health::Degraded);
    assert_eq!(c.tick(tick(15), true), Action::Probe);
    c.tick(tick(20), true);
    assert_eq!(c.health(), Health::Stalled);
    assert_eq!(c.tick(tick(920), true), Action::Reset);
    c.delivered(tick(921));
    assert_eq!(c.health(), Health::Healthy);
    c.tick(tick(922), false);
    assert_eq!(c.health(), Health::Unknown)
}
#[test]
fn fuse_and_retry() {
    let mut f = CrashFuse::default();
    let t = Instant::now();
    for i in (0..10).rev() {
        f.register(i.to_string())
    }
    assert!(f.tick(t, false).is_empty());
    assert_eq!(f.tick(t, true).len(), 8);
    assert!(f.tick(t, true).is_empty());
    assert_eq!(f.tick(t + Duration::from_secs(10), true), ["8", "9"]);
    let mut r = Retry::default();
    r.limited(t);
    assert!(!r.due(t));
    r.reconnect(t);
    assert!(r.due(t));
    assert!(r.recovered());
    assert!(!r.recovered())
}
fn owner() -> Owner {
    Owner {
        connection: "c".into(),
        principal: "p".into(),
    }
}
fn setup() -> (TempDir, TempDir, Staging) {
    let w = tempdir().unwrap();
    let d = tempdir().unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(d.path(), fs::Permissions::from_mode(0o700)).unwrap();
    }
    let s = Staging::open(w.path(), d.path()).unwrap();
    (w, d, s)
}
#[test]
fn quotas_and_ownership() {
    let (_w, _d, mut s) = setup();
    let begin = |s: &mut Staging, size| s.begin(owner(), Kind::Upload, Path::new("a"), size, None);
    assert!(matches!(begin(&mut s, MAX_SAVE + 1), Err(Error::Limit)));
    let id = begin(&mut s, 4).unwrap();
    begin(&mut s, MAX_SAVE).unwrap();
    assert!(matches!(begin(&mut s, 0), Err(Error::Limit)));
    assert!(matches!(
        s.chunk(id, &owner(), Kind::Upload, 1, b"x"),
        Err(Error::OutOfOrder)
    ));
    assert!(matches!(
        s.commit(id, &owner(), Kind::Save),
        Err(Error::Unknown)
    ));
    let mut other = owner();
    other.principal = "other".into();
    assert!(matches!(
        s.abort(id, &other, Kind::Upload),
        Err(Error::Unknown)
    ));
    s.chunk(id, &owner(), Kind::Upload, 0, b"abc").unwrap();
    assert!(matches!(
        s.commit(id, &owner(), Kind::Upload),
        Err(Error::Incomplete)
    ));
    s.disconnect("c");
    let id = begin(&mut s, 1).unwrap();
    s.expire(Instant::now() + Duration::from_secs(121));
    assert!(matches!(
        s.commit(id, &owner(), Kind::Upload),
        Err(Error::Unknown)
    ))
}
#[test]
fn publish_and_conflict() {
    let (w, _d, mut s) = setup();
    let p = w.path().join("a");
    let id = s.begin(owner(), Kind::Upload, &p, 2, None).unwrap();
    s.chunk(id, &owner(), Kind::Upload, 0, b"ab").unwrap();
    s.commit(id, &owner(), Kind::Upload).unwrap();
    assert_eq!(fs::read(&p).unwrap(), b"ab");
    assert!(matches!(
        s.begin(owner(), Kind::Upload, &p, 1, None),
        Err(Error::Conflict)
    ));
    for stale in [false, true] {
        let id = s
            .begin(owner(), Kind::Save, &p, 1, Some(Base::read(&p).unwrap()))
            .unwrap();
        s.chunk(id, &owner(), Kind::Save, 0, b"c").unwrap();
        if stale {
            fs::write(&p, "other").unwrap();
            assert!(matches!(
                s.commit(id, &owner(), Kind::Save),
                Err(Error::Conflict)
            ));
            assert_eq!(fs::read(&p).unwrap(), b"other")
        } else {
            s.commit(id, &owner(), Kind::Save).unwrap();
            assert_eq!(fs::read(&p).unwrap(), b"c")
        }
    }
}
#[cfg(unix)]
#[test]
fn swapped_link_and_alias() {
    use std::os::unix::fs::symlink;
    let (w, d, mut s) = setup();
    let p = w.path().join("link");
    for name in ["a", "b"] {
        fs::write(w.path().join(name), name).unwrap()
    }
    symlink("a", &p).unwrap();
    let id = s
        .begin(
            owner(),
            Kind::Save,
            &p,
            0,
            Some(Base::read(&w.path().join("a")).unwrap()),
        )
        .unwrap();
    fs::remove_file(&p).unwrap();
    symlink("b", &p).unwrap();
    assert!(matches!(
        s.commit(id, &owner(), Kind::Save),
        Err(Error::Moved)
    ));
    assert_eq!(fs::read(&p).unwrap(), b"b");
    let alias = d.path().join("alias");
    symlink(w.path(), &alias).unwrap();
    let mut watcher = Watcher::default();
    let stream = watcher.subscribe("w", "c", &alias, Options::default());
    ready(&stream);
    fs::write(w.path().join("file"), "hello").unwrap();
    assert!(matches!(receive(&stream),Event::Files(v) if v[0].path==alias.join("file")))
}
#[test]
fn import_collision_and_self() {
    let w = tempdir().unwrap();
    let d = tempdir().unwrap();
    let p = d.path().join("logo.png");
    fs::write(&p, "a").unwrap();
    let items = import(w.path(), w.path(), &[p.clone(), p.clone()], Naming::Copy);
    assert!(matches!(items[1], Import::Imported { renamed: true, .. }));
    assert!(w.path().join("logo copy.png").exists());
    import(w.path(), w.path(), &[p], Naming::Numbered);
    assert!(w.path().join("logo (2).png").exists());
    assert!(matches!(
        import(
            w.path(),
            w.path(),
            &[w.path().join("logo.png")],
            Naming::Copy
        )[0],
        Import::Failed(_)
    ))
}
#[cfg(unix)]
#[test]
fn reject_symlink_tree() {
    let w = tempdir().unwrap();
    let d = tempdir().unwrap();
    let p = d.path().join("pack");
    fs::create_dir(&p).unwrap();
    std::os::unix::fs::symlink("missing", p.join("link")).unwrap();
    assert!(matches!(
        import(w.path(), w.path(), &[p], Naming::Copy)[0],
        Import::SkippedSymlink
    ));
    assert!(!w.path().join("pack").exists())
}
#[test]
fn downloaded_files() {
    for name in ["NUL.txt", "con", "Lpt9.exe", ".. "] {
        assert_eq!(sanitize(name), "download")
    }
    assert_eq!(sanitize("a/b:\n. "), "a_b__");
    let w = tempdir().unwrap();
    let p = w.path().join("file.txt");
    let mut d = Downloads::default();
    let id = d.start(owner(), &p, Policy::Selected).unwrap();
    d.append(id, &owner(), b"chunk").unwrap();
    fs::write(&p, "claim").unwrap();
    assert!(matches!(d.finish(id, &owner()), Err(Error::Conflict)));
    assert_eq!(
        d.save(owner(), &p, Policy::Unique, b"new").unwrap(),
        w.path().join("file (2).txt")
    );
    assert_eq!(fs::read(&p).unwrap(), b"claim");
    d.save(owner(), &p, Policy::Selected, b"replace").unwrap();
    assert_eq!(fs::read(&p).unwrap(), b"replace");
    let id = d.start(owner(), &p, Policy::Selected).unwrap();
    d.expire(Instant::now() + Duration::from_secs(1801));
    assert!(matches!(d.finish(id, &owner()), Err(Error::Unknown)));
    assert_eq!(fs::read_dir(w.path()).unwrap().count(), 2)
}

#[test]
fn upload_never_accepts_replacement_base() {
    let (w, _d, mut s) = setup();
    let other = w.path().join("other");
    fs::write(&other, "old").unwrap();
    assert!(matches!(
        s.begin(
            owner(),
            Kind::Upload,
            Path::new("absent"),
            1,
            Some(Base::read(&other).unwrap())
        ),
        Err(Error::Conflict)
    ));
}
#[test]
fn sweep_respects_live_lease() {
    let (w, d, mut s) = setup();
    let stale = d.path().join("stage-4294967294-old");
    fs::create_dir(&stale).unwrap();
    let id = s
        .begin(owner(), Kind::Upload, Path::new("new"), 1, None)
        .unwrap();
    let _second = Staging::open(w.path(), d.path()).unwrap();
    assert!(!stale.exists());
    s.chunk(id, &owner(), Kind::Upload, 0, b"x").unwrap();
    s.commit(id, &owner(), Kind::Upload).unwrap();
}
#[test]
fn saturated_batches_signal_resync() {
    let d = tempdir().unwrap();
    let stage = tempfile::tempdir_in(d.path()).unwrap();
    let root = tempfile::tempdir_in(d.path()).unwrap();
    for i in 0..33 {
        fs::write(stage.path().join(i.to_string()), b"x").unwrap()
    }
    let mut watcher = Watcher::default();
    let s = watcher.subscribe(
        "one",
        "client",
        root.path(),
        Options {
            batch: 1,
            ..Options::default()
        },
    );
    ready(&s);
    fs::rename(stage.path(), root.path().join("tree")).unwrap();
    assert_eq!(receive(&s), Event::Delivery(Health::Stalled));
    assert_eq!(receive(&s), Event::ResyncRequired);
    assert_eq!(receive(&s), Event::Delivery(Health::Unknown));
}
