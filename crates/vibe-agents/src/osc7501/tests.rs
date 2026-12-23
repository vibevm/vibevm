#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A02-osc7501-and-rules#wire"
);
use super::*;
fn report(s: &str) -> Report {
    let Frame::Report(r) = parse(s).unwrap() else {
        panic!()
    };
    r
}
#[test]
fn arbitrary_chunks_and_replay() {
    let bytes=b"abc\x1b]7501; ? \x1b\\\x1b]7501;?:states=idle,working,done,blocked,error:kinds=permission,question,auth\x07\x1b]7501;state=working\x07\x1b]133;A\x07\x1bc";
    let expected = vec![
        Frame::Query,
        Frame::Capabilities,
        parse("state=working").unwrap(),
        Frame::Prompt,
        Frame::Reset,
    ];
    for n in 0..=bytes.len() {
        let mut s = Scanner::default();
        let mut frames = s.feed(&bytes[..n], false);
        frames.extend(s.feed(&bytes[n..], false));
        assert_eq!(frames, expected);
        assert!(s.feed(bytes, true).is_empty())
    }
    let mut s = Scanner::default();
    assert_eq!(
        bytes
            .chunks(1)
            .flat_map(|x| s.feed(x, false))
            .collect::<Vec<_>>(),
        expected
    )
}
#[test]
fn resync() {
    let mut bytes=b"\x1b]7501;state=done\x18\x07\x1b]7501;state=done\x1a\x07\x1b]7501;state=done:\xff\x07\x1b]7501;state=done:".to_vec();
    bytes.extend([b'a'; 4097]);
    bytes.extend(b"\x07\x1b]7501;bad\x1b]7501;state=idle\x07");
    let mut s = Scanner::default();
    assert_eq!(s.feed(&bytes, false), [parse("state=idle").unwrap()]);
    for i in 0..=255 {
        let mut b = vec![i; 8];
        b.extend(b"\x1b]7501;state=done\x07");
        assert_eq!(s.feed(&b, false).last(), parse("state=done").as_ref())
    }
}
#[test]
fn wire_vectors() {
    let r = report(
        "state=blocked:kind=permission:app=terraform:msg=QXBwbHkgMyB0byBhZGQsIDEgdG8gY2hhbmdlLCAwIHRvIGRlc3Ryb3k/",
    );
    assert_eq!(r.msg.unwrap(), "Apply 3 to add, 1 to change, 0 to destroy?");
    let r = report("state=working:kind=permission:progress=0050:junk:app=a:app=b");
    assert_eq!(r.app.as_deref(), Some("b"));
    assert_eq!(r.progress, Some(50));
    assert!(r.kind.is_none());
    assert_eq!(report("state=done:progress=50").progress, None);
    assert_eq!(report("state=working:progress=101").progress, None);
    assert_eq!(report("state=idle:msg=YQ").msg.as_deref(), Some("a"));
    assert_eq!(
        report("state=done:app=constructor")
            .lead()
            .details
            .agent_type
            .as_deref(),
        Some("constructor")
    )
}
#[test]
fn rejects_bad_occurrences() {
    for bad in [
        "msg=***",
        "title=/w==",
        "msg=dHdvCmxpbmVz",
        "id=a/a/a/a/a/a/a/a/a",
        "id=a//b",
        "abcdefghijklmnopq=x",
        "state=oops",
        "msg=fw==",
        "msg=woA=",
    ] {
        assert!(
            parse(&format!("state=done:{bad}:msg=b2s=")).is_none(),
            "{bad}"
        )
    }
    for (field, n) in [("msg", 2048), ("title", 192)] {
        for size in [n, n + 1] {
            let v = STANDARD.encode(vec![b'x'; size]);
            assert_eq!(
                parse(&format!("state=done:{field}={v}:{field}=YQ==")).is_some(),
                size == n
            )
        }
    }
    let max = format!("state=idle:x={}", "é".repeat(2037));
    assert!(parse(&max).is_some());
    assert!(parse(&(max + "a")).is_none());
    assert!(parse(&format!("state=idle:app={}:app=a", "b".repeat(33))).is_none())
}
#[test]
fn display_bounds() {
    for limit in [400, 800] {
        let a = "a".repeat(limit - 2);
        assert_eq!(display_text(&format!("{a}🔥tail"), limit), format!("{a}…"))
    }
    assert_eq!(display_text("\u{200b}a\u{202e}b\u{feff}", 8), "ab")
}
fn engine() -> StatusEngine {
    let mut e = StatusEngine::default();
    e.register(
        PaneOwner {
            id: "p".into(),
            workspace: WorkspaceRef {
                host: "local".into(),
                worktree_id: "x".into(),
            },
            pid: None,
            session_id: None,
            provider: None,
            launch_token: "t".into(),
            structured: false,
            local: true,
        },
        0,
    );
    e
}
fn apply(r: &mut Records, e: &mut StatusEngine, x: &str, t: u64) {
    r.apply(parse(x).unwrap(), t, e, &"p".into(), "t")
}
#[test]
fn hold_expires() {
    let mut r = Records::default();
    let mut e = engine();
    for x in [
        "state=working:app=pi",
        "state=working:id=subagents/run1:app=pi-subagents",
        "state=done:app=pi",
    ] {
        apply(&mut r, &mut e, x, 1)
    }
    let row = e.get(&"p".into()).unwrap();
    assert_eq!(row.base_state, BaseState::Working);
    assert_eq!(row.lead.state, BaseState::Done);
    assert_eq!(row.lead.details.children.len(), 1);
    r.tick(1800001, &mut e, &"p".into(), "t");
    let row = e.get(&"p".into()).unwrap();
    assert!(row.child_hold_lapsed);
    assert_eq!(row.base_state, BaseState::Done)
}
#[test]
fn inheritance_clear_and_limit() {
    let mut r = Records::default();
    let mut e = engine();
    for x in [
        "state=working:app=pi",
        "state=working:id=a:app=name",
        "state=working:id=a/b",
        "state=working:id=ab",
    ] {
        apply(&mut r, &mut e, x, 1)
    }
    assert_eq!(r.get(Some("a/b")).unwrap().app.as_deref(), Some("name"));
    apply(&mut r, &mut e, "state=clear:id=a", 2);
    assert_eq!(r.len(), 2);
    r.apply(Frame::Prompt, 3, &mut e, &"p".into(), "t");
    assert!(r.is_empty());
    for i in 0..257 {
        apply(&mut r, &mut e, &format!("state=done:id={i}"), 4)
    }
    assert_eq!(r.len(), 256);
    assert!(r.get(Some("0")).is_none());
    r.apply(Frame::Reset, 5, &mut e, &"p".into(), "t");
    assert!(r.is_empty())
}
#[test]
fn hybrid() {
    let mut r = Records::default();
    let mut e = engine();
    apply(
        &mut r,
        &mut e,
        "state=working:app=claude-code:progress=42",
        1,
    );
    let mut row = e.get(&"p".into()).unwrap().clone();
    assert_eq!(row.lead.details.agent_type.as_deref(), Some("claude"));
    assert_eq!(row.presentation(1).progress, Some(42));
    row.base_state = BaseState::Done;
    let p = row.program_status.as_mut().unwrap();
    p.kind = Some(ProgramKind::Auth);
    p.state = ProgramState::Blocked;
    p.message = Some("Session expired".into());
    assert_eq!(
        row.presentation(2).banner.as_deref(),
        Some("Sign-in required: Session expired")
    );
    assert!(row.presentation(2).progress.is_none());
    assert!(row.presentation(1800001).banner.is_none())
}
