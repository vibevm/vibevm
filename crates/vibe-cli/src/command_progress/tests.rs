use super::*;
use crate::cli::Cli;
use clap::{CommandFactory, Parser};
use std::sync::{Arc, Mutex};
use vibe_core::progress::{ProgressEvent, ProgressEventKind, ProgressObserver};

#[derive(Default)]
struct Recorder(Mutex<Vec<ProgressEvent>>);

impl ProgressObserver for Recorder {
    fn observe(&self, event: ProgressEvent) {
        self.0.lock().unwrap().push(event);
    }
}

fn parsed_policy(argv: &[&str], terminal_attached: bool) -> CommandPolicy {
    let cli = Cli::try_parse_from(argv)
        .unwrap_or_else(|error| panic!("parse {argv:?} for policy: {error}"));
    policy(&cli.command, terminal_attached)
}

#[test]
fn top_level_policy_inventory_matches_clap() {
    let mut actual = Cli::command()
        .get_subcommands()
        .filter(|command| !command.is_hide_set())
        .map(|command| command.get_name().to_string())
        .collect::<Vec<_>>();
    actual.sort();
    let expected = TOP_LEVEL_COMMANDS
        .iter()
        .map(|name| (*name).to_string())
        .collect::<Vec<_>>();
    assert_eq!(actual, expected);
}

#[test]
fn existing_roots_do_not_gain_duplicate_fallback_tasks() {
    for argv in [
        &["vibe", "install"][..],
        &["vibe", "install", "-g", "mcp:ai.lev/fpf-mcp"][..],
        &["vibe", "self", "install"][..],
        &["vibe", "self", "update"][..],
        &["vibe", "self", "reinstall"][..],
        &["vibe", "self", "gc", "--build"][..],
    ] {
        assert_eq!(parsed_policy(argv, true), CommandPolicy::ExistingRoot);
        assert_eq!(
            parsed_policy(argv, true).progress_mode(true, false),
            ProgressMode::Interactive
        );
    }
    // A global application install draws the step panel of PROP-065
    // `#display`: one named root, with bars on an interactive terminal.
    assert_eq!(
        parsed_policy(&["vibe", "install", "--global", "app:example"], true),
        CommandPolicy::InteractiveFallback("Command global install")
    );
    for argv in [
        &["vibe", "install", "--global", "app:example"][..],
        &["vibe", "update", "--global", "org.example/tool"][..],
    ] {
        let policy = parsed_policy(argv, true);
        assert_eq!(
            policy.progress_mode(true, false),
            ProgressMode::Interactive,
            "{argv:?}"
        );
        assert_eq!(
            policy.progress_mode(false, false),
            ProgressMode::Plain,
            "{argv:?}"
        );
        assert!(policy.fallback_label().is_some(), "{argv:?}");
    }
}

#[test]
fn files_pack_and_worktrees_have_distinct_progress_policies() {
    assert_eq!(
        parsed_policy(&["vibe", "files"], true),
        CommandPolicy::Interactive
    );
    assert_eq!(
        parsed_policy(&["vibe", "pkg", "pack", "."], true),
        CommandPolicy::FiniteFallback("Packing package")
    );
    assert_eq!(
        parsed_policy(&["vibe", "wt"], true),
        CommandPolicy::TerminalPassthrough
    );
}

#[test]
fn terminal_and_protocol_owners_get_no_generic_fallback() {
    for argv in [
        &["vibe", "mcp", "serve"][..],
        &["vibe", "doc", "serve"][..],
        &["vibe", "prefs", "ui"][..],
    ] {
        let policy = parsed_policy(argv, true);
        assert_eq!(policy.progress_mode(true, false), ProgressMode::Plain);
        assert_eq!(policy.fallback_label(), None, "{argv:?}");
    }
}

