#![deny(unsafe_code)]
use super::*;
fn sidebar(raw: &str) -> Sidebar {
    let mut s = Sidebar::default();
    let mut layers = vibe_settings::loader::LayeredRaw::new();
    layers.l1 = toml::from_str(&format!("[agents.workspaces]\n{raw}")).unwrap();
    let resolved = vibe_settings::agents::AgentSettings::resolve_checked(&layers).unwrap();
    s.configure(&resolved.values);
    s
}
fn filter(key: &str, origin: &str) {
    let mut m = tests_views::model(2, false);
    let n = &mut m.nodes[1];
    n.branch = Some("main".into());
    n.detached = origin == "detached";
    let path = n.key.path.clone();
    let f = |on| {
        let mut s = sidebar(&format!("{key}={on}"));
        s.default_branch(Some("main".into()));
        s.sleeping.insert(path.clone());
        s.facts.insert(
            path.clone(),
            settings::Facts {
                origin: Some(origin.into()),
                other_device: origin == "remote",
                ..Default::default()
            },
        );
        s.ordered(&m, &[0, 1])
    };
    assert_eq!(f(false), [0, 1]);
    assert_eq!(f(true), [0]);
}
fn card(raw: &str) -> String {
    let mut config = raw.to_owned();
    if !raw.contains("group_by") {
        config.push_str("\ngroup_by='none'");
    }
    if !raw.contains("card_properties") {
        config.push_str("\ncard_properties=['status','unread','inline-agents']");
    }
    let mut s = sidebar(&config);
    let mut m = tests_views::model(1, false);
    let n = &mut m.nodes[0];
    n.branch = Some("topic".into());
    s.marks.insert(
        n.key.path.clone(),
        Agent {
            mark: "provider".into(),
            ..Default::default()
        },
    );
    s.facts.insert(
        n.key.path.clone(),
        settings::Facts {
            model: Some("model-x".into()),
            ..Default::default()
        },
    );
    s.title(n, "Title".into(), UiLang::En)
}

#[test]
// effect-witness: SET-WORKSPACES-HIDE-AUTOMATION-GENERATED
fn hide_automation_generated() {
    filter("hide_automation_generated", "automation");
}

#[test]
// effect-witness: SET-WORKSPACES-HIDE-BOT-CREATED
fn hide_bot_created() {
    filter("hide_bot_created", "bot");
}

#[test]
// effect-witness: SET-WORKSPACES-HIDE-CLI-CREATED
fn hide_cli_created() {
    filter("hide_cli_created", "cli");
}

#[test]
// effect-witness: SET-WORKSPACES-HIDE-OTHER-DEVICES
fn hide_other_devices() {
    filter("hide_other_devices", "remote");
}

#[test]
// effect-witness: SET-WORKSPACES-HIDE-DEFAULT-BRANCH
fn hide_default_branch() {
    filter("hide_default_branch", "default");
}

#[test]
// effect-witness: SET-WORKSPACES-HIDE-DETACHED-HEAD
fn hide_detached_head() {
    filter("hide_detached_head", "detached");
}

#[test]
// effect-witness: SET-WORKSPACES-HIDE-SLEEPING
fn hide_sleeping() {
    filter("hide_sleeping", "sleep");
}

#[test]
// effect-witness: SET-WORKSPACES-SORT-BY
fn sort_by() {
    let mut m = tests_views::model(2, false);
    m.nodes[0].label = "z".into();
    let f = |v: &str| {
        let mut s = sidebar(&format!("sort_by='{v}'"));
        s.rank(&m, false, 0);
        s.ordered(&m, &[0, 1])
    };
    assert_eq!(f("manual"), [0, 1]);
    assert_eq!(f("name"), [1, 0]);
}

#[test]
// effect-witness: SET-WORKSPACES-GROUP-BY
fn group_by() {
    assert_eq!(card("group_by='none'"), "Title");
    assert_eq!(card("group_by='project'"), "repo · Title");
}

#[test]
// effect-witness: SET-WORKSPACES-INLINE-AGENT-DETAIL
fn inline_agent_detail() {
    assert_eq!(card("inline_agent_detail='compact'"), "Title");
    assert_eq!(card("inline_agent_detail='full'"), "Title · provider");
}

#[test]
// effect-witness: SET-WORKSPACES-SHOW-AGENT-MODELS
fn show_agent_models() {
    assert_eq!(card("show_agent_models=false"), "Title");
    assert_eq!(card("show_agent_models=true"), "Title · model-x");
}

#[test]
// effect-witness: SET-WORKSPACES-CARD-PROPERTIES
fn card_properties() {
    assert_eq!(card("card_properties=['status','unread']"), "Title");
    assert_eq!(
        card("card_properties=['status','unread','branch']"),
        "Title · topic"
    );
}

#[test]
// effect-witness: SET-WORKSPACES-CARD-TEMPLATE
fn card_template() {
    assert_eq!(card("card_template={}"), "Title");
    assert_eq!(
        card(
            r#"card_template={version=1,facts_version=1,root={element='Text',props={text='Custom'}}}"#
        ),
        "Custom"
    );
}

#[test]
// effect-witness: SET-WORKSPACES-SKIP-DELETE-CONFIRM
fn skip_delete_confirm() {
    let m = tests_views::model(2, false);
    assert!(!sidebar("skip_delete_confirm=false").fast_remove(&m, Some(1)));
    let s = sidebar("skip_delete_confirm=true");
    assert!(s.fast_remove(&m, Some(1)));
    assert!(!s.fast_remove(&m, Some(0)));
}

#[test]
fn live_origins_and_model() {
    use vibe_agents::{PaneOwner, StatusEngine, WorkspaceRef};
    let m = tests_views::model(1, false);
    let n = &m.nodes[0];
    for (kind, key) in [
        ("automation", "hide_automation_generated"),
        ("bot", "hide_bot_created"),
        ("cli", "hide_cli_created"),
        ("worker", "hide_cli_created"),
    ] {
        let mut engine = StatusEngine::default();
        engine.register(
            PaneOwner {
                id: format!("{kind}-1").into(),
                workspace: WorkspaceRef {
                    host: "local".into(),
                    worktree_id: n.key.path.to_str().unwrap().into(),
                },
                provider: None,
                pid: None,
                session_id: None,
                launch_token: "token".into(),
                structured: false,
                local: true,
            },
            1,
        );
        let mut rows = engine.snapshot().rows;
        rows[0].lead.details.model = Some("demo".into());
        let mut s = sidebar(&format!("{key}=true"));
        s.refresh_facts(&m, &rows);
        assert_eq!(s.visible(n), kind == "worker");
        assert_eq!(s.facts[&n.key.path].model.as_deref(), Some("demo"));
        assert_eq!(s.facts[&n.key.path].origin.as_deref(), Some(kind));
    }
}
#[test]
fn registered_order_choices() {
    let mut s = Sidebar::default();
    s.configure(
        &toml::from_str("workspaces.sort_by='project'\nworkspaces.group_by='pr-status'").unwrap(),
    );
    assert!(s.sort == Sort::Project && s.group == Group::PrStatus);
}
