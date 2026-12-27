#![deny(unsafe_code)]
use super::*;

#[test]
fn first_jump_and_ack_are_turn_specific() {
    let mut r = router();
    let mut snap = engine().snapshot();
    snap.rows = vec![row("urgent", Asking), row("recent", Failed)];
    let c = Context::default();
    for (i, record) in snap.rows.iter().enumerate() {
        r.route(record, c, false, i as u64);
    }
    let old = r.last_notified().unwrap().clone();
    assert_eq!(old.at_ms, 1);
    assert_eq!(r.drain_deliveries().len(), 2);
    assert_eq!(
        r.take_waiting_target(&snap, None),
        Some(Target::from(&snap.rows[1]))
    );
    assert_eq!(
        r.take_waiting_target(&snap, None),
        Some(Target::from(&snap.rows[0]))
    );
    snap.rows[1].turn_id = Some("new".into());
    r.route(&snap.rows[1], c, false, 2);
    assert!(!r.acknowledge(&old));
    let latest = r.last_notified().unwrap().clone();
    assert_eq!(latest.target.turn_id, Some("new".into()));
    assert!(r.acknowledge(&latest));
    assert!(r.last_notified().is_none());
    assert_eq!(
        r.take_waiting_target(&snap, None),
        Some(Target::from(&snap.rows[0]))
    );
    r.route(&snap.rows[1], c, false, 6000);
    snap.rows[1].turn_id = Some("replacement".into());
    assert_eq!(
        r.take_waiting_target(&snap, None),
        Some(Target::from(&snap.rows[0]))
    );
}

#[test]
fn osc_bounds_both_fields_and_excludes_controls() {
    let input = format!("a;\x1b]9;\x07\x1b\\\n\r\0\u{9c}\u{9d}{}", "🦀".repeat(500));
    for (osc, prefix, separator) in [
        (Osc::Nine, "\x1b]9;", ": "),
        (Osc::SevenSevenSeven, "\x1b]777;notify;", ";"),
    ] {
        let output = osc.format_notification(&input, &input);
        let payload = output
            .strip_prefix(prefix)
            .unwrap()
            .strip_suffix("\x1b\\")
            .unwrap();
        assert!(!payload.chars().any(char::is_control));
        let (title, body) = payload.split_once(separator).unwrap();
        assert!(!title.contains(';') && !body.contains(';'));
        assert_eq!(title.chars().count(), 96);
        assert_eq!(body.chars().count(), 180);
    }
}

#[test]
fn only_local_alerts_win_and_name_the_agent_and_state() {
    let mut r = router();
    r.config.suppress_when_focused = false;
    r.config.language = Language::En;
    let output = r.route(&row("named", Failed), Context::default(), false, 1);
    assert!(output.osc.unwrap().contains("named · failed"));
    let mut silent = row("bot", Review);
    silent.lead.details.last_assistant_message = Some("VIBE_SILENT".into());
    for c in [
        Context {
            local_muted: true,
            ..Default::default()
        },
        Context {
            focused: true,
            on_stage: true,
            ..Default::default()
        },
        Context {
            bot: true,
            ..Default::default()
        },
    ] {
        let out = r.route(&silent, c, false, 6000);
        assert!(out.bell.is_none() && out.osc.is_none());
    }
    assert_eq!(
        r.last_notified().unwrap().target.agent_id,
        AgentId::from("named")
    );
    assert_eq!(r.drain_deliveries().len(), 1);
    r.event(
        &StatusEvent::Removed("named".into()),
        Context::default(),
        false,
        7000,
    );
    assert!(r.last_notified().is_none());
}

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