#[test]
fn only_finite_fallback_starts_and_terminalizes_a_generic_activity() {
    let recorder = Arc::new(Recorder::default());
    let progress = Progress::new(recorder.clone());
    for policy in [
        CommandPolicy::Interactive,
        CommandPolicy::PersistentProtocol,
        CommandPolicy::TerminalPassthrough,
        CommandPolicy::FastMetadata,
        CommandPolicy::SilentMetadata,
        CommandPolicy::ExistingRoot,
    ] {
        let activity = CommandActivity::start_with(&progress, policy);
        activity.complete(true);
    }
    assert!(recorder.0.lock().unwrap().is_empty());

    let activity = CommandActivity::start_with(
        &progress,
        CommandPolicy::FiniteFallback("Command bounded-work"),
    );
    activity.complete(false);
    let events = recorder.0.lock().unwrap();
    assert!(matches!(
        &events[0].kind,
        ProgressEventKind::Started { label, .. } if label == "Command bounded-work"
    ));
    assert!(matches!(
        &events[1].kind,
        ProgressEventKind::Failed { message, .. } if message == "command failed"
    ));
}

#[test]
fn fast_metadata_is_silent_while_passthrough_commands_allow_plain_stages() {
    for argv in [
        &["vibe", "extensions"][..],
        &["vibe", "self", "env"][..],
        &["vibe", "prefs", "list"][..],
        // PROP-074 `#USER-PROJECT-ROOT-GRAMMAR`: one directory chain and
        // one file at most — no phase worth a progress root.
        &["vibe", "user", "status"][..],
        // Local metadata stores whose answer is the whole output; a keyring
        // value may arrive on stdin, so nothing may draw beside either.
        &["vibe", "ai", "connections", "list"][..],
        &["vibe", "secrets", "list"][..],
    ] {
        let policy = parsed_policy(argv, true);
        assert_eq!(policy.progress_mode(true, false), ProgressMode::Disabled);
        assert_eq!(policy.fallback_label(), None, "{argv:?}");
    }
    for argv in [
        &["vibe", "term"][..],
        &["vibe", "frame"][..],
        &["vibe", "bin", "exec", "tool"][..],
        &["vibe", "trace"][..],
    ] {
        let policy = parsed_policy(argv, true);
        assert_eq!(policy.progress_mode(true, false), ProgressMode::Plain);
        assert_eq!(policy.fallback_label(), None, "{argv:?}");
    }
    assert_eq!(
        parsed_policy(&["vibe", "version"], true).progress_mode(true, false),
        ProgressMode::Disabled
    );
}

#[test]
fn contribute_policy_owns_terminal_without_progress_for_redirected_summaries() {
    for verb in ["contrib", "contribute"] {
        let argv = ["vibe", verb];
        assert_eq!(parsed_policy(&argv, true), CommandPolicy::Interactive);
        assert_eq!(parsed_policy(&argv, false), CommandPolicy::FastMetadata);
        assert_eq!(parsed_policy(&argv, true).fallback_label(), None);
        assert_eq!(parsed_policy(&argv, false).fallback_label(), None);
    }
}

#[test]
fn tree_and_doc_serve_special_cases_follow_actual_typed_flags() {
    assert_eq!(
        parsed_policy(&["vibe", "tree"], true),
        CommandPolicy::Interactive
    );
    assert_eq!(
        parsed_policy(&["vibe", "tree"], false),
        CommandPolicy::FiniteFallback("Command tree")
    );
    assert_eq!(
        parsed_policy(&["vibe", "tree", "--plain"], true),
        CommandPolicy::FiniteFallback("Command tree")
    );
    assert_eq!(
        parsed_policy(&["vibe", "tree", "--terminal"], true),
        CommandPolicy::TerminalPassthrough
    );
    assert_eq!(
        parsed_policy(&["vibe", "tree", "--terminal"], false),
        CommandPolicy::TerminalPassthrough
    );
    assert_eq!(
        parsed_policy(&["vibe", "tree", "--terminal", "--plain"], false),
        CommandPolicy::FiniteFallback("Command tree")
    );
    assert_eq!(
        parsed_policy(&["vibe", "doc", "serve", "--print-shell"], true),
        CommandPolicy::FiniteFallback("Command doc serve --print-shell")
    );
}

