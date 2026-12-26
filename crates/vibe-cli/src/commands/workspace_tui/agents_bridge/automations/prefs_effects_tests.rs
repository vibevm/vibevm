#![deny(unsafe_code)]
use super::*;
use crate::commands::workspace_tui::prefs_effects_tests::World;
use std::fs;
use vibe_agents::automations::Events;

// Keep the first product save as a conflicting tracked layer for the second.
// A Personal key must still follow the host even when L2 has a valid record.
fn pair(key: &str, values: [&str; 2], mut observe: impl FnMut(&World, usize, &Defaults)) {
    World::run(|w| {
        let dir = w.0.join(".vibe");
        fs::create_dir_all(&dir).unwrap();
        for (i, value) in values.into_iter().enumerate() {
            w.set(&format!("automations.{key}"), value);
            observe(&w, i, &defaults(&w.0));
            if i == 0 {
                let host = vibe_core::settings::settings_dir().unwrap();
                fs::copy(host.join("settings.toml"), dir.join("settings.toml")).unwrap();
            }
        }
    });
}

fn rule(d: &Defaults) -> Rule {
    Rule::parse(&d.draft(Caller::Owner, "review", "Review changes").unwrap()).unwrap()
}

fn launch(w: &World, d: &Defaults) -> Result<Vec<String>, &'static str> {
    let dir = w.0.join(".vibe/agents/automations");
    fs::create_dir_all(&dir).unwrap();
    let name = match d.initial_name() {
        s if s.is_empty() => "review".to_owned(),
        s => s,
    };
    save_draft(
        &dir,
        &d.draft(Caller::Owner, &name, "Review changes").unwrap(),
    )
    .unwrap();
    let mut view = StateView::default();
    view.load(&w.0, UiLang::En);
    assert_eq!(view.count(), 1);
    let result = manual(&mut view.rows[0], UiLang::En, &w.0);
    fs::remove_file(&view.rows[0].path).unwrap();
    result
}

// witness: SET-AUTOMATIONS-AGENT-AND-ARGS
#[test]
fn agent_arguments_reach_launch() {
    pair(
        "agent_and_args",
        [
            "{agent='codex',surface='terminal',extra_args='--model alpha'}",
            "{agent='codex',surface='terminal',extra_args='--model beta'}",
        ],
        |w, i, d| {
            let args = launch(w, d).unwrap();
            assert!(args.windows(2).any(|p| p == ["--agent", "codex"]));
            assert!(args.windows(2).any(|p| p
                == [
                    "--extra-arg=--model",
                    ["--extra-arg=alpha", "--extra-arg=beta"][i]
                ]));
        },
    );
}

// witness: SET-AUTOMATIONS-ENABLED
#[test]
fn enabled_controls_event_dispatch() {
    pair("enabled", ["true", "false"], |_, i, d| {
        let r = rule(d);
        let mut lane = Lane::default();
        let (id, _) = lane.enqueue(Caller::Owner, Cause::Event).unwrap();
        let result = lane.dispatch(
            &r,
            &r.trust(Caller::Owner).unwrap(),
            true,
            |_, _| unreachable!(),
            |_, _, _, gate| gate.accept(),
        );
        assert_eq!(result, [Ok(id), Err("disabled")][i]);
    });
}

// witness: SET-AUTOMATIONS-PRECHECK
#[test]
fn precheck_gates_handoff() {
    pair(
        "precheck",
        [
            "{command='exit 0',timeout_seconds=10}",
            "{command='exit 1',timeout_seconds=10}",
        ],
        |w, i, d| {
            assert_eq!(launch(w, d).err(), [None, Some("precheck failed")][i]);
        },
    );
}

// witness: SET-AUTOMATIONS-REUSE-SESSION
#[test]
fn reuse_adds_session_argument() {
    pair("reuse_session", ["false", "true"], |w, i, d| {
        assert_eq!(
            launch(w, d)
                .unwrap()
                .iter()
                .any(|a| a.starts_with("--reuse-session=")),
            i == 1
        );
    });
}

