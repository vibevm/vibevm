#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A05-attention#routing");
use super::*;
use crate::*;
use AttentionState::*;
use std::collections::{BTreeMap, BTreeSet};
fn engine() -> StatusEngine {
    let mut e = StatusEngine::default();
    assert!(e.register(
        PaneOwner {
            id: "a".into(),
            workspace: WorkspaceRef {
                host: "h".into(),
                worktree_id: "w".into()
            },
            provider: Some(Tier1Agent::Pi),
            pid: None,
            session_id: Some("session".into()),
            launch_token: "private".into(),
            structured: true,
            local: true
        },
        0
    ));
    e
}
fn row(id: &str, state: AttentionState) -> AgentStatusRecord {
    let mut r = engine().snapshot().rows.remove(0);
    r.owner.id = id.into();
    r.turn_id = Some("t".into());
    r.attention_state = state;
    r
}
fn item(name: &str) -> ActivityItem {
    ActivityItem::new(EventId(name.into()), &row("a", Asking), 10)
}
fn store() -> (ActivityMarksStore, EventId) {
    let mut s = ActivityMarksStore::default();
    s.insert(item("1"));
    (s, EventId("1".into()))
}
fn router() -> Router {
    let mut r = Router::default();
    r.config = DeliveryConfig {
        language: Language::Ru,
        bell: true,
        title: true,
        osc: Some(Osc::Nine),
        suppress_when_focused: true,
    };
    r
}
#[test]
fn priority_and_canonical_approval() {
    let mut c = Context {
        filtered: true,
        coordinator_only: true,
        below_home: true,
        no_live_or_fresh_evidence: true,
        surface: Surface::Unknown,
        ..Default::default()
    };
    assert_eq!(c.gate(), Err(Rejection::Filtered));
    c.filtered = false;
    assert_eq!(c.gate(), Err(Rejection::CoordinatorOnly));
    c.coordinator_only = false;
    assert_eq!(c.gate(), Err(Rejection::BelowHome));
    c.below_home = false;
    assert_eq!(c.gate(), Err(Rejection::NotLive));
    c.no_live_or_fresh_evidence = false;
    assert_eq!(c.gate(), Err(Rejection::Unknown));
    c.surface = Surface::Superseded;
    assert_eq!(c.gate(), Err(Rejection::Superseded));
    c.surface = Surface::Current;
    let mut r = row("a", Asking);
    r.ask_kind = Some(AskKind::Permission);
    r.lead.details.prompt = Some("approve?".into());
    let n = router().route(&r, c, false, 0).phone.unwrap();
    assert_eq!(n.attention_state, Asking);
    assert!(n.summary.contains("ждёт вас"));
    assert_eq!(n.body, "approve?");
    assert_eq!(n.target.session_id, Some("session".into()));
    assert!(n.target.structured);
    assert!(!serde_json::to_string(&n).unwrap().contains("private"));
}
#[test]
fn bell_grace_and_settlement() {
    let mut rt = router();
    let c = Context::default();
    let id = "a".into();
    assert!(rt.terminal_bell(&id, c, 0));
    assert!(rt.poll_bell(&id, "old", c, false, false, 249).is_none());
    assert_eq!(
        rt.poll_bell(&id, "Live C", c, false, false, 250).unwrap(),
        "Live C"
    );
    rt.terminal_bell(&id, c, 300);
    assert!(rt.route(&row("a", Review), c, false, 400).phone.is_some());
    assert!(rt.poll_bell(&id, "old", c, false, false, 550).is_none());
    rt.terminal_bell(&id, c, 600);
    assert!(rt.poll_bell(&id, "x", c, false, true, 2099).is_none());
    assert!(rt.poll_bell(&id, "x", c, false, true, 2100).is_some());
}
#[test]
fn rich_and_quiet() {
    assert_eq!(
        plain_text(
            "## Summary\n- **Next:** review [the report](link) and check `foo_bar_baz`",
            false,
            ""
        ),
        "Summary Next: review the report and check foo_bar_baz"
    );
    let text = plain_text(&"я".repeat(300), false, "");
    assert_eq!(text.chars().count(), 180);
    assert!(text.ends_with('…'));
    assert_eq!(plain_text("---", false, "finished"), "finished");
    assert_eq!(
        plain_text("Checked logs.\nVIBE_SILENT", true, ""),
        "Checked logs."
    );
    assert_eq!(plain_text("`VIBE_SILENT`", false, ""), "VIBE_SILENT");
    let mut r = row("a", Review);
    r.lead.details.last_assistant_message = Some("VIBE_SILENT".into());
    assert_eq!(
        router()
            .route(
                &r,
                Context {
                    bot: true,
                    ..Default::default()
                },
                false,
                1
            )
            .rejection,
        Some(Rejection::Quiet)
    );
}
#[test]
fn focus_and_terminal_safety() {
    let mut r = row("a", Failed);
    r.outcome = Some(TurnOutcome::Interruption);
    r.lead.details.last_assistant_message = Some("bad\x07\x1b]9;\u{202e}\u{009c}".into());
    for osc in [Osc::Nine, Osc::SevenSevenSeven] {
        for (on_stage, focused) in [(true, true), (false, true), (true, false)] {
            let mut rt = router();
            rt.config.osc = Some(osc);
            let d = rt.route(
                &r,
                Context {
                    on_stage,
                    focused,
                    ..Default::default()
                },
                false,
                1,
            );
            assert_eq!(d.phone.unwrap().summary, "прерван");
            if on_stage && focused {
                assert!(d.bell.is_none() && d.osc.is_none());
                assert_eq!(d.rejection, Some(Rejection::Focused))
            } else {
                assert_eq!(d.bell, Some('\x07'));
                let text = d.osc.unwrap();
                assert_eq!(text.matches('\x1b').count(), 2);
                assert!(!text.contains(['\x07', '\u{202e}', '\u{009c}']));
            }
        }
    }
}
#[test]
fn repeat_vs_escalation() {
    let mut rt = router();
    let c = Context::default();
    let mut r = row("a", Asking);
    assert!(rt.route(&r, c, false, 0).bell.is_some());
    assert_eq!(
        rt.route(&r, c, false, 4999).rejection,
        Some(Rejection::Cooldown)
    );
    assert!(rt.route(&r, c, false, 5000).bell.is_some());
    r.turn_id = Some("2".into());
    assert!(rt.route(&r, c, false, 5001).bell.is_some());
    r.attention_state = Working;
    assert!(rt.route(&r, c, false, 5002).phone.is_none());
    r.attention_state = Asking;
    assert!(rt.route(&r, c, false, 5003).bell.is_some());
    r.attention_state = Failed;
    assert!(rt.route(&r, c, false, 5004).bell.is_some());
    assert_eq!(
        rt.route(&r, c, true, 5005).rejection,
        Some(Rejection::AlreadyRead)
    );
    for i in 0..257 {
        assert!(
            rt.route(&row(&i.to_string(), Failed), c, false, 5006)
                .phone
                .is_some()
        )
    }
    assert!(rt.route(&r, c, false, 5007).bell.is_some());
}
#[test]
fn counts_and_titles() {
    let mut snap = StatusSnapshot {
        rows: vec![
            row("a", Asking),
            row("b", Failed),
            row("c", Review),
            row("d", Unknown),
        ],
    };
    let (mut s, _) = store();
    s.insert(item("2"));
    let mut b = BadgeSummary::compute(&snap, &s, None, 10);
    assert_eq!(
        b.waiting_count,
        snap.rows
            .iter()
            .filter(|r| r.label().group == RailGroup::WaitingForYou)
            .count()
    );
    assert_eq!(
        (
            b.asking_count,
            b.failed_count,
            b.review_unseen_count,
            b.unread_inbox_count,
            b.total_attention
        ),
        (1, 1, 1, 2, 3)
    );
    assert_eq!(
        format_window_title(&b, Language::Ru, true).unwrap(),
        "vibevm · 2 ждут"
    );
    assert_eq!(
        format_window_title(&b, Language::En, true).unwrap(),
        "vibevm · 2 waiting"
    );
    assert_eq!(format_window_title(&b, Language::Ru, false), None);
    snap.rows.push(row("a", Asking));
    let scope = SetScope::from(["a".into(), "a".into()]);
    b = BadgeSummary::compute(&snap, &s, Some(&scope), 10);
    assert_eq!(
        (b.waiting_count, b.outside_set_waiting, b.total_attention),
        (1, 1, 1)
    );
    assert_eq!(
        waiting_order(&snap, None),
        vec![AgentId::from("a"), "b".into()]
    );
    let only = SetScope::from(["c".into()]);
    assert_eq!(waiting_order(&snap, Some(&only)), vec![AgentId::from("c")]);
    assert!(
        format_window_title(
            &BadgeSummary::compute(&snap, &s, Some(&only), 10),
            Language::Ru,
            true
        )
        .is_none()
    );
}
#[test]
fn twins_aliases_and_hidden_ancestors() {
    let a = (HostId::from("h"), "x".to_string());
    let b = (HostId::from("j"), "x".to_string());
    let rows = [a, b];
    let visible = BTreeSet::from(rows.clone());
    assert_eq!(
        unread_workspaces(&visible, &BTreeMap::new(), rows.clone(), &BTreeMap::new()),
        2
    );
    assert_eq!(
        unread_workspaces(
            &visible,
            &BTreeMap::new(),
            rows,
            &BTreeMap::from([("j".into(), "h".into())])
        ),
        1
    );
    let key = |i: i32| (HostId::from("h"), i.to_string());
    let mut parents: BTreeMap<_, _> = (1..10000).map(|i| (key(i), key(i - 1))).collect();
    parents.insert(key(0), key(1));
    for (v, n) in [(BTreeSet::new(), 0), (BTreeSet::from([key(9999)]), 9999)] {
        assert_eq!(
            unread_workspaces(&v, &parents, (0..9999).map(key), &BTreeMap::new()),
            n
        )
    }
}
#[test]
fn explicit_review_only() {
    let mut e = engine();
    let id = AgentId::from("a");
    let hook = |edge, t: &str| HookInputEvent {
        id: id.clone(),
        provider: Tier1Agent::Pi,
        pid: None,
        launch_token: "private".into(),
        session_id: Some("session".into()),
        continues: None,
        turn_id: Some(t.into()),
        edge,
        lead: LeadStatus::new(BaseState::Working),
    };
    assert!(e.ingest_hook(hook(HookEdge::TurnStart, "t"), 1));
    e.mark_changed(&id, 2);
    assert!(e.ingest_hook(hook(HookEdge::Stop, "t"), 3));
    mark_agent_opened(&mut e, &id, 4);
    let r = e.get(&id).unwrap();
    assert!(!r.unseen && !r.checked && r.attention_state == Review);
    mark_agent_checked(&mut e, &id, 5);
    assert_eq!(e.get(&id).unwrap().attention_state, Idle);
    assert!(e.ingest_hook(hook(HookEdge::TurnStart, "next"), 6));
    let r = e.get(&id).unwrap();
    assert!(r.unseen && !r.checked);
}
#[test]
fn trusted_presence_and_manual_unread() {
    let mut e = engine();
    let r = e.snapshot().rows.remove(0);
    let t = Target::from(&r);
    let mut s = ActivityMarksStore::default();
    let id = EventId("a".into());
    s.insert(ActivityItem::new(id.clone(), &r, 1));
    let c = Context {
        focused: true,
        on_stage: true,
        ..Default::default()
    };
    for last in [None, Some(0)] {
        assert!(!s.acknowledge(&mut e, &t, c, last, 181000))
    }
    assert!(s.acknowledge(&mut e, &t, c, Some(181000), 181000));
    assert!(s.get(&id).unwrap().read);
    s.toggle_read(&id, 181001);
    assert!(!s.acknowledge(&mut e, &t, c, Some(181002), 181002));
    assert!(!s.get(&id).unwrap().read);
}

mod marks;

mod effect_witness_notifications;

#[test]
fn registered_event_switches_filter_real_deliveries() {
    let mut rt = router();
    rt.apply_preferences(
        &toml::from_str("[attention.notify]\nasking=false\nreview=true\nshell-bell=true").unwrap(),
    );
    let c = Context::default();
    assert!(rt.route(&row("a", Asking), c, false, 0).phone.is_none());
    assert!(rt.route(&row("b", Review), c, false, 0).phone.is_some());
    let id = AgentId::from("c");
    rt.terminal_bell(&id, c, 0);
    assert_eq!(
        rt.poll_bell(&id, "Terminal", c, false, false, 250)
            .as_deref(),
        Some("Terminal")
    );
}

#[test]
fn workspace_mute_controls_delivery() {
    for (value, allowed) in [
        ("true", false),
        ("false", true),
        (r#"["w"]"#, false),
        (r#"["other"]"#, true),
    ] {
        let settings = toml::from_str(&format!("attention.muted_workspaces={value}")).unwrap();
        assert_eq!(
            super::policy::Policy::read(&settings).allows(&row("a", Asking), false),
            allowed
        );
    }
}

mod deliveries;
