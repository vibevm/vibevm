#![deny(unsafe_code)]
use vibe_agents::{
    automations::{Caller::Owner, Cause, Lane, Rule, preferences::Defaults},
    bots::{Bot, preferences::Bots},
};

use std::{fs, path::PathBuf, process::Command};
use vibe_settings::{agents::AgentSettings, loader::LayeredRaw};

struct Prefs(tempfile::TempDir);
impl Prefs {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("project")).unwrap();
        Self(root)
    }
    fn host(&self) -> PathBuf {
        self.0.path().join("settings/settings.toml")
    }
    fn save(&self, key: &str, value: &str) {
        let root = self.0.path();
        let out = Command::new(env!("CARGO_BIN_EXE_vibe"))
            .args(["prefs", "set", &format!("agents.{key}"), value])
            .current_dir(root.join("project"))
            .env("HOME", root)
            .env("USERPROFILE", root)
            .env("XDG_CONFIG_HOME", root.join("config"))
            .env("VIBE_SETTINGS", root.join("settings"))
            .env("VIBE_NO_DEFAULT_REGISTRY", "1")
            .env_remove("VIBE_AGENT_SESSION")
            .env_remove("VIBE_AGENT_TOKEN")
            .env_remove("VIBE_BOT_ID")
            .output()
            .unwrap();
        assert!(out.status.success(), "{key}={value}: {out:?}");
    }
    fn resolved(&self) -> toml::Table {
        let layer = |p: PathBuf| match fs::read_to_string(p) {
            Ok(text) => toml::from_str(&text).unwrap(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Default::default(),
            Err(e) => panic!("{e}"),
        };
        AgentSettings::resolve(&LayeredRaw {
            l1: layer(self.host()),
            l3: layer(self.0.path().join("project/.vibe/settings.local.toml")),
            ..Default::default()
        })
        .unwrap()
        .values
    }
}

fn draft(p: &Prefs, key: &str, value: &str) -> Rule {
    p.save(&format!("automations.{key}"), value);
    let defaults: Defaults =
        vibe_agents::sessions::history::agents_at(&p.host()).unwrap()["automations"]
            .clone()
            .try_into()
            .unwrap();
    let name = defaults.initial_name();
    let text = defaults
        .draft(
            Owner,
            if name.is_empty() { "rule" } else { &name },
            "fallback",
        )
        .unwrap();
    Rule::parse(&text).unwrap()
}

#[test]
fn automation_admission() {
    let local = |key, yes, alternative| {
        let p = Prefs::new();
        assert!(draft(&p, key, yes).local_launch().is_ok(), "{key}");
        assert!(draft(&p, key, alternative).local_launch().is_ok(), "{key}");
    };
    // SET-AUTOMATIONS-AGENT-AND-ARGS
    local(
        "agent_and_args",
        "{agent='claude',args=[]}",
        "{agent='claude',args=['--verbose']}",
    );
    // SET-AUTOMATIONS-REUSE-SESSION
    local("reuse_session", "false", "true");
    // SET-AUTOMATIONS-SETUP-DECISION
    let p = Prefs::new();
    assert!(draft(&p, "setup_decision", "skip").local_launch().is_ok());
    assert!(draft(&p, "setup_decision", "run").local_launch().is_err());
    // SET-AUTOMATIONS-WORKSPACE-MODE
    local(
        "workspace_mode",
        "{mode='existing'}",
        "{mode='new per run'}",
    );
}

#[test]
fn scheduled_runs() {
    let p = Prefs::new();
    for (hour, expected) in [(1, true), (2, false)] {
        let rule = draft(
            &p,
            "schedule",
            &format!("{{cron='0 {hour} * * *',timezone='UTC'}}"),
        );
        // SET-AUTOMATIONS-SCHEDULE
        assert_eq!(rule.schedule().unwrap().matches(3600), expected);
    }
    for enabled in [true, false] {
        let rule = draft(&p, "enabled", &enabled.to_string());
        let mut lane = Lane::default();
        lane.enqueue(Owner, Cause::Scheduled).unwrap();
        let result = lane.dispatch(
            &rule,
            &rule.trust(Owner).unwrap(),
            true,
            |_, _| unreachable!(),
            |_, _, _, gate| gate.accept(),
        );
        // SET-AUTOMATIONS-ENABLED
        assert_eq!(result, if enabled { Ok(1) } else { Err("disabled") });
    }
}

