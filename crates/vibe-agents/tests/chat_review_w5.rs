#![deny(unsafe_code)]
use base64::{Engine, engine::general_purpose::STANDARD};
use std::{
    fs,
    time::{Duration, SystemTime},
};
use vibe_agents::{
    chat::{attachments::*, markdown::*, media::*, view_bridge::*},
    delivery::{DeliveryMode, Receipt},
    review::{comments::*, notes},
};
fn key() -> Paste {
    Paste {
        caller: "c".into(),
        session: "s".into(),
        id: "p".into(),
    }
}
#[test]
fn portable() {
    assert_eq!(filename("..\\NUL.txt"), "_NUL.txt");
    assert_eq!(filename(" ../. *?\n "), "attachment");
    assert_eq!(filename(&format!("{}.jpg", "я".repeat(101))).len(), 204);
    assert!(!message_ok(&[(MAX, true); 2]));
    assert!(!message_ok(&[(1, true); 21]));
    assert!(!message_ok(&[(MAX + 1, false)]));
}
#[test]
fn reconnect() {
    let tmp = tempfile::tempdir().unwrap();
    let mut store = Store::new(tmp.path()).unwrap();
    let k = key();
    let begin = |s: &mut Store| {
        let Event::Start(id) = s.start(k.clone(), "a", 3, Protocol::Chunk, 0).unwrap() else {
            panic!()
        };
        id
    };
    let a = begin(&mut store);
    let b = begin(&mut store);
    assert!(store.append(&k, a, 0, b"abc", 1).is_err());
    let mut foreign = k.clone();
    foreign.session.push('x');
    assert!(store.append(&foreign, b, 0, b"abc", 1).is_err());
    store.base64(&k, b, 0, "YWJj", 1).unwrap();
    let end = store.commit(&k, b, 2, Some(3)).unwrap();
    assert_eq!(store.start(k, "a", 3, Protocol::Chunk, 3).unwrap(), end);
    let Event::End(path) = end else { panic!() };
    assert_eq!(fs::read(&path).unwrap(), b"abc");
    let now = SystemTime::now() + Duration::from_secs(604900);
    assert!(
        store
            .sweep(now, |_| Err(std::io::ErrorKind::PermissionDenied.into()))
            .is_err()
    );
    assert!(path.exists());
    assert_eq!(store.sweep(now, |_| Ok(true)).unwrap(), 0);
    assert_eq!(store.sweep(now, |_| Ok(false)).unwrap(), 1)
}
#[test]
fn bad_frame_and_timeout() {
    let tmp = tempfile::tempdir().unwrap();
    let mut store = Store::new(tmp.path()).unwrap();
    for (off, bytes, now) in [(0, &b"a"[..], 1), (1, b"ab", 1), (0, b"ab", 60000)] {
        let Event::Start(id) = store.start(key(), "a", 2, Protocol::Stream, 0).unwrap() else {
            panic!()
        };
        assert!(store.append(&key(), id, off, bytes, now).is_err());
        assert_eq!(
            tmp.path().join("attachments").read_dir().unwrap().count(),
            0
        )
    }
}
#[test]
fn scratch_isolation() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(tmp.path(), "../s").unwrap();
    assert_eq!(dir.file_name().unwrap().len(), 32);
    assert_ne!(dir, scratch(tmp.path(), "s").unwrap());
    fs::write(dir.join("a"), b"GIF89a\x01\0\x01\0").unwrap();
    assert!(read_image(tmp.path(), "../s", "a").is_ok());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(dir.join("a"), dir.join("b")).unwrap();
        assert!(read_image(tmp.path(), "../s", "b").is_err())
    }
}
#[test]
fn snapshots() {
    for seam in ["🌱", "\r\n"] {
        let text = format!("{}{seam}abc", "a".repeat(BLOCK - 1));
        let fetch = |o: usize, n: usize| {
            let stop = (o + n).min(text.len());
            Ok(Chunk {
                digest: "a".repeat(64),
                size: text.len(),
                eof: stop == text.len(),
                count: stop - o,
                data: STANDARD.encode(&text.as_bytes()[o..stop]),
            })
        };
        let mut p = Preview::default();
        let a = p.read(0, fetch).unwrap().to_owned();
        assert_eq!(
            p.read(1, |o, n| {
                let mut c = fetch(o, n)?;
                c.digest = "b".repeat(64);
                Ok(c)
            }),
            Err(Error::SnapshotMismatch)
        );
        assert_eq!(a + p.read(1, fetch).unwrap(), text.replace("\r\n", "\n"));
        p.dispose();
        assert_eq!(p.read(0, fetch), Err(Error::Disposed))
    }
    assert_eq!(wrap(&format!("{}\n", "a".repeat(256))).len(), 1);
    assert_eq!(
        Preview::default().read(0, |_, _| Ok(Chunk {
            digest: "0".repeat(64),
            size: 1,
            count: 1,
            data: "AA==".into(),
            eof: true
        })),
        Err(Error::NonText)
    )
}
#[test]
fn headers() {
    assert_eq!(dimensions(b"GIF89a\xff\xff\x01\0"), Err(Error::Oversized));
    assert_eq!(
        dimensions(b"\xff\xd8\xff\xe1\0\x04ab\xff\xc0\0\x08\x08\0\x05\0\x07\0").unwrap(),
        (7, 5)
    );
    assert_eq!(
        dimensions(b"RIFF....WEBPVP8L....\x2f\0\0\0\0").unwrap(),
        (1, 1)
    );
    assert!(scriptless(b"<svg><script/></svg>").is_none());
    assert!(scriptless(b"<svg><path/></svg>").is_some());
    assert_eq!(
        Card {
            name: "a",
            mime: "image/svg+xml",
            size: 2,
            intrinsic: "1x1"
        }
        .rows(false, true)
        .len(),
        3
    )
}
#[test]
fn markup() {
    assert_eq!(
        render("Example:\n\n    :::visual x"),
        "Example:\n\n    :::visual x"
    );
    assert!(!render("1. x\n\n    :::visual x").contains("visual"));
    assert_eq!(render("~~~\n<!--\n~~~"), "~~~\n<!--\n~~~");
    assert!(!render(&"<!--".repeat(80)).contains('<'));
    assert!(render("<div class=\"a\" />").starts_with("&lt;"));
    assert_eq!(
        render("[![label](<file:///x y>)](/home/file) `[](/home)`"),
        "label `[](/home)`"
    );
    assert_eq!(render("<file:///home/a%20b>"), "a b");
    assert!(inline_math("$5 mol x^2$").is_none());
    assert!(inline_math("$5 \\text{a {b {c}} mol}$").is_some());
    assert!(inline_math("($region).catalog.$parcel.tsx").is_none())
}
#[test]
fn bridge() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("panes");
    let mut reg = Registry::default();
    let mut pane = Pane {
        session: "x".into(),
        chord: None,
        config: None,
        revision: 0,
        subagent: None,
    };
    assert_eq!(
        reg.register("a".into(), pane.clone(), |_, _| true),
        Err(Refusal::Unbound)
    );
    pane.chord = Some("next".into());
    reg.register("a".into(), pane, |_, _| true).unwrap();
    reg.observe("a", "x", 1, Some("sub".into())).unwrap();
    assert_eq!(reg.observe("a", "x", 1, None), Err(Refusal::Stale));
    reg.save(&path).unwrap();
    assert!(
        Registry::restore(&path, |_, _| false)
            .unwrap()
            .get("a")
            .is_none()
    );
    assert!(plan(tmp.path(), false, true, true).is_none());
    let mut m = Mode::Structured;
    assert!(!m.toggle(true, || false));
    assert!(m.toggle(true, || true));
    assert_eq!(m, Mode::Terminal)
}
fn list() -> List {
    parse("w",br#"[{"id":"a","worktreeId":"w","filePath":"dir/a","lineNumber":3,"startLine":2,"body":"note","createdAt":10,"side":"modified"}]"#).unwrap()
}
fn menu() -> notes::Menu {
    notes::Menu {
        host: "h".into(),
        owner: "w".into(),
        scope: notes::Scope::File("dir/a".into()),
    }
}
#[test]
fn settlement() {
    let mut data = list();
    let mut h = notes::Holds::default();
    let batch = h.menu(&data, &menu()).unwrap();
    let req = batch.composer("1".into(), None).unwrap();
    assert_eq!(req.mode, DeliveryMode::Insert);
    assert!(req.text.contains("dir/a:2-3"));
    assert!(h.begin(&data, batch.clone(), "1", req.mode));
    assert!(!h.begin(&data, batch, "2", req.mode));
    assert!(h.menu(&data, &menu()).unwrap().is_empty());
    data.get_mut("a").unwrap().edit("new".into(), 11.);
    assert_eq!(h.menu(&data, &menu()).unwrap().len(), 1);
    let mut receipt = Receipt {
        request_id: "1".into(),
        input_accepted: true,
        ..Default::default()
    };
    h.settle(&mut data, &receipt, false, 12., |_| true);
    assert_eq!(data["a"].body, "new");
    assert!(h.begin(&data, h.menu(&data, &menu()).unwrap(), "2", req.mode));
    receipt.request_id = "2".into();
    let result = h.settle(&mut data, &receipt, false, 12., |_| false);
    assert!(result.warning(true).is_some());
    assert!(h.menu(&data, &menu()).is_none());
    let notes::Settlement::RetryRemove(s) = result else {
        panic!()
    };
    s.clear(&mut data);
    assert!(data.is_empty())
}
#[test]
fn concurrent_saves() {
    let base = list();
    let mut host = base.clone();
    host.get_mut("a").unwrap().edit("peer".into(), 11.);
    let mut failed = base.clone();
    failed.get_mut("a").unwrap().edit("mine".into(), 11.);
    assert_eq!(merge(&base, &base, &host, Some(&failed)), host);
    assert_eq!(rollback(&base, &failed, &failed), base);
    assert_eq!(rollback(&base, &failed, &host), host);
    let mut invalid = base["a"].clone();
    invalid.start_line = Some(4);
    assert!(!invalid.valid());
    assert_eq!(remap(3, &[1, 2, 3, 3], &[1, 9, 2, 3, 3]), 4);
    assert_eq!(remap(2, &[1, 2, 2], &[1, 4, 2]), 2)
}
#[test]
fn drafts() {
    let c = list()["a"].clone();
    let mut d = Drafts::default();
    d.open(c.clone());
    let old = d.submit().unwrap();
    d.open(c.clone());
    let new = d.submit().unwrap();
    d.complete(new, true);
    d.complete(old, false);
    d.open(c);
    assert!(d.active.is_some());
    let n = d.submit().unwrap();
    d.close();
    d.complete(n, false);
    assert!(d.active.is_none())
}

#[test]
fn mixed_math_and_svg_prolog() {
    assert_eq!(
        math_nodes("It costs $5 ($x$ units) and routes/$slug.tsx with $x/y$.").collect::<Vec<_>>(),
        ["x", "x/y"]
    );
    use vibe_agents::chat::svg::intrinsic;
    assert_eq!(intrinsic(br#"<?xml version="1.0"?><!DOCTYPE svg [<!-- <svg/> -->]><svg:svg width="640" viewBox="0 0 4 3"/>"#),Some((640.,480.)));
    assert_eq!(intrinsic(b"<!-- <svg>"), None);
}

#[test]
fn unconfirmed_insert_does_not_clear() {
    let mut data = list();
    let mut holds = notes::Holds::default();
    let batch = holds.menu(&data, &menu()).unwrap();
    assert!(holds.begin(&data, batch, "c", DeliveryMode::Insert));
    let r = Receipt {
        request_id: "c".into(),
        paste_at: Some(1),
        input_accepted: true,
        render: Some(vibe_agents::delivery::Render::Cap),
        ..Default::default()
    };
    holds.settle(&mut data, &r, false, 2., |_| panic!());
    assert_eq!(holds.menu(&data, &menu()).unwrap().len(), 1);
}
#[test]
fn image_identity() {
    use vibe_agents::chat::images::Prompt;
    let mut p = Prompt::default();
    p.text("Compare");
    assert!(p.image("img-a"));
    assert!(p.image("img-b"));
    p.text("please");
    p.remove("img-a");
    assert_eq!(
        p.render(true),
        "Compare ![image 1](attachment:img-b) please"
    );
}
