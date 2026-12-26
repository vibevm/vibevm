#![deny(unsafe_code)]
use Caller::{Agent, Owner};
use vibe_agents::{automations::*, bots::*};
const RULE: &str =
    "+++\nname='review'\nagent='claude'\non=['ci.finished']\nenabled=true\n+++\nReview";
#[test]
fn exact_rules() {
    let r = Rule::parse(RULE).unwrap();
    assert!(r.trust(Agent).is_err());
    let hash = r.trust(Owner).unwrap();
    assert!(r.trusted(&hash));
    assert!(
        !Rule::parse(&RULE.replace('\n', "\r\n"))
            .unwrap()
            .trusted(&hash)
    );
    assert!(Rule::parse(&RULE.replace("ci.finished", "deployment.finished")).is_err());
    assert_eq!(r.origin(true), "авто · review");
}
#[test]
fn calendar() {
    for bad in [
        "*/75 * * * *",
        "0 9 30 2 *",
        "RRULE:FREQ=DAILY;BYHOUR=9;BYMINUTE=0",
        "FREQ=DAILY;BYHOUR=9;BYMINUTE=0;COUNT=5",
        "FREQ=WEEKLY;BYDAY=MO,;BYHOUR=1;BYMINUTE=0",
    ] {
        assert!(Schedule::parse(bad, "UTC").is_err(), "{bad}")
    }
    assert!(Schedule::parse("0 * * * *", "Unknown/Zone").is_err());
    assert!(Schedule::parse("0 0 * JAN THU", "UTC").unwrap().matches(0));
    assert!(
        Schedule::parse("FREQ=WEEKLY;BYDAY=TH;BYHOUR=0;BYMINUTE=0", "UTC")
            .unwrap()
            .matches(0)
    );
    assert_eq!(
        Schedule::parse("0 0 29 FEB *", "UTC").unwrap().next(0),
        Some(68169600)
    );
}
#[test]
#[cfg(unix)]
fn dst() {
    let at = |s| Schedule::parse(s, "America/New_York").unwrap();
    assert!(at("30 2 * * *").matches(1772955000));
    let fixed = at("30 1 * * *");
    assert!(fixed.matches(1793511000));
    assert!(!fixed.matches(1793514600));
    assert!(at("30 * * * *").matches(1793514600));
}
#[test]
fn grace_and_paused_misses() {
    let s = Schedule::parse("* * * * *", "UTC").unwrap();
    let mut clock = Clock::default();
    assert_eq!(clock.tick(&s, "x", 300, false, 1), None);
    assert_eq!(clock.tick(&s, "x", 301, true, 1), Some(300));
    assert_eq!(clock.missed, 4);
    assert_eq!(clock.latest, Some(240));
    clock.pause(Owner, true).unwrap();
    assert_eq!(clock.tick(&s, "x", 420, true, 1), None);
    assert_eq!(clock.missed, 6);
    clock.pause(Owner, false).unwrap();
    assert_eq!(clock.tick(&s, "x", 421, true, 1), None);
    assert_eq!(clock.tick(&s, "x", 480, true, 1), Some(480));
}
#[test]
fn signed_and_fresh() {
    let headers = [
        ("X-Vibe-Timestamp", "100"),
        (
            "X-Vibe-Signature-256",
            "sha256=ff2497436aaf3814e3c7faedd605be77574c40a337b56f5793c00490c0ea89c9",
        ),
    ];
    let mut hook = Webhook::default();
    for (data, now) in [(b"abd", 100), (b"abc", 401)] {
        assert!(hook.verify(b"test", &headers, data, now, 1).is_err())
    }
    hook.verify(b"test", &headers, b"abc", 100, 1).unwrap();
    assert!(hook.verify(b"test", &headers, b"abc", 101, 1).is_err())
}
#[test]
fn fold() {
    let r = Rule::parse(RULE).unwrap();
    let mut e = Events::default();
    for _ in 0..2 {
        e.record(&r, "ci.finished", "pr1", "token=123", true)
            .unwrap()
    }
    assert!(e.drain(false).is_empty());
    let data = e.drain(true);
    let (msg, n) = data.values().next().unwrap();
    assert_eq!(*n, 2);
    assert!(!msg.contains("123"));
}
#[test]
fn wait_delivery() {
    let pr = "owner/project#45";
    assert!(Wait::watch_pr(Agent, "a", pr, "owner/project#46", 0, None, None).is_err());
    let mut w = Wait::watch_pr(Agent, "a", pr, pr, 0, None, Some("1h30m")).unwrap();
    assert!(w.cancel(Agent, "b").is_err());
    assert_eq!(
        w.poll(0, Some((pr, "ci.passed")), Recipient::Sleeping),
        Delivery::Hold
    );
    assert_eq!(
        w.poll(6000, None, Recipient::Ready),
        Delivery::Event("ci.passed".into())
    );
    w.finish(false);
    assert_eq!(w.poll(6001, None, Recipient::Ready), Delivery::Done);
    let mut w = Wait::create(Owner, "", "", "", pr, 0, true, None).unwrap();
    assert!(matches!(
        w.poll(604800, None, Recipient::Sleeping),
        Delivery::Expired(_)
    ));
}
#[test]
fn lane() {
    let mut lane = Lane::default();
    let rule = Rule::parse(RULE).unwrap();
    let trust = rule.trust(Owner).unwrap();
    assert!(lane.enqueue(Agent, Cause::Manual).is_err());
    let (_, gate) = lane.enqueue(Owner, Cause::Scheduled).unwrap();
    assert!(lane.enqueue(Owner, Cause::Scheduled).is_err());
    assert!(gate.withdraw());
    assert!(
        lane.dispatch(&rule, &trust, true, |_, _| Ok(()), |_, _, _, _| panic!())
            .is_err()
    );
    lane.enqueue(Owner, Cause::Manual).unwrap();
    assert_eq!(
        lane.dispatch(
            &rule,
            &trust,
            true,
            |_, _| Ok(()),
            |_, _, _, g| {
                g.accept()?;
                Err("lookup timed out")
            }
        ),
        Ok(2)
    );
}
#[test]
fn bot_definition() {
    let dir = tempfile::tempdir().unwrap();
    let text = "+++\nname='helper'\nagent='claude'\n+++\nTest";
    let save = |c| Bot::save(dir.path(), c, text, true, false, |_| true);
    assert!(save(Agent).is_err());
    let receipt = save(Owner).unwrap();
    assert!(save(Owner).is_err());
    let b = Bot::parse(text, false).unwrap();
    assert_eq!(b.instructions(&receipt), Ok("Test"));
    assert!(
        Bot::parse(&text.replace("Test", "Changed"), false)
            .unwrap()
            .instructions(&receipt)
            .is_err()
    );
    assert!(b.delete(dir.path(), Owner, true, true).is_err());
    b.delete(dir.path(), Owner, true, false).unwrap();
}
#[test]
fn memory_isolation() {
    let dir = tempfile::tempdir().unwrap();
    let m = Memory::open(dir.path(), "a").unwrap();
    assert!(m.remember(Agent, "b", 10, "fact").is_err());
    assert!(m.edit(Agent, "a", Some("../x"), 10, "fact").is_err());
    m.remember(Agent, "a", 10, "token=hidden").unwrap();
    let row = m.history(Owner, 11).unwrap().remove(0);
    assert!(!row.undoable);
    assert!(!row.added[0].contains("hidden"));
    assert!(m.undo(Owner, 12, row.id).is_err());
    m.edit(Owner, "", None, 13, &"fact\n".repeat(202)).unwrap();
    assert!(
        m.load(Agent, "a", None)
            .unwrap()
            .contains("2 lines omitted")
    );
    assert!(m.history(Owner, 90 * 86400 + 14).unwrap().is_empty());
    assert!(m.delete_memory(Owner, false).is_err());
    m.delete_memory(Owner, true).unwrap();
}
#[test]
fn undo_conflict() {
    let dir = tempfile::tempdir().unwrap();
    let m = Memory::open(dir.path(), "a").unwrap();
    for (i, line) in ["first", "second", "third"].iter().enumerate() {
        m.edit(Owner, "", None, i as i64, line).unwrap()
    }
    assert!(m.undo(Owner, 5, 2).is_err());
    assert!(m.undo(Agent, 5, 3).is_err());
    m.undo(Owner, 5, 3).unwrap();
    assert_eq!(m.load(Owner, "", None).unwrap(), "second");
    m.forget(Agent, "a", 6, "second").unwrap();
    assert_eq!(m.load(Owner, "", None).unwrap(), "");
}
#[test]
fn chat() {
    let mut h = Home::default();
    h.sleep(Owner).unwrap();
    h.receive("check status".into());
    assert!(!h.sleeping);
    h.thread.draft = "hi".into();
    h.send("13:00").unwrap();
    h.reply("13:01", "hello".into());
    assert!(h.reset(Agent, true).is_err());
    h.reset(Owner, true).unwrap();
    assert_eq!(h.archived[0].messages.len(), 2);
    assert_eq!(h.mail.len(), 1);
}

#[test]
fn host_folds_after_sleep_and_fences_text() {
    let mut host = Host::default();
    let text = RULE.replace(
        "enabled=true",
        "enabled=true\nschedule=\"* * * * *\"\ntimezone=\"UTC\"",
    );
    let receipt = Rule::parse(&text).unwrap().trust(Owner).unwrap();
    host.install(Owner, &text, &receipt, 0).unwrap();
    host.tick(300, false);
    assert!(host.inbox().is_empty());
    host.tick(300, true);
    assert_eq!(host.inbox()[0].count, 4);
    assert!(
        host.dispatch(
            "review",
            RULE,
            true,
            |_, _| Ok(()),
            |_, _, _, _, _| panic!()
        )
        .is_err()
    );
    host.dispatch(
        "review",
        &text,
        true,
        |_, _| Ok(()),
        |_, _, _, g, _| g.accept(),
    )
    .unwrap();
    host.acknowledge(Owner, "review").unwrap();
    assert!(host.inbox().is_empty());
}
