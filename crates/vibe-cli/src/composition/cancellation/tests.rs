use super::*;
use crate::cli::{AgentModeArg, Cli};
use crate::output::Context;
use clap::Parser;

fn route_for(argv: &[&str]) -> Option<StopRoute> {
    let cli = Cli::try_parse_from(argv).unwrap();
    stop_route(&cli.command)
}

#[test]
fn both_user_verbs_take_the_stop_source() {
    for verb in ["init", "status"] {
        assert_eq!(route_for(&["vibe", "user", verb]), Some(StopRoute::Token));
    }
}

#[test]
fn the_existing_commands_keep_their_decisions() {
    for argv in [
        &["vibe", "install"][..],
        &["vibe", "install", "-g", "app:example"],
        &["vibe", "update"],
        &["vibe", "dl"],
        &["vibe", "tool", "px", "exec", "--", "true"],
    ] {
        assert_eq!(route_for(argv), Some(StopRoute::Token), "{argv:?}");
    }
    assert_eq!(route_for(&["vibe", "update", "-g"]), Some(StopRoute::Steps));
    for verb in ["init", "list", "check", "version"] {
        assert_eq!(route_for(&["vibe", verb]), None);
    }
}

#[test]
fn the_application_verbs_take_the_stop_file_through_their_steps() {
    for argv in [
        ["vibe", "update", "-g", "org.example/x"],
        ["vibe", "uninstall", "-g", "org.example/x"],
        ["vibe", "app", "modify", "org.example/x"],
        ["vibe", "app", "import", "set.toml"],
    ] {
        assert_eq!(route_for(&argv), Some(StopRoute::Steps), "{argv:?}");
    }
    assert_eq!(
        route_for(&["vibe", "install", "-g", "org.example/x"]),
        Some(StopRoute::Token)
    );
    for verb in ["install", "update", "uninstall"] {
        assert_eq!(route_for(&["vibe", verb, "-g", "mcp:org.example/x"]), None);
    }
    assert_eq!(route_for(&["vibe", "uninstall", "org.example/x"]), None);
    let cli = Cli::try_parse_from(["vibe", "update", "-g", "org.example/x"]).unwrap();
    let ctx = Context::from_flags(false, false, None, false, AgentModeArg::Auto);
    assert!(for_command(&ctx, &cli.command, Some(PathBuf::from("/tmp/stop"))).is_ok());
}

#[test]
fn the_gate_diagnostic_names_the_supported_commands() {
    let cli = Cli::try_parse_from(["vibe", "list"]).unwrap();
    let ctx = Context::from_flags(false, false, None, false, AgentModeArg::Auto);
    let error = for_command(&ctx, &cli.command, Some(PathBuf::from("/tmp/stop")))
        .err()
        .expect("unsupported command refuses")
        .to_string();
    for named in [
        "project install/update",
        "app modify/import",
        "registry publish",
        "dl",
        "user init/status",
    ] {
        assert!(error.contains(named), "{error}");
    }
}

#[test]
fn a_supported_command_without_a_stop_file_still_gets_a_source() {
    let cli = Cli::try_parse_from(["vibe", "user", "status"]).unwrap();
    let ctx = Context::from_flags(false, false, None, false, AgentModeArg::Auto);
    assert!(for_command(&ctx, &cli.command, None).is_ok());
}