#[test]
fn precheck_dispatch() {
    let p = Prefs::new();
    for seconds in [3, 20] {
        let rule = draft(
            &p,
            "precheck",
            &format!("{{command='check',timeout_seconds={seconds}}}"),
        );
        let mut lane = Lane::default();
        lane.enqueue(Owner, Cause::Manual).unwrap();
        let mut checked = None;
        lane.dispatch(
            &rule,
            &rule.trust(Owner).unwrap(),
            true,
            |cmd, timeout| {
                assert_eq!(cmd, "check");
                checked = timeout;
                Ok(())
            },
            |_, _, _, gate| gate.accept(),
        )
        .unwrap();
        // SET-AUTOMATIONS-PRECHECK
        assert_eq!(checked, Some(seconds));
    }
}

#[test]
fn rule_identity() {
    let p = Prefs::new();
    for name in ["Daily review", "Build check"] {
        let rule = draft(&p, "name", name);
        // SET-AUTOMATIONS-NAME
        assert_eq!(
            rule.origin(false),
            format!("auto · {}", name.replace(' ', ""))
        );
    }
}

fn dispatch(key: &str, value: &str, verify: impl FnOnce(&Rule)) {
    let rule = draft(&Prefs::new(), key, value);
    let mut lane = Lane::default();
    lane.enqueue(Owner, Cause::Manual).unwrap();
    lane.dispatch(
        &rule,
        &rule.trust(Owner).unwrap(),
        true,
        |_, _| unreachable!(),
        |_, _, plan, gate| {
            verify(plan);
            gate.accept()
        },
    )
    .unwrap();
}
#[test]
fn dispatch_payload() {
    for text in ["Review changes", "Check the build"] {
        dispatch("prompt", text, |r| {
            // SET-AUTOMATIONS-PROMPT
            assert_eq!(r.prompt().trim(), text);
        });
    }
    for id in ["alpha", "beta"] {
        dispatch(
            "bot_target",
            &format!("{{bot_id='{id}',mode='new'}}"),
            |r| {
                // SET-AUTOMATIONS-BOT-TARGET
                assert_eq!(r.meta().bot.as_deref(), Some(id));
                assert!(r.local_launch().is_err());
            },
        );
        dispatch(
            "run_target",
            &format!("{{project_id='{id}',host_id='local'}}"),
            |r| {
                // SET-AUTOMATIONS-RUN-TARGET
                assert_eq!(r.meta().target.as_deref(), Some(id));
                assert!(r.local_launch().is_err());
            },
        );
    }
    for provider in ["github", "gitlab"] {
        dispatch(
            "tracker_source",
            &format!("{{provider='{provider}',project_id='lib'}}"),
            |r| {
                // SET-AUTOMATIONS-TRACKER-SOURCE
                assert_eq!(r.meta().tracker.as_deref(), Some(provider));
            },
        );
    }
}

fn bot() -> Bot {
    Bot::parse(
        "+++\nname='review'\nagent='claude'\n+++\nInspect changes",
        true,
    )
    .unwrap()
}

#[test]
fn bot_permissions_and_skills() {
    let p = Prefs::new();
    for (mode, allow) in [("ask", false), ("accept-edits", true)] {
        p.save("bots.bot_permissions", mode);
        // SET-BOTS-BOT-PERMISSIONS
        assert_eq!(
            Bots::resolved(p.resolved())
                .admit(&bot(), true, "edit")
                .is_ok(),
            allow
        );
    }
    for project in ["a", "b"] {
        p.save("bots.bot_skill_projects", &format!("['{project}']"));
        let mut imports = vec![];
        Bots::resolved(p.resolved())
            .import_skills(&["a".into(), "b".into()], |id| imports.push(id.to_owned()))
            .unwrap();
        // SET-BOTS-BOT-SKILL-PROJECTS
        assert_eq!(imports, [project]);
    }
}