#[test]
fn finite_fallback_is_plain_and_uses_only_typed_safe_names() {
    assert_eq!(
        parsed_policy(&["vibe", "search", "token=do-not-copy"], true),
        CommandPolicy::FiniteFallback("Command search")
    );
    assert_eq!(
        parsed_policy(&["vibe", "search", "token=do-not-copy"], true).progress_mode(true, false),
        ProgressMode::Plain
    );
    assert_eq!(
        parsed_policy(&["vibe", "install"], true).progress_mode(true, false),
        ProgressMode::Interactive
    );
    assert_eq!(
        parsed_policy(&["vibe", "install"], true).progress_mode(false, false),
        ProgressMode::Plain
    );
    for argv in [
        &["vibe", "list"][..],
        &["vibe", "agentic", "explain"][..],
        &["vibe", "command"][..],
        &["vibe", "prefs", "set", "tree.palette", "dark"][..],
        &["vibe", "prefs", "migrate"][..],
        &["vibe", "requirements"][..],
        &["vibe", "friends", "org.example/package"][..],
        &["vibe", "tools"][..],
        &["vibe", "bin", "list"][..],
        &["vibe", "kit", "init"][..],
    ] {
        assert!(
            matches!(parsed_policy(argv, true), CommandPolicy::FiniteFallback(_)),
            "{argv:?}"
        );
    }
}

#[test]
fn documented_opt_out_accepts_only_truthy_values_and_overrides_verbose_rendering() {
    for value in ["1", "true", "TRUE", " yes ", "On"] {
        assert!(progress_disabled(false, Some(value)), "{value:?}");
    }
    for value in ["", "0", "false", "no", "off", "garbage"] {
        assert!(!progress_disabled(false, Some(value)), "{value:?}");
    }
    assert!(progress_disabled(true, None));
    assert_eq!(
        CommandPolicy::ExistingRoot.progress_mode(true, true),
        ProgressMode::Disabled
    );
}

#[test]
fn the_machine_format_comes_from_the_flag_then_the_environment() {
    assert!(machine_format(Some(ProgressFormat::Json), None));
    assert!(!machine_format(Some(ProgressFormat::Human), Some("json")));
    assert!(machine_format(None, Some(" JSON ")));
    assert!(!machine_format(None, Some("human")));
    assert!(!machine_format(None, None));
    let cli = Cli::try_parse_from(["vibe", "--progress-format", "json", "--json", "app", "list"])
        .unwrap();
    assert_eq!(cli.progress_format, Some(ProgressFormat::Json));
    let (ctx, _activity) = configure_context(
        Context::from_flags(false, true, None, false, crate::cli::AgentModeArg::Auto),
        &cli.command,
        false,
        Streams {
            stdout: false,
            stderr: false,
            stdin: false,
        },
        false,
        true,
    );
    assert!(ctx.is_machine_progress() && ctx.is_json());
}

#[test]
fn user_init_is_finite_but_status_is_metadata() {
    assert_eq!(
        parsed_policy(&["vibe", "user", "init"], false),
        CommandPolicy::FiniteFallback("Command user init")
    );
    assert_eq!(
        parsed_policy(&["vibe", "user", "status"], false),
        CommandPolicy::FastMetadata
    );
}

#[test]
fn telegram_policy_separates_remote_operations_from_local_output() {
    for args in [
        &["vibe", "tg", "status", "--check"][..],
        &["vibe", "tg", "spot", "pkg", "list", "repo"],
        &["vibe", "tg", "spot", "import", "repo", "access.zip"],
        &[
            "vibe",
            "tg",
            "spot",
            "export-access",
            "repo",
            "--post",
            "https://t.me/example",
        ],
    ] {
        assert_eq!(parsed_policy(args, true), CommandPolicy::ExistingRoot)
    }
    for args in [
        &["vibe", "tg", "social-link", "https://t.me/example"][..],
        &["vibe", "tg", "list"],
        &["vibe", "tg", "spot", "export-access", "repo", "access.zip"],
    ] {
        assert_eq!(parsed_policy(args, true), CommandPolicy::FastMetadata)
    }
}

#[test]
fn workflow_finite_task_observed() {
    let recorder = Arc::new(Recorder::default());
    let progress = Progress::new(recorder.clone());
    let policy = parsed_policy(&["vibe", "workflow", "diagnose"], true);
    CommandActivity::start_with(&progress, policy).complete(true);
    let events = recorder.0.lock().unwrap();
    assert!(
        matches!(&events[0].kind,ProgressEventKind::Started{label,..} if label=="Command workflow")
    );
    assert!(matches!(events[1].kind, ProgressEventKind::Finished { .. }));
}
