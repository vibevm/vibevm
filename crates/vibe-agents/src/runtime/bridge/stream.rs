#![deny(unsafe_code)]
use super::*;

pub(super) const METHODS: &[&str] = &[
    "events.poll",
    "attention.last_notified",
    "attention.acknowledge",
    "attention.take_waiting_target",
];

pub(super) fn register(rpc: &mut Dispatcher) -> io::Result<()> {
    for name in METHODS {
        rpc.register(
            name,
            Method {
                scope: Scope::HostAdmin,
                mobile: false,
                streaming: false,
                phases: vec![Phase::UnshownPlacement],
            },
        )
        .map_err(io::Error::other)?;
    }
    Ok(())
}

impl Bridge {
    pub(super) fn stream_request(&self, r: &Request) -> Result<Value, Code> {
        let service = self.service.as_ref().ok_or("vibe_daemon_offline")?;
        match r.method.as_str() {
            "events.poll" => service.poll_events(),
            "attention.last_notified" => service.last_notified().map(|n| json!({"notification":n})),
            "attention.acknowledge" => {
                let seen = serde_json::from_value(r.params["notification"].clone())
                    .map_err(|_| "invalid_argument")?;
                service
                    .acknowledge(&seen)
                    .map(|ok| json!({"acknowledged":ok}))
            }
            "attention.take_waiting_target" => {
                let scope: Option<crate::attention::SetScope> =
                    serde_json::from_value(r.params["scope"].clone())
                        .map_err(|_| "invalid_argument")?;
                service
                    .take_waiting_target(scope.as_ref())
                    .map(|target| json!({"target":target}))
            }
            _ => return Err("method_not_found"),
        }
        .map_err(|_| "storage")
    }
}

#[test]
fn attention_stream_and_one_shot_targets() {
    use crate::{
        BaseState, HookEdge, HookInputEvent, LeadStatus, PaneOwner, Tier1Agent, WorkspaceRef,
        attention::{DeliveryConfig, Osc},
    };
    let tmp = tempfile::tempdir().unwrap();
    let mut b = Bridge::base("owner", Limit::resolve(None).unwrap()).unwrap();
    let service = crate::AgentsService::held(
        tmp.path().into(),
        [PaneOwner {
            id: "a".into(),
            workspace: WorkspaceRef {
                host: "h".into(),
                worktree_id: "w".into(),
            },
            provider: Some(Tier1Agent::Pi),
            pid: None,
            session_id: Some("session".into()),
            launch_token: "private".into(),
            structured: true,
            local: true,
        }],
    )
    .unwrap();
    service
        .configure(
            DeliveryConfig {
                bell: true,
                osc: Some(Osc::Nine),
                ..Default::default()
            },
            Default::default(),
        )
        .unwrap();
    b.service = Some(service);
    let call = |b: &mut Bridge, method: &str, params: Value| {
        let response = b.dispatch(
            serde_json::from_value(
                json!({"id":"1","method":method,"authToken":"owner","params":params}),
            )
            .unwrap(),
        );
        assert!(response.get("error").is_none(), "{response}");
        response["result"].clone()
    };
    for turn in ["first", "second"] {
        b.service
            .as_ref()
            .unwrap()
            .update(|e, now| {
                let hook = |edge| HookInputEvent {
                    id: "a".into(),
                    provider: Tier1Agent::Pi,
                    pid: None,
                    launch_token: "private".into(),
                    session_id: Some("session".into()),
                    continues: None,
                    turn_id: Some(turn.into()),
                    edge,
                    lead: LeadStatus::new(BaseState::Working),
                };
                assert!(e.ingest_hook(hook(HookEdge::TurnStart), now));
                e.mark_changed(&"a".into(), now);
                assert!(e.ingest_hook(hook(HookEdge::Stop), now));
            })
            .unwrap();
        let result = call(&mut b, "events.poll", json!({}));
        assert_eq!(result["dropped"], 0);
        let frames = result["frames"].as_array().unwrap();
        assert!(
            frames.iter().any(|f| f["type"] == "status_mutation"
                && f["sequence"].is_u64()
                && f["turn_id"] == turn),
            "{result}"
        );
        assert_eq!(
            frames
                .iter()
                .filter(|f| f["type"] == "pty_attention"
                    && f["bell"] == "\x07"
                    && f["osc"].is_string())
                .count(),
            1,
            "{result}"
        );
        assert_eq!(call(&mut b, "events.poll", json!({}))["frames"], json!([]));
        let last = call(&mut b, "attention.last_notified", json!({}));
        assert_eq!(last["notification"]["target"]["turn_id"], turn);
        if turn == "first" {
            assert_eq!(
                call(&mut b, "attention.take_waiting_target", json!({}))["target"]["agent_id"],
                "a"
            );
            assert!(call(&mut b, "attention.take_waiting_target", json!({}))["target"].is_null());
        } else {
            assert_eq!(
                call(&mut b, "attention.acknowledge", last)["acknowledged"],
                true
            );
        }
        assert!(call(&mut b, "attention.last_notified", json!({}))["notification"].is_null());
    }
}