#[test]
fn bot_templates() {
    let p = Prefs::new();
    assert!(
        Bots::resolved(p.resolved())
            .templates(Owner, &bot())
            .unwrap()
            .is_empty()
    );
    p.save("bots.bot_proactive_scan_enabled", "true");
    p.save("bots.bot_memory_upkeep_enabled", "true");
    let due = |key: &str, value: &str, index: usize, time| {
        p.save(&format!("bots.{key}"), value);
        let templates = Bots::resolved(p.resolved())
            .templates(Owner, &bot())
            .unwrap();
        let rule = Rule::parse(&templates[index]).unwrap();
        let tz = rule.meta().timezone.as_deref().unwrap();
        let day0 = vibe_agents::automations::Schedule::parse("0 0 2 1 *", tz)
            .unwrap()
            .next(0)
            .unwrap()
            - 86400;
        rule.schedule().unwrap().matches(day0 + time)
    };
    // Unix epoch starts Thursday, so day two is Saturday.
    for (value, expected) in [("mornings", false), ("twice daily", true)] {
        // SET-BOTS-BOT-PROACTIVE-SCAN-CADENCE
        assert_eq!(
            due("bot_proactive_scan_cadence", value, 0, 13 * 3600),
            expected
        );
    }
    for weekdays in [true, false] {
        // SET-BOTS-BOT-PROACTIVE-SCAN-WEEKDAYS
        assert_eq!(
            due(
                "bot_proactive_scan_weekdays",
                &weekdays.to_string(),
                0,
                56 * 3600
            ),
            !weekdays
        );
    }
    for (frequency, expected) in [("daily", true), ("weekly", false)] {
        // SET-BOTS-BOT-MEMORY-UPKEEP-SCHEDULE
        assert_eq!(
            due(
                "bot_memory_upkeep_schedule",
                &format!("{{frequency='{frequency}',time='03:30'}}"),
                1,
                12600
            ),
            expected
        );
    }
}

#[test]
fn bot_creation() {
    let p = Prefs::new();
    let root = p.0.path();
    if std::env::var_os("BOT_CREATE_CHILD").is_none() {
        let out = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "bot_creation", "--nocapture"])
            .env("BOT_CREATE_CHILD", "1")
            .env("VIBE_SETTINGS", root.join("settings"))
            .env("HOME", root)
            .env("USERPROFILE", root)
            .env("XDG_CONFIG_HOME", root.join("config"))
            .current_dir(root)
            .output()
            .unwrap();
        assert!(
            out.status.success() && String::from_utf8_lossy(&out.stdout).contains("1 passed"),
            "{out:?}"
        );
        return;
    }
    let create = |name: &str| {
        let dir = tempfile::tempdir().unwrap();
        Bots::resolved(p.resolved())
            .create(Owner, dir.path(), "review", None, |_, _| true, |_| true)
            .unwrap();
        Bot::parse(
            &fs::read_to_string(dir.path().join(format!("{name}.md"))).unwrap(),
            true,
        )
        .unwrap()
    };
    p.save("bots.bot_name", "alpha");
    for agent in ["claude", "codex"] {
        p.save("bots.bot_agent_and_launch", &format!("{{agent='{agent}'}}"));
        // SET-BOTS-BOT-AGENT-AND-LAUNCH
        assert_eq!(create("alpha").definition().agent, agent);
    }
    for name in ["alpha", "beta"] {
        p.save("bots.bot_name", name);
        // SET-BOTS-BOT-NAME
        assert_eq!(create(name).definition().name, name);
    }
}
