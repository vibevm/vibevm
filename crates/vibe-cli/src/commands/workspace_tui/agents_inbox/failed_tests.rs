#![deny(unsafe_code)]
use super::*;
use serde_json::{Value, json};
use vibe_agents::orchestration::{Actor, Engine, Host, Launch, Result};
struct TestHost;
impl Host for TestHost {
    fn launch(&self, id: &str, _: &str, _: &Value) -> Result<Launch> {
        Ok(Launch {
            session: id.into(),
            incarnation: "fixture".into(),
            flags: None,
        })
    }
    fn stop(&self, _: &str, _: &str) -> Vec<bool> {
        vec![]
    }
}

pub(super) fn exercise(lang: UiLang, key: char, expected: &str) -> anyhow::Result<()> {
    let mut e = Engine::memory()?;
    e.host = Box::new(TestHost);
    let owner = Actor {
        session: "human",
        person: true,
    };
    let run = e.call(
        owner,
        "run_create",
        &json!({"objective":"test","request":"run"}),
    )?;
    let task = e.call(
        owner,
        "task_create",
        &json!({"brief":"Build","request":"create"}),
    )?;
    let fail = |n: usize| -> anyhow::Result<Value> {
        let launch = e.call(
            owner,
            "worker_start",
            &json!({"task":task["id"],"request":format!("start{n}")}),
        )?;
        assert_eq!(launch["attempt"], n);
        let worker = Actor {
            session: launch["session"].as_str().unwrap(),
            person: false,
        };
        e.call(worker,"send",&json!({"run":run["id"],"task":task["id"],"dispatch":launch["dispatch"],"request":"fail","type":"worker_done","outcome":"failed","subject":"failure","body":"build failed"}))?;
        Ok(decisions::failed_row(&e.call(owner, "task_list", &json!({}))?[0]).unwrap())
    };
    let row = fail(1)?;
    let mut queue = decisions::Queue::default();
    queue.replace(vec![row.clone()]);
    let area = Rect::new(0, 0, 90, 22);
    let mut buf = Buffer::empty(area);
    queue.draw(
        area,
        &mut buf,
        &Theme::new(PaletteName::RosePine, Tier::T3),
        lang,
    );
    let frame: String = buf.content().iter().map(|c| c.symbol()).collect();
    assert!(
        frame.contains(lang.tr("1  Retry", "1  Повторить")),
        "{frame}"
    );
    assert!(frame.contains(lang.tr("2  Cancel task", "2  Отменить задачу")));
    let event = KeyEvent::new(Char(key), Mods::NONE);
    assert!(queue.key_with(event, lang, |method, _| {
        assert_eq!(method, "service.health");
        Ok(json!({"running":false}))
    }));
    assert!(!queue.key_with(event, lang, |_, _| panic!()));
    queue.replace(vec![row.clone()]);
    let rpc = |method: &str, params: Value| -> anyhow::Result<Value> {
        if method == "service.health" {
            return Ok(json!({"running":true}));
        }
        assert_eq!(method, "orch.task_update");
        Ok(e.call(owner, "task_update", &params)?)
    };
    assert!(queue.key_with(event, lang, rpc));
    assert!(!queue.key_with(event, lang, |_, _| panic!()));
    let updated = &e.call(owner, "task_list", &json!({}))?[0];
    assert_eq!(updated["status"], expected);
    assert_eq!(updated["failed"], false);
    assert_eq!(updated["ready"], key == '1');
    assert!(updated["result"].is_null());
    assert!(decisions::failed_row(updated).is_none());
    if key == '1' {
        let latest = fail(2)?;
        queue.replace(vec![row]);
        assert!(queue.key_with(KeyEvent::new(Char('2'), Mods::NONE), lang, rpc));
        assert_eq!(
            decisions::failed_row(&e.call(owner, "task_list", &json!({}))?[0]),
            Some(latest)
        );
    }
    Ok(())
}
