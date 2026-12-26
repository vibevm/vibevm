#![deny(unsafe_code)]
use super::*;
use crate::commands::workspace_tui::prefs_effects_tests::World;

// witness: SET-AUTOMATIONS-AGENT-AND-ARGS SET-AUTOMATIONS-REUSE-SESSION
// witness: SET-AUTOMATIONS-SCHEDULE SET-AUTOMATIONS-WORKSPACE-MODE SET-AUTOMATIONS-PRECHECK
#[test]
fn layered_draft_and_local_launch() {
    use crate::{
        cli::{AgentModeArg, PrefsArgs, PrefsSetArgs, PrefsSubcommand},
        commands::prefs,
        output,
    };
    World::run(|w| {
        w.set("automations.reuse_session", false);
        w.set("automations.schedule", "{cadence='daily', timezone='UTC'}");
        w.set(
            "automations.agent_and_args",
            "{agent='codex', extra_args='--model \"demo model\"'}",
        );
        w.set(
            "automations.precheck",
            "{command='exit 0', timeout_seconds=5}",
        );
        let ctx = output::Context::from_flags(true, false, None, false, AgentModeArg::Auto);
        for (key, value) in [
            ("reuse_session", "true"),
            ("workspace_mode", "{mode='worktree'}"),
        ] {
            prefs::run(
                &ctx,
                PrefsArgs {
                    command: Some(PrefsSubcommand::Set(PrefsSetArgs {
                        key: format!("agents.automations.{key}"),
                        value: value.into(),
                        layer: Some("L3".into()),
                        path: w.0.clone(),
                    })),
                },
                true,
            )
            .unwrap();
        }
        let text = defaults(&w.0)
            .draft(Caller::Owner, "example", "Do it")
            .unwrap();
        let rule = Rule::parse(&text).unwrap();
        assert_eq!(rule.meta().schedule.as_deref(), Some("daily"));
        assert_eq!(rule.meta().precheck.as_deref(), Some("exit 0"));
        let dir = w.0.join(".vibe/agents/automations");
        std::fs::create_dir_all(&dir).unwrap();
        save_draft(&dir, &text).unwrap();
        let mut v = StateView::default();
        v.load(&w.0, UiLang::En);
        let args = manual(&mut v.rows[0], UiLang::En, &w.0).unwrap();
        assert!(args.windows(2).any(|p| p == ["--from", "HEAD"]));
        assert!(
            args.windows(2)
                .any(|p| p == ["--extra-arg=--model", "--extra-arg=demo model"])
        );
        assert!(args.iter().any(|a| a.starts_with("--reuse-session=")));
    });
}
#[test]
fn user_and_workspace_rules_keep_distinct_trust() {
    World::run(|w| {
        let dirs = directories(&w.0);
        assert_eq!(dirs.len(), 2);
        for (dir, user) in &dirs {
            std::fs::create_dir_all(dir).unwrap();
            let text = Defaults::default()
                .draft(
                    Caller::Owner,
                    "same",
                    if *user {
                        "user prompt"
                    } else {
                        "workspace prompt"
                    },
                )
                .unwrap();
            save_draft(dir, &text).unwrap();
        }
        let mut v = StateView::default();
        v.load(&w.0, UiLang::En);
        assert_eq!(v.rows.len(), 2);
        for row in &mut v.rows {
            let args = manual(row, UiLang::En, &w.0).unwrap();
            assert!(args.windows(2).any(|p| p == ["--from", "current"]));
            assert!(args.iter().any(|a| a.contains(&row.prompt)));
            std::fs::write(&row.path, format!("{} ", row.source)).unwrap();
            assert_eq!(
                manual(row, UiLang::En, &w.0).unwrap_err(),
                changed(UiLang::En)
            );
        }
    });
}
#[test]
fn precheck_failure_stops_handoff() {
    World::run(|w| {
        let dir = w.0.join(".vibe/agents/automations");
        std::fs::create_dir_all(&dir).unwrap();
        save_draft(
            &dir,
            "+++\nname='test'\nagent='codex'\non=['pr.opened']\nprecheck='exit 1'\n+++\nTest",
        )
        .unwrap();
        let mut v = StateView::default();
        v.load(&w.0, UiLang::En);
        assert_eq!(
            manual(&mut v.rows[0], UiLang::En, &w.0).unwrap_err(),
            "precheck failed"
        );
    });
}
