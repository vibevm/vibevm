#![deny(unsafe_code)]
use super::*;

#[test]
fn independent_flags_and_legacy_events() {
    for key in ["asking", "review", "failed", "shell-bell"] {
        for enabled in [false, true] {
            let mut r = router();
            let flags = format!("[attention.notify]\n{key}={enabled}");
            r.apply_preferences(&toml::from_str(&flags).unwrap());
            let c = Context::default();
            for (event, state) in [("asking", Asking), ("review", Review), ("failed", Failed)] {
                r.route(&row(event, state), c, false, 1);
                assert_eq!(!r.drain_deliveries().is_empty(), key != event || enabled);
            }
            let id = "shell".into();
            assert!(r.terminal_bell(&id, c, 0));
            assert_eq!(
                r.poll_bell(&id, "shell", c, false, false, 250).is_some(),
                key == "shell-bell" && enabled
            );
        }
    }
    let mut r = router();
    r.apply_preferences(&toml::from_str("attention.notify=['failed']").unwrap());
    for state in [Asking, Review, Failed] {
        r.route(&row("a", state), Context::default(), false, 0);
    }
    let batch = r.drain_deliveries();
    assert_eq!(batch.len(), 1);
    assert_eq!(batch[0].notification.attention_state, Failed);
}

#[test]
fn persisted_ticks_survive_discarded_returns_and_drain_once() {
    let dir = tempfile::tempdir().unwrap();
    let mut marks = ActivityMarksStore::default();
    let mut r = router();
    for (name, now) in [("z", 10), ("z", 11), ("a", 12)] {
        marks
            .record_event(
                &mut r,
                &StatusEvent::Upsert(Box::new(row(name, Asking))),
                EventId(name.into()),
                Context::default(),
                now,
                &dir.path().join("marks.json"),
            )
            .unwrap();
    }
    let batch = r.drain_deliveries();
    assert_eq!(batch.iter().map(|d| d.at_ms).collect::<Vec<_>>(), [10, 12]);
    assert_eq!(batch[0].notification.target.agent_id, AgentId::from("z"));
    assert_eq!(batch[1].notification.target.agent_id, AgentId::from("a"));
    assert!(r.drain_deliveries().is_empty());
}

#[test]
fn overflow_retains_newest_and_clock_reversal_releases_cooldown() {
    let mut r = router();
    for i in 0..=DELIVERY_CAPACITY {
        r.route(
            &row("a", Asking),
            Context::default(),
            false,
            (DELIVERY_CAPACITY - i) as u64 * 5000,
        );
    }
    let batch = r.drain_deliveries();
    assert_eq!(batch.len(), DELIVERY_CAPACITY);
    assert_eq!(batch[0].at_ms, (DELIVERY_CAPACITY - 1) as u64 * 5000);
    assert_eq!(batch.last().unwrap().at_ms, 0);
}