// witness: SET-AUTOMATIONS-SCHEDULE
#[test]
fn schedule_changes_next_occurrence() {
    pair(
        "schedule",
        [
            "{cadence='daily',timezone='UTC'}",
            "{cadence='hourly',timezone='UTC'}",
        ],
        |_, i, d| {
            let midnight = 1_704_067_200; // 2024-01-01 UTC
            assert_eq!(
                rule(d).schedule().unwrap().next(midnight + 60),
                Some(midnight + [9, 1][i] * 3600)
            );
        },
    );
}

// witness: SET-AUTOMATIONS-SETUP-DECISION
#[test]
fn unapproved_setup_requires_dispatch() {
    pair("setup_decision", ["skip", "run"], |w, i, d| {
        assert_eq!(
            launch(w, d).err(),
            [None, Some("Setup requires owner host dispatch")][i]
        );
    });
}

// witness: SET-AUTOMATIONS-WORKSPACE-MODE
#[test]
fn workspace_selects_launch_base() {
    pair(
        "workspace_mode",
        [
            "{mode='existing'}",
            "{mode='new per run',base_branch='stable'}",
        ],
        |w, i, d| {
            assert!(
                launch(w, d)
                    .unwrap()
                    .windows(2)
                    .any(|p| p == ["--from", ["current", "stable"][i]])
            );
        },
    );
}

// witness: SET-AUTOMATIONS-BOT-TARGET
#[test]
fn bot_change_invalidates_rule_approval() {
    let mut receipt = None;
    pair(
        "bot_target",
        [
            "{bot_id='build',conversation_mode='new',results_to='none',reply_trigger=false}",
            "{bot_id='review',conversation_mode='new',results_to='none',reply_trigger=false}",
        ],
        |_, i, d| {
            let r = rule(d);
            assert_eq!(r.meta().bot.as_deref(), Some(["build", "review"][i]));
            assert_eq!(r.local_launch(), Err("Target requires owner host dispatch"));
            assert_eq!(
                r.trusted(receipt.get_or_insert_with(|| r.trust(Caller::Owner).unwrap())),
                i == 0
            );
        },
    );
}

// witness: SET-AUTOMATIONS-RUN-TARGET
#[test]
fn remote_target_blocks_local_handoff() {
    pair(
        "run_target",
        ["{host_id='local'}", "{host_id='ssh'}"],
        |w, i, d| {
            assert_eq!(
                launch(w, d).err(),
                [None, Some("Target requires owner host dispatch")][i]
            );
        },
    );
}

// witness: SET-AUTOMATIONS-TRACKER-SOURCE
#[test]
fn tracker_filters_incoming_events() {
    pair(
        "tracker_source",
        [
            "{provider='github',project_id='team',host_id='local',repo_id='docs',identity='team/docs',account='owner'}",
            "{provider='gitlab',project_id='team',host_id='local',repo_id='docs',identity='team/docs',account='owner'}",
        ],
        |_, i, d| {
            for (j, subject) in ["github:12", "gitlab:12"].into_iter().enumerate() {
                let result = Events::default().record(&rule(d), "pr.opened", subject, "{}", true);
                assert_eq!(
                    result,
                    if i == j {
                        Ok(())
                    } else {
                        Err("different tracker")
                    }
                );
            }
        },
    );
}

// witness: SET-AUTOMATIONS-NAME
#[test]
fn initial_name_labels_launch_origin() {
    pair("name", ["build", "review"], |w, i, d| {
        let label = ["auto · build\n", "auto · review\n"][i];
        assert!(
            launch(w, d)
                .unwrap()
                .windows(2)
                .any(|p| p[0] == "--prompt" && p[1].starts_with(label))
        );
    });
}

// witness: SET-AUTOMATIONS-PROMPT
#[test]
fn prompt_replaces_draft_placeholder() {
    pair("prompt", ["Check docs", "Check tests"], |w, i, d| {
        assert!(launch(w, d).unwrap().windows(2).any(|p| {
            p[0] == "--prompt"
                && p[1]
                    .trim_end()
                    .ends_with(["\nCheck docs", "\nCheck tests"][i])
        }));
    });
}
