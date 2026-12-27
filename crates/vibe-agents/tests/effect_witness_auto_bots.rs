#![deny(unsafe_code)]
use vibe_agents::{
    automations::{Caller::Owner, Host, Rule, preferences::Defaults},
    bots::{Bot, Home, preferences::Bots},
};

fn defaults(s: &str) -> Defaults {
    let table: toml::Table = toml::from_str(&format!("[agents.automations]\n{s}")).unwrap();
    table["agents"]["automations"].clone().try_into().unwrap()
}
fn draft(s: &str) -> String {
    defaults(s).draft(Owner, "build", "test").unwrap()
}
fn install(text: &str) -> Host {
    let mut h = Host::default();
    let r = Rule::parse(text).unwrap();
    h.install(Owner, text, &r.trust(Owner).unwrap(), 0).unwrap();
    h
}
fn dispatch_with<T>(s: &str, f: impl FnOnce(&Rule) -> T) -> Option<T> {
    let t = draft(s);
    let mut h = install(&t);
    h.manual(Owner, "build").unwrap();
    let mut result = None;
    let mut f = Some(f);
    let _ = h.dispatch(
        "build",
        &t,
        true,
        |cmd, _| {
            if cmd == "ok" {
                Ok(())
            } else {
                Err("precheck failed")
            }
        },
        |_, _, rule, g, _| {
            rule.local_launch()?;
            g.accept()?;
            result = f.take().map(|cb| cb(rule));
            Ok(())
        },
    );
    result
}
fn dispatch(s: &str) -> Option<String> {
    dispatch_with(s, |rule| {
        format!("{}:{}", rule.meta().agent, rule.prompt().trim())
    })
}
#[test]
// effect-witness: SET-AUTOMATIONS-NAME
fn name() {
    assert_eq!(
        ["one", "two"].map(|name| {
            let d = tempfile::tempdir().unwrap();
            let a = defaults(&format!("name='{name}'"));
            let text = a.draft(Owner, &a.initial_name(), "test").unwrap();
            Rule::save(d.path(), Owner, &text, true).unwrap();
            d.path().join("one.md").exists()
        }),
        [true, false]
    )
}
#[test]
// effect-witness: SET-AUTOMATIONS-PROMPT
fn prompt() {
    assert_eq!(
        ["one", "two"].map(|v| dispatch(&format!("prompt='{v}'")).unwrap()),
        ["claude:one", "claude:two"]
    )
}
#[test]
// effect-witness: SET-AUTOMATIONS-AGENT-AND-ARGS
fn provider() {
    assert_eq!(
        ["claude", "codex"].map(|v| dispatch(&format!("agent_and_args.agent='{v}'")).unwrap()),
        ["claude:test", "codex:test"]
    );
    assert_eq!(
        dispatch_with("agent_and_args.args=['--reviewed']", |r| r
            .meta()
            .args
            .clone()),
        Some(vec!["--reviewed".to_owned()])
    );
}
#[test]
// effect-witness: SET-AUTOMATIONS-PRECHECK
fn check() {
    assert_eq!(
        ["ok", "failed"].map(|v| dispatch(&format!("precheck='{v}'")).is_some()),
        [true, false]
    )
}
#[test]
// effect-witness: SET-AUTOMATIONS-WORKSPACE-MODE
fn workspace() {
    assert_eq!(
        ["new", "existing"].map(|v| dispatch_with(&format!("workspace_mode='{v}'"), |r| r
            .meta()
            .workspace
            .clone())
        .flatten()),
        [Some("new".to_owned()), Some("existing".to_owned())]
    )
}
#[test]
// effect-witness: SET-AUTOMATIONS-SETUP-DECISION
fn setup() {
    assert_eq!(
        ["run", "skip"].map(|v| dispatch(&format!("setup_decision='{v}'")).is_some()),
        [false, true]
    )
}
#[test]
// effect-witness: SET-AUTOMATIONS-REUSE-SESSION
fn reuse() {
    assert_eq!(
        [true, false]
            .map(|v| dispatch_with(&format!("reuse_session={v}"), |r| r.meta().reuse_session)),
        [Some(true), Some(false)]
    )
}
#[test]
// effect-witness: SET-AUTOMATIONS-RUN-TARGET
fn target() {
    assert_eq!(
        ["current", "other"].map(|v| dispatch(&format!("run_target='{v}'")).is_some()),
        [true, false]
    )
}
#[test]
// effect-witness: SET-AUTOMATIONS-BOT-TARGET
fn bot_target() {
    assert_eq!(
        ["", "bot_target='audit'"].map(|s| dispatch(s).is_some()),
        [true, false]
    )
}
#[test]
// effect-witness: SET-AUTOMATIONS-SCHEDULE
fn calendar() {
    assert_eq!(
        ["hourly", "daily"].map(|v| Rule::parse(&draft(&format!("schedule='{v}'")))
            .unwrap()
            .schedule()
            .unwrap()
            .next(0)
            .unwrap()),
        [3600, 32400]
    )
}
fn fires(extra: &str) -> bool {
    let t = draft(extra);
    let mut h = install(&t);
    if h.event("build", "pr.opened", "forge:42", "payload", true)
        .is_err()
    {
        return false;
    }
    h.tick(60, true);
    h.dispatch("build", &t, true, |_, _| Ok(()), |_, _, _, g, _| g.accept())
        .is_ok()
}
#[test]
// effect-witness: SET-AUTOMATIONS-ENABLED
fn enabled() {
    assert_eq!(
        [false, true].map(|b| fires(&format!("enabled={b}"))),
        [false, true]
    )
}
#[test]
// effect-witness: SET-AUTOMATIONS-EVENT-TRIGGERS
fn trigger() {
    assert_eq!(
        ["git.push", "pr.opened"].map(|e| fires(&format!("enabled=true\nevent_triggers=['{e}']"))),
        [false, true]
    )
}
#[test]
// effect-witness: SET-AUTOMATIONS-TRACKER-SOURCE
fn tracker() {
    assert_eq!(
        ["other", "forge"].map(|v| fires(&format!("enabled=true\ntracker_source='{v}'"))),
        [false, true]
    )
}
#[test]
// effect-witness: SET-AUTOMATIONS-SKIP-DELETE-CONFIRM
fn delete() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("build.md");
    let t = draft("");
    Rule::save(d.path(), Owner, &t, true).unwrap();
    assert_eq!(
        [false, true].map(|b| {
            defaults(&format!("skip_delete_confirm={b}"))
                .delete(Owner, &path, &t, false)
                .unwrap();
            path.exists()
        }),
        [true, false]
    )
}
fn bots(s: &str) -> Bots {
    Bots::resolved(toml::from_str(&format!("bots_enabled=true\n{s}")).unwrap())
}
fn bot() -> Bot {
    Bot::parse("+++\nname='audit'\nagent='claude'\n+++\nReview", false).unwrap()
}
fn home() -> Home {
    let mut h = Home::default();
    h.thread.draft = "hi".into();
    h
}
#[test]
// effect-witness: SET-BOTS-ENABLED
fn use_bots() {
    assert_eq!(
        [false, true].map(|b| {
            let p = Bots::resolved(toml::from_str(&format!("bots_enabled={b}")).unwrap());
            let mut h = home();
            let _ = p.submit(&mut h, "now", false, false, &mut Default::default());
            h.thread.messages.len()
        }),
        [0, 1]
    )
}
#[test]
// effect-witness: SET-BOTS-QUEUE-FOLLOW-UPS
fn steer() {
    assert_eq!(
        [true, false].map(|b| {
            let mut h = home();
            bots(&format!("chat.queue_follow_ups={b}"))
                .submit(&mut h, "now", true, true, &mut Default::default())
                .unwrap();
            h.thread.messages.len()
        }),
        [0, 1]
    )
}
fn create(name: &str, agent: &str, review: bool) -> bool {
    let dir = tempfile::tempdir().unwrap();
    let p = bots(&format!(
        "bots.bot_name='{name}'\nbots.bot_agent_and_launch.agent='{agent}'"
    ));
    let _ = p.create(
        Owner,
        dir.path(),
        "review",
        Some(bot().definition()),
        |_, _| review,
        |d| d.agent != "missing",
    );
    dir.path().join("audit.md").exists()
}
#[test]
// effect-witness: SET-BOTS-BOT-NAME
fn filename() {
    assert_eq!(
        ["audit", "lint"].map(|n| create(n, "claude", true)),
        [true, false]
    )
}
#[test]
// effect-witness: SET-BOTS-BOT-AGENT-AND-LAUNCH
fn installed() {
    assert_eq!(
        ["missing", "codex"].map(|a| create("audit", a, true)),
        [false, true]
    )
}
#[test]
// effect-witness: SET-BOTS-ASK-AGENT-SWITCH
fn switch_review() {
    assert_eq!(
        ["claude", "codex"].map(|a| create("audit", a, false)),
        [true, false]
    )
}
#[test]
// effect-witness: SET-BOTS-BOT-SKILL-PROJECTS
fn imports() {
    assert_eq!(
        ["repo", "foreign"].map(|v| {
            let mut n = 0;
            bots(&format!("bots.bot_skill_projects=['{v}']"))
                .import_skills(&["repo".into()], |_| n += 1)
                .unwrap();
            n
        }),
        [1, 0]
    )
}
#[test]
// effect-witness: SET-BOTS-BOT-PERMISSIONS
fn scope() {
    assert_eq!(
        ["ask", "accept-edits"].map(|b| {
            let p = bots(&format!("bots.bot_permissions='{b}'"));
            assert!(p.admit(&bot(), false, "edit").is_err());
            p.admit(&bot(), true, "edit").is_ok()
        }),
        [false, true]
    )
}
#[test]
// effect-witness: SET-BOTS-BOT-NOTIFICATIONS
fn alert() {
    assert_eq!(
        ["review", "failed"].map(|event| {
            let mut n = 0;
            bots(&format!(
                "[[attention.rules]]\nmatch.agent='audit'\nnotify=['{event}']"
            ))
            .notify("audit", "failed", || n += 1);
            n
        }),
        [0, 1]
    )
}
fn servers(s: &str) -> Vec<String> {
    let mut out = vec![];
    bots(s)
        .attach_servers(&bot(), &["search".into(), "docs".into()], |v| {
            out.push(v.to_string())
        })
        .unwrap();
    out
}
#[test]
// effect-witness: SET-BOTS-BOT-HOST-MCP-SERVERS
fn host_catalog() {
    assert_eq!(
        [false, true]
            .map(|b| servers(&format!("mcp.per_agent_enablement.claude.search={b}")).len()),
        [0, 1]
    )
}
#[test]
// effect-witness: SET-BOTS-BOT-TOOL-SERVERS
fn tool_scope() {
    assert_eq!(
        ["docs", "unknown"]
            .map(|v| servers(&format!("mcp.per_agent_enablement.claude.{v}=true")).len()),
        [1, 0]
    )
}
fn templates(s: &str) -> Vec<String> {
    Bots::resolved(toml::from_str(&format!("[bots]\n{s}")).unwrap())
        .templates(Owner, &bot())
        .unwrap()
}
fn next(s: &str, after: i64) -> i64 {
    let text = templates(s).pop().unwrap();
    let rule = Rule::parse(&text).unwrap();
    let tz = rule.meta().timezone.as_deref().unwrap();
    let day0 = vibe_agents::automations::Schedule::parse("0 0 2 1 *", tz)
        .unwrap()
        .next(0)
        .unwrap()
        - 86400;
    rule.schedule().unwrap().next(day0 + after).unwrap() - day0
}
#[test]
// effect-witness: SET-BOTS-BOT-PROACTIVE-SCAN-ENABLED
fn scan() {
    assert_eq!(
        [false, true].map(|b| templates(&format!("bot_proactive_scan_enabled={b}")).len()),
        [0, 1]
    )
}
#[test]
// effect-witness: SET-BOTS-BOT-PROACTIVE-SCAN-CADENCE
fn cadence() {
    assert_eq!(
        ["every 4 hours", "twice daily"].map(|v| next(
            &format!(
                "bot_proactive_scan_enabled=true\nbot_memory_upkeep_enabled=false\nbot_proactive_scan_cadence='{v}'"
            ),
            28800
        )),
        [43200, 46800]
    )
}
#[test]
// effect-witness: SET-BOTS-BOT-PROACTIVE-SCAN-WEEKDAYS
fn weekdays() {
    assert_eq!(
        [true, false].map(|v| next(
            &format!(
                "bot_proactive_scan_enabled=true\nbot_memory_upkeep_enabled=false\nbot_proactive_scan_weekdays={v}"
            ),
            172800
        )),
        [374400, 201600]
    )
}
#[test]
// effect-witness: SET-BOTS-BOT-PROACTIVE-SCAN-FOCUS
fn focus() {
    assert_eq!(
        ["tests", "style"].map(|v| {
            let text = templates(&format!(
                "bot_proactive_scan_enabled=true\nbot_memory_upkeep_enabled=false\nbot_proactive_scan_focus='{v}'"
            ))
            .pop()
            .unwrap();
            let mut h = install(&text);
            h.manual(Owner, "audit-scan").unwrap();
            let mut prompt = String::new();
            h.dispatch(
                "audit-scan",
                &text,
                true,
                |_, _| Ok(()),
                |_, _, r, g, _| {
                    prompt = r.prompt().into();
                    g.accept()
                },
            )
            .unwrap();
            prompt
        }),
        ["Read-only scan: tests", "Read-only scan: style"]
    )
}
#[test]
// effect-witness: SET-BOTS-BOT-MEMORY-UPKEEP-ENABLED
fn upkeep() {
    assert_eq!(
        [false, true].map(|b| templates(&format!("bot_memory_upkeep_enabled={b}")).len()),
        [0, 1]
    )
}
#[test]
// effect-witness: SET-BOTS-BOT-MEMORY-UPKEEP-SCHEDULE
fn upkeep_clock() {
    assert_eq!(
        ["03:00", "09:30"].map(|v| next(
            &format!(
                "bot_memory_upkeep_enabled=true\nbot_memory_upkeep_schedule={{frequency='daily',time='{v}'}}"
            ),
            0
        )),
        [10800, 34200]
    );
}
#[test]
fn structured_draft() {
    let source = draft(
        "schedule={cadence='daily',timezone='UTC',grace_minutes=7}\nprecheck={command='ok',timeout_seconds=5}\nrun_target={project_id='p',host='remote'}\ntracker_source={provider='forge'}\nworkspace_mode={mode='existing'}\nbot_target={bot_id='audit'}\nsetup_decision='inherit'",
    );
    let rule = Rule::parse(&source).unwrap();
    assert!(rule.meta().enabled);
    assert_eq!(rule.meta().grace_minutes, 7);
    assert_eq!(rule.meta().timeout, Some(5));
    assert_eq!(
        rule.details("target").unwrap()["host"].as_str(),
        Some("remote")
    );
    assert!(rule.local_launch().is_err());
    assert!(dispatch("setup_decision='inherit'").is_some());
    assert_eq!(templates("").len(), 0);
    assert_eq!(
        templates("bot_proactive_scan_enabled=true\nbot_memory_upkeep_enabled=true").len(),
        2
    );
}
#[test]
// effect-witness: SET-BOTS-BOT-PAUSED
fn sleep_holds_delivery() {
    let prefs = bots("");
    assert_eq!(
        [false, true].map(|sleep| {
            let mut h = home();
            if sleep {
                h.sleep(Owner).unwrap()
            }
            let mut queue = Default::default();
            let receipt = prefs.submit(&mut h, "now", false, false, &mut queue);
            (receipt, h.thread.messages.len(), queue.pop_front())
        }),
        [
            (Ok(()), 1, None),
            (Err("bot sleeping"), 0, Some("hi".into()))
        ]
    );
}
