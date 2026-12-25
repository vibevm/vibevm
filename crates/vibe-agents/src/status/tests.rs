#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A01-status-model#signals");
use super::*;
use crate::osc7501::{Records, parse};
use AttentionState as A;
use Tier1Agent::*;
fn id() -> AgentId {
    "pane".into()
}
fn setup(p: Tier1Agent) -> StatusEngine {
    let mut s = StatusEngine::default();
    assert!(s.register(
        PaneOwner {
            id: id(),
            workspace: WorkspaceRef {
                host: "local".into(),
                worktree_id: "w".into()
            },
            pid: Some(42),
            launch_token: "token".into(),
            session_id: Some("root".into()),
            provider: Some(p),
            structured: false,
            local: true
        },
        0
    ));
    s.drain_events();
    s
}
fn event(p: Tier1Agent, state: BaseState, edge: HookEdge) -> HookInputEvent {
    HookInputEvent {
        id: id(),
        provider: p,
        session_id: Some("root".into()),
        turn_id: Some("turn".into()),
        pid: Some(42),
        launch_token: "token".into(),
        continues: None,
        edge,
        lead: LeadStatus::new(state),
    }
}
fn row(s: &StatusEngine) -> &AgentStatusRecord {
    s.get(&id()).unwrap()
}
fn osc(s: &mut StatusEngine, x: &str, t: u64) {
    Records::default().apply(parse(x).unwrap(), t, s, &id(), "token")
}
fn child(kind: ChildKind, residency: Option<Residency>) -> ChildStatus {
    ChildStatus {
        id: "child".into(),
        agent_type: None,
        kind,
        residency,
        state: Working,
        ask_kind: None,
        monitoring: false,
    }
}
fn transitions(s: &mut StatusEngine) -> Vec<Transition> {
    s.drain_events()
        .into_iter()
        .filter_map(|e| {
            if let StatusEvent::Transition(_, t) = e {
                Some(t)
            } else {
                None
            }
        })
        .collect()
}
#[test]
fn bounded_schema() {
    assert!(LeadStatus::parse_json(br#"{"state":"errored"}"#).is_none());
    let l=LeadStatus::parse_json(br#"{"state":"working","exec_mode":"monitoring","interrupted":true,"turn_boundary":true,"prompt":"  fix\r\nbug  ","bg_commands":["a","b","c","d","e"]}"#).unwrap();
    assert_eq!(l.details.prompt.as_deref(), Some("fix bug"));
    assert_eq!(l.details.background_commands.len(), 4);
    assert!(!l.details.session_boundary);
    assert_eq!(l.details.working_mode, Some(WorkingMode::Monitoring));
    for x in [
        format!("{}{}", "[".repeat(17), "]".repeat(17)),
        format!("[{}0]", "0,".repeat(4096)),
    ] {
        assert!(LeadStatus::parse_json(x.as_bytes()).is_none())
    }
}
#[test]
fn semantic_only() {
    let mut s = setup(Claude);
    let mut e = event(Claude, Working, Update);
    for (t, name, n) in [(0, "Read", 1), (1, "Read", 0), (2, "Edit", 1)] {
        e.lead.details.tool_name = Some(name.into());
        assert!(s.ingest_hook(e.clone(), t));
        assert_eq!(s.drain_events().len(), n)
    }
}
#[test]
fn seen_is_not_checked() {
    for changed in [true, false] {
        let mut s = setup(Claude);
        s.ingest_hook(event(Claude, Working, TurnStart), 0);
        if changed {
            s.mark_changed(&id(), 1)
        }
        s.ingest_hook(event(Claude, Done, Stop), 2);
        assert_eq!(row(&s).attention_state, A::Review);
        s.mark_seen(&id(), 3);
        assert_eq!(
            row(&s).attention_state,
            if changed { A::Review } else { A::Idle }
        );
        s.mark_checked(&id(), 4);
        assert_eq!(row(&s).attention_state, A::Idle);
        let mut e = event(Claude, Working, TurnStart);
        e.turn_id = Some("next".into());
        s.ingest_hook(e, 5);
        assert!(row(&s).unseen && !row(&s).checked && !row(&s).changed_files)
    }
}
#[test]
fn silence_boundary_and_reclaim() {
    let mut s = setup(Claude);
    s.ingest_hook(event(Claude, Working, Update), 10000);
    osc(&mut s, "state=blocked:kind=permission", 11000);
    s.tick(129999);
    assert_eq!(row(&s).base_state, Working);
    assert!(row(&s).program_status.is_some());
    s.tick(130000);
    assert_eq!(row(&s).base_state, Waiting);
    s.ingest_hook(event(Claude, Working, Update), 130001);
    assert_eq!(row(&s).source, Some(ManagedHook))
}
#[test]
fn provider_exceptions() {
    for (p, a) in [(Agy, A::Asking), (OpenCode, A::Working)] {
        let mut s = setup(p);
        s.ingest_hook(event(p, Working, Update), 0);
        osc(&mut s, "state=blocked:kind=permission", 1);
        assert_eq!(row(&s).attention_state, a);
        s.tick(120000);
        assert_eq!(row(&s).attention_state, a)
    }
    let mut s = setup(Claude);
    s.ingest_hook(event(Claude, Done, SessionStart), 0);
    osc(&mut s, "state=blocked", 1);
    s.ingest_hook(event(Claude, Done, SessionStart), 2);
    assert_eq!(row(&s).attention_state, A::Asking)
}
#[test]
fn child_grace() {
    for (kind, delay) in [(ChildKind::Monitor, LIVE_MS), (ChildKind::Agent, 2000)] {
        let mut s = setup(Agy);
        let mut e = event(Agy, Done, Stop);
        e.lead.details.children.push(child(kind, None));
        s.ingest_hook(e, 0);
        osc(&mut s, "state=done", 1);
        s.tick(delay - 1);
        assert_eq!(row(&s).base_state, Working);
        s.tick(delay);
        assert_eq!(row(&s).base_state, Done)
    }
}
#[test]
fn pi_roster_survives_lapse() {
    let mut s = setup(Pi);
    let mut e = event(Pi, Working, Update);
    e.lead.details.children.push(child(ChildKind::Agent, None));
    s.ingest_hook(e, 1);
    osc(&mut s, "state=done", 2);
    s.slots
        .get_mut(&id())
        .unwrap()
        .program
        .as_mut()
        .unwrap()
        .child_hold_lapsed = true;
    s.tick(120001);
    assert_eq!(row(&s).base_state, Working)
}
#[test]
fn quarantine_and_affirmative_rest() {
    for frame in ["state=done", "state=idle"] {
        let mut s = setup(Qwen);
        let e = event(Qwen, Waiting, Update);
        s.ingest_hook(e.clone(), 1);
        s.record_cancel_intent(&id(), 20);
        s.tick(519);
        assert_eq!(row(&s).attention_state, A::Asking);
        s.tick(520);
        assert_eq!(row(&s).attention_state, A::Unknown);
        assert_eq!(row(&s).quarantine.as_ref().unwrap().hook, Some(e));
        s.hint(&id(), ScreenHint);
        osc(&mut s, frame, 600);
        assert_eq!(row(&s).attention_state, A::Idle);
        assert!(row(&s).quarantine.is_none())
    }
}
#[test]
fn interrupt_and_resume() {
    let mut s = setup(Claude);
    let mut e = event(Claude, Waiting, Update);
    e.lead.details.tool_use_id = Some("a".into());
    s.ingest_hook(e.clone(), 0);
    e.edge = ToolEnd;
    e.lead.details.tool_use_id = Some("b".into());
    assert!(!s.ingest_hook(e.clone(), 1));
    e.lead.details.tool_use_id = Some("a".into());
    assert!(s.ingest_hook(e, 2));
    assert_eq!(row(&s).base_state, Working);
    s.record_cancel_intent(&id(), 3);
    s.tick(503);
    s.ingest_hook(event(Claude, Done, Interrupt), 504);
    assert_eq!(row(&s).attention_state, A::Failed);
    assert_eq!(row(&s).label().ru, "прерван");
    assert_eq!(row(&s).label().en, "interrupted");
    assert_eq!(row(&s).outcome, Some(TurnOutcome::Interruption));
    assert!(!s.ingest_hook(event(Claude, Working, ToolEnd), 505))
}
#[test]
fn notify_requires_thread() {
    let mut s = setup(Codex);
    for thread in [None, Some("aux".into())] {
        assert!(!s.notify(&id(), "agent-turn-complete", thread.as_ref(), 1));
        assert_eq!(row(&s).attention_state, A::Unknown)
    }
    assert!(s.notify(&id(), "agent-turn-complete", Some(&"root".into()), 2));
    assert_eq!(row(&s).attention_state, A::Review);
    osc(&mut s, "state=working", 3);
    assert!(!s.notify(&id(), "agent-turn-complete", Some(&"root".into()), 4))
}
#[test]
fn fold_and_visibility() {
    let mut l = LeadStatus::new(Done);
    for (kind, res) in [
        (ChildKind::Command, Some(Residency::Foreground)),
        (ChildKind::Command, Some(Residency::Background)),
        (ChildKind::Agent, Some(Residency::Foreground)),
        (ChildKind::Monitor, None),
        (ChildKind::Command, None),
    ] {
        l.details.children.push(child(kind, res))
    }
    let mut promoted = l.clone();
    promoted.details.children[0].residency = Some(Residency::Background);
    promoted.normalize();
    assert_eq!(promoted.details.children.len(), 5);
    l.normalize();
    assert_eq!(l.details.children.len(), 4);
    l.details.children.retain(|c| c.kind == ChildKind::Monitor);
    assert_eq!(fold(&l), (Working, None, Some(WorkingMode::Monitoring)));
    l.state = Working;
    l.details.children[0].state = Waiting;
    assert_eq!(fold(&l).0, Waiting);
    l.state = Blocked;
    assert_eq!(fold(&l).0, Blocked)
}
#[test]
fn quiet_windows() {
    let mut s = setup(Pi);
    osc(&mut s, "state=blocked:kind=auth", 0);
    osc(&mut s, "state=working", 1200);
    s.tick(3000);
    assert!(transitions(&mut s).is_empty());
    osc(&mut s, "state=done", 4000);
    s.tick(5499);
    assert!(transitions(&mut s).is_empty());
    s.tick(5500);
    assert_eq!(transitions(&mut s), [Transition::TurnFinished]);
    osc(&mut s, "state=blocked:kind=auth", 6000);
    s.tick(9000);
    assert_eq!(transitions(&mut s), [Transition::NeedsInput]);
    s.ingest_hook(event(Pi, Done, StopFailure), 9001);
    assert_eq!(transitions(&mut s), [Transition::Errored])
}
#[test]
fn identity_and_host() {
    for p in [Claude, Agy, Hermes] {
        let mut s = setup(p);
        let mut e = event(p, Working, Update);
        e.session_id = Some("second".into());
        e.pid = Some(99);
        assert!(!s.ingest_hook(e.clone(), 1));
        e.pid = Some(42);
        e.launch_token = "foreign".into();
        assert!(!s.ingest_hook(e.clone(), 2));
        e.launch_token = "token".into();
        assert_eq!(s.ingest_hook(e, 3), p == Claude);
        let tab = row(&s).owner.workspace.clone();
        let mut host = tab.clone();
        host.worktree_id = "w2".into();
        assert_eq!(WorkspaceRef::resolve(Some(host), tab).worktree_id, "w2")
    }
}
#[test]
fn freshness_mirror() {
    let mut s = setup(Pi);
    s.ingest_hook(event(Pi, Working, Update), 0);
    let mut r = row(&s).clone();
    r.owner.local = false;
    let mut mirror = StatusEngine::default();
    assert!(mirror.mirror(r.clone(), 42, 0));
    assert!(!mirror.mirror(r, 42, LIVE_MS - 1));
    for e in [&mut mirror, &mut s] {
        e.hint(&id(), ProcessActivity);
        e.tick(LIVE_MS - 1);
        assert!(row(e).fresh);
        e.tick(LIVE_MS);
        assert_eq!(row(e).attention_state, A::Unknown)
    }
}
#[test]
fn persistence() {
    fn reopen(path: &std::path::Path, now: u64) -> (store::Store, StatusEngine) {
        // Parallel PTY tests may briefly inherit the lock across fork/exec.
        // Keep the explicit live-lock refusal below; wait only after our close.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        loop {
            let (store, engine) = store::Store::open(path, now, |_| false);
            if !store.disabled() {
                return (store, engine);
            }
            assert!(
                std::time::Instant::now() < deadline,
                "closed store remained locked or unreadable"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cache");
    let (mut store, _) = store::Store::open(&path, 0, |_| false);
    let mut s = setup(Claude);
    let mut e = event(Claude, Working, TurnStart);
    e.lead.details.prompt = Some("protected original".into());
    s.ingest_hook(e, 1);
    osc(&mut s, "state=working", 2);
    assert!(store.flush(&s, 2));
    let (mut disabled, _) = store::Store::open(&path, 2, |_| false);
    assert!(disabled.disabled());
    assert!(!disabled.flush(&setup(Pi), 2));
    drop(store);
    let (mut store, mut engine) = reopen(&path, 3);
    assert_eq!(
        row(&engine).lead.details.prompt.as_deref(),
        Some("protected original")
    );
    assert!(row(&engine).program_status.is_none());
    assert!(!row(&engine).fresh);
    for state in [Some(true), None] {
        engine.sweep(|_| state);
        assert_eq!(engine.snapshot().rows.len(), 1)
    }
    engine.sweep(|_| Some(false));
    assert!(engine.snapshot().rows.is_empty());
    assert!(store.flush(&engine, 4));
    drop(store);
    let (_, engine) = reopen(&path, 4);
    assert!(engine.snapshot().rows.is_empty());
    assert!(row(&engine).resume_kept);
    let (_, engine) = reopen(&path, 604800003);
    assert!(engine.get(&id()).is_none())
}
#[test]
fn exit_window() {
    for (code, time, retire, state) in [
        (143, 15000, false, A::Failed),
        (0, 14999, false, A::Exited),
        (0, 15000, true, A::Exited),
        (130, 15000, true, A::Exited),
        (137, 18000, false, A::Failed),
    ] {
        let mut s = setup(Claude);
        s.exit(
            &id(),
            ExitContext {
                code: Some(code),
                query_end_ms: Some(0),
                command_started: true,
                ..Default::default()
            },
            time,
        );
        assert_eq!(row(&s).attention_state, state);
        assert!(row(&s).ended);
        assert_eq!(row(&s).resume_retired, retire.then_some(true));
        assert_eq!(row(&s).resume_kept, !retire)
    }
}

#[test]
fn completion_beats_refusal() {
    let mut s = setup(Claude);
    s.ingest_hook(event(Claude, Done, Stop), 1000001);
    assert_eq!(
        crate::rules::idle_turn(
            1000000,
            1000001,
            &["claude"],
            "bash: claude: Kommando nicht gefunden",
            Some(row(&s))
        ),
        crate::rules::IdleVerdict::Completed
    )
}
#[test]
fn stale_root_cannot_confirm_cancel() {
    let mut s = setup(Qwen);
    let mut r = Records::default();
    r.apply(parse("state=done").unwrap(), 1, &mut s, &id(), "token");
    s.ingest_hook(event(Qwen, Waiting, TurnStart), 2);
    s.record_cancel_intent(&id(), 3);
    s.tick(503);
    r.apply(
        parse("state=clear:id=a").unwrap(),
        504,
        &mut s,
        &id(),
        "token",
    );
    assert_eq!(row(&s).attention_state, A::Unknown);
    osc(&mut s, "state=done", 505);
    s.clear_osc(&id(), "token", 506);
    assert_ne!(row(&s).attention_state, A::Asking)
}
#[test]
fn scoped_continuation() {
    let mut s = setup(Pi);
    s.slots.get_mut(&id()).unwrap().row.owner.pid = None;
    let mut e = event(Pi, Working, Update);
    e.pid = None;
    e.session_id = Some("new".into());
    assert!(!s.ingest_hook(e.clone(), 0));
    e.continues = Some("root".into());
    assert!(s.ingest_hook(e, 1))
}
#[test]
fn opencode_idle_and_unseen() {
    let mut s = setup(OpenCode);
    osc(&mut s, "state=working", 1);
    osc(&mut s, "state=idle", 2);
    assert_eq!(row(&s).attention_state, A::Review);
    osc(&mut s, "state=idle", 3);
    assert_eq!(row(&s).attention_state, A::Review)
}
#[test]
fn cold_snapshot_omits_quit() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("state");
    let (mut store, _) = store::Store::open(&path, 0, |_| false);
    let mut s = setup(Claude);
    let mut owner = row(&s).owner.clone();
    owner.id = "b".into();
    s.register(owner, 0);
    let mut e = event(Claude, Working, TurnStart);
    s.ingest_hook(e.clone(), 1);
    e.id = "b".into();
    s.ingest_hook(e, 1);
    s.ingest_hook(event(Claude, Done, Quit), 2);
    assert!(store.flush(&s, 3));
    drop(store);
    let (_, s) = store::Store::open(&path, 4, |_| false);
    let snapshot = s.snapshot();
    assert_eq!(snapshot.rows.len(), 1);
    assert_eq!(snapshot.rows[0].owner.id.0, "b");
    assert!(snapshot.rows[0].restored_unconfirmed)
}

#[test]
fn background_reason_survives_fold_and_labels() {
    let mut engine = setup(Claude);
    let mut e = event(Claude, Working, Update);
    engine.ingest_hook(e.clone(), 1);
    assert_eq!(row(&engine).label().en, "working");
    assert_eq!(row(&engine).label().ru, "работает");
    e.lead.details.background_commands.push("build".into());
    assert_eq!(fold(&e.lead).2, Some(WorkingMode::Background));
    engine.ingest_hook(e.clone(), 2);
    assert_eq!(row(&engine).label().en, "working · in background");
    e.lead = LeadStatus::new(Done);
    e.lead
        .details
        .children
        .push(child(ChildKind::Agent, Some(Residency::Background)));
    assert_eq!(
        fold(&e.lead),
        (Working, None, Some(WorkingMode::Background))
    );
    e.edge = Stop;
    engine.ingest_hook(e, 3);
    assert_eq!(row(&engine).label().ru, "работает · в фоне");
}
