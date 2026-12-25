#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A05-attention#marks");
use super::*;
#[test]
fn headless_cutoffs_and_clear() {
    let (mut s, id) = store();
    assert!(!s.mark_read(&id, true, 9, 100, 0));
    assert!(s.mark_read(&id, true, 200, 100, 0));
    assert_eq!(s.get(&id).unwrap().read_at_ms, Some(100));
    assert!(!s.mark_read(&id, false, 100, 101, 0));
    assert!(!s.mark_read(&id, false, 99, 102, 1));
    assert!(s.mark_read(&id, false, 100, 103, 1));
    assert!(s.get(&id).unwrap().manual_unread);
    assert!(s.clear_item(&id, 104));
    assert_eq!(s.visible(104).count(), 0);
    assert!(!s.insert(item("1")));
    assert_eq!(s.visible(105).count(), 0);
    let revision = s.get(&id).unwrap().revision;
    assert!(s.undo_clear(&id));
    assert_eq!(s.visible(106).count(), 1);
    let restored = s.get(&id).unwrap();
    assert_eq!(restored.cleared_at_ms, None);
    assert_eq!(restored.revision, revision + 1);
    assert!(!s.undo_clear(&id));
}
#[test]
fn snooze_visible_batch() {
    let (mut s, id) = store();
    s.insert(item("2"));
    s.insert(item("3"));
    s.snooze_item(&id, DEFAULT_SNOOZE_MS, 20);
    let ids = [id.clone(), EventId("2".into())];
    assert_eq!(s.mark_all_visible_read(&ids, 900019), 1);
    assert_eq!(s.visible(900019).count(), 2);
    assert_eq!(s.visible(900020).count(), 3);
    assert_eq!(
        BadgeSummary::compute(&StatusSnapshot::default(), &s, None, 900020).unread_inbox_count,
        2
    );
    assert!(s.toggle_read(&id, 900020));
    assert!(s.get(&id).unwrap().read);
}
#[test]
fn monotone_and_fenced() {
    for times in [[400, 9999], [9999, 400]] {
        let (mut s, id) = store();
        let mut p = item("1").patch();
        p.revision = 1;
        for time in times {
            p.read_at_ms = Some(time);
            s.apply_patch(&p, 1000);
        }
        assert_eq!(s.get(&id).unwrap().read_at_ms, Some(1000));
        assert!(!s.apply_patch(&p, 1000));
        p.read_at_ms = None;
        p.manual_unread = true;
        assert!(!s.apply_patch(&p, 1000));
        assert!(s.clear_item(&id, 1100));
        assert!(!s.apply_patch(&p, 1200));
        p.revision = 3;
        assert!(s.apply_patch(&p, 1200));
        assert!(s.get(&id).unwrap().cleared && s.get(&id).unwrap().read);
        p.base_revision = 3;
        p.revision = 4;
        p.host_id = "wrong".into();
        assert!(!s.apply_patch(&p, 1200));
        p.host_id = "h".into();
        assert!(s.apply_patch(&p, 1200));
        assert!(s.get(&id).unwrap().manual_unread);
        assert!(!s.apply_patch(&p, 1200));
    }
}
#[test]
fn incremental_reset_and_prune() {
    let (mut s, id) = store();
    let start = s.snapshot(None);
    assert!(start.reset);
    s.toggle_read(&id, 100);
    s.insert(item("2"));
    let next = s.snapshot(Some((&start.epoch, start.revision)));
    assert!(!next.reset && next.items.len() == 2);
    assert!(s.snapshot(Some((&next.epoch, next.revision))).unchanged);
    assert!(s.snapshot(Some(("old", next.revision))).reset);
    for n in 0..499 {
        let mut i = item(&format!("closed-{n}"));
        i.created_ms = 100 + n;
        i.agent_id = "gone".into();
        s.insert(i);
    }
    let before = s.snapshot(None);
    s.prune(
        &BTreeSet::from(["a".into()]),
        &BTreeSet::from([EventId("closed-1".into())]),
    );
    assert_eq!(s.snapshot(None).items.len(), 450);
    let delta = s.snapshot(Some((&before.epoch, before.revision)));
    assert_eq!(delta.items.len(), 51);
    assert_eq!(delta.items[&EventId("closed-0".into())], None);
    assert!(s.get(&id).is_some() && s.get(&EventId("closed-1".into())).is_some());
}
#[test]
fn independent_retry_and_batching() {
    let (mut s, id) = store();
    let mut q = DirectSync::new("h".into());
    s.clear_item(&id, 30);
    let old = s.get(&id).unwrap().patch();
    q.enqueue(old.clone(), 30);
    assert!(q.take_batch(129).is_empty());
    assert_eq!(q.take_batch(130), vec![old.clone()]);
    let mut restored = old.clone();
    restored.base_revision = old.revision;
    restored.revision += 1;
    restored.cleared_at_ms = None;
    assert!(s.apply_patch(&restored, 135));
    s.clear_item(&id, 140);
    q.enqueue(s.get(&id).unwrap().patch(), 140);
    assert!(!q.receive(&mut s, &old, 141));
    q.complete(false, 150);
    assert!(!q.receive(&mut s, &old, 151));
    assert!(q.take_batch(2149).is_empty());
    let retry = q.take_batch(2150);
    assert_eq!(retry[0].cleared_at_ms, Some(140));
    let (mut remote, _) = store();
    assert!(remote.apply_patch(&retry[0], 2150));
    q.complete(true, 2151);
    for n in 0..1501 {
        let mut p = old.clone();
        p.event_id = EventId(n.to_string());
        q.enqueue(p, 3000)
    }
    assert_eq!(q.take_batch(3100).len(), 1500);
    q.complete(true, 3101);
    assert_eq!(q.take_batch(3101).len(), 1);
    for n in (0..1000).step_by(200) {
        q.changed(n)
    }
    assert!(!q.take_refresh(999));
    assert!(q.take_refresh(1000));
    q.read_result(false, 1000);
    assert!(q.take_refresh(2000));
    q.read_result(false, 2000);
    assert!(!q.take_refresh(5999));
    assert!(q.take_refresh(6000));
}
#[test]
fn durable_before_effects() {
    let tmp = tempfile::TempDir::new().unwrap();
    let path = tmp.path().join("marks.json");
    let (mut s, id) = store();
    let mut rt = router();
    let event = StatusEvent::Upsert(Box::new(row("a", Failed)));
    let key = EventId("failure".into());
    let c = Context {
        muted: true,
        ..Default::default()
    };
    assert!(
        s.record_event(
            &mut rt,
            &event,
            key.clone(),
            c,
            20,
            &tmp.path().join("absent/marks")
        )
        .is_err()
    );
    assert!(s.get(&key).is_none());
    let d = s
        .record_event(&mut rt, &event, key.clone(), c, 21, &path)
        .unwrap();
    assert!(d.unread && d.phone.is_none());
    let mut reopened = ActivityMarksStore::load(&path).unwrap();
    assert_eq!(reopened.get(&key), s.get(&key));
    reopened.clear_item(&id, 22);
    reopened.save(&path).unwrap();
    let loaded = ActivityMarksStore::load(&path).unwrap();
    assert!(loaded.get(&id).unwrap().cleared);
    assert_ne!(loaded.snapshot(None).epoch, s.snapshot(None).epoch);
    assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 1);
}
#[test]
fn turn_completion_retires_asking_and_keeps_event_summaries() {
    let tmp = tempfile::TempDir::new().unwrap();
    let path = tmp.path().join("marks.json");
    let mut s = ActivityMarksStore::default();
    let mut rt = router();
    let c = Context {
        muted: true,
        ..Default::default()
    };
    let mut ask = row("a", Asking);
    ask.ask_kind = Some(AskKind::Permission);
    ask.lead.details.interactive_prompt =
        Some(r#"{"approval":{"tool":"Read","summary":"src/main.rs"}}"#.into());
    s.record_event(
        &mut rt,
        &StatusEvent::Upsert(Box::new(ask)),
        EventId("ask-1".into()),
        c,
        10,
        &path,
    )
    .unwrap();
    let visible: Vec<_> = s.visible(10).collect();
    assert_eq!(visible.len(), 1);
    assert_eq!(
        visible[0].summary.as_deref(),
        Some(r#"{"approval":{"tool":"Read","summary":"src/main.rs"}}"#)
    );
    let mut done = row("a", Review);
    done.lead.details.last_assistant_message = Some("Checks passed".into());
    s.record_event(
        &mut rt,
        &StatusEvent::Upsert(Box::new(done)),
        EventId("done-1".into()),
        c,
        20,
        &path,
    )
    .unwrap();
    assert!(s.get(&EventId("ask-1".into())).unwrap().cleared);
    let visible: Vec<_> = s.visible(20).collect();
    assert_eq!(visible.len(), 1);
    assert_eq!(visible[0].event_id, EventId("done-1".into()));
    assert_eq!(visible[0].summary.as_deref(), Some("Checks passed"));
}
