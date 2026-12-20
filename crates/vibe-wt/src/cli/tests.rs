#![deny(unsafe_code)]
use super::*;
use crate::{WtEnv, display::DisplayPolicy};
use clap::CommandFactory;

#[test]
fn no_rustdoc_in_help_including_hidden_commands() {
    fn walk(cmd: &mut clap::Command) {
        for text in [cmd.render_help(), cmd.render_long_help()] {
            let text = text.to_string();
            assert!(
                !text.contains("```") && !text.contains("use clap::Parser"),
                "{text}"
            );
        }
        for child in cmd.get_subcommands_mut() {
            walk(child);
        }
    }
    let mut standalone = WtCli::command();
    standalone.build();
    walk(&mut standalone);
    // The host flattens WtCommand instead of importing the standalone parser's metadata.
    let mut embedded = WtCommand::augment_subcommands(clap::Command::new("wt").bin_name("vibe wt"));
    embedded.build();
    walk(&mut embedded);
}

#[test]
fn shell_consent_is_independent_of_hook_consent() {
    let args = WtCli::try_parse_from(["vwt", "-y", "shell", "install", "powershell"]).unwrap();
    assert!(args.yes);
    assert!(matches!(
        args.command,
        WtCommand::Shell(ShellArgs {
            action: ShellSubcommand::Install(ProfileArgs { apply: false, .. })
        })
    ));
    assert!(WtCli::try_parse_from(["vwt", "shell", "uninstall", "--apply", "--dry-run"]).is_err());
}

#[test]
fn policy_precedence_and_stream_redirection() {
    let mut cli = WtCli::try_parse_from(["vwt", "list"]).unwrap();
    let mut env = WtEnv::empty();
    assert_eq!(
        DisplayPolicy::resolve(&cli, &env, false, true, true),
        DisplayPolicy::Plain
    );
    assert_eq!(
        DisplayPolicy::resolve(&cli, &env, true, false, true),
        DisplayPolicy::Plain
    );
    #[cfg(feature = "tui")]
    {
        assert_eq!(
            DisplayPolicy::resolve(&cli, &env, true, true, true),
            DisplayPolicy::Rich
        );
        assert_eq!(
            DisplayPolicy::resolve(&cli, &env, true, true, false),
            DisplayPolicy::Ascii
        );
    }
    env.no_color = true;
    assert_eq!(
        DisplayPolicy::resolve(&cli, &env, true, true, true),
        DisplayPolicy::Plain
    );
    cli.quiet = true;
    assert_eq!(
        DisplayPolicy::resolve(&cli, &env, true, true, true),
        DisplayPolicy::Quiet
    );
    cli.json = true;
    assert_eq!(
        DisplayPolicy::resolve(&cli, &env, true, true, true),
        DisplayPolicy::Json
    );
    assert_eq!(crate::display::safe_text("a\nb\x1bc"), "a\\nb\\u{1b}c");
}

#[test]
fn new_controls_do_not_mutate_without_a_repository() {
    let tmp = tempfile::tempdir().unwrap();
    for args in [
        "list --only-dirty",
        "remove topic --kill-holders",
        "init --background",
        "switch",
    ] {
        let mut cli =
            WtCli::try_parse_from(std::iter::once("vwt").chain(args.split_whitespace())).unwrap();
        cli.chdir = Some(tmp.path().into());
        assert!(run_from_args(cli, &WtEnv::empty()).is_err());
        assert_eq!(tmp.path().read_dir().unwrap().count(), 0);
    }
}

#[test]
fn completion_preserves_argv_and_pipeline_requires_a_digest() {
    let cmd = WtCli::try_parse_from([
        "vwt", "internal", "complete", "--shell", "pwsh", "--index", "2", "--", "switch",
        "--plain", "",
    ])
    .unwrap();
    assert!(
        matches!(cmd.command, WtCommand::Internal(InternalArgs { action: InternalSubcommand::Complete { index: 2, argv, .. } }) if argv == ["switch", "--plain", ""])
    );
    assert!(
        WtCli::try_parse_from(["vwt", "internal", "run-pipeline", "--digest", "not-hex"]).is_err()
    );
}

#[test]
fn reports_package_version() {
    let version = WtCli::try_parse_from(["vwt", "--version"]).unwrap_err();
    assert_eq!(version.kind(), clap::error::ErrorKind::DisplayVersion);
    assert_eq!(
        version.to_string().trim(),
        format!(
            "vwt {} ({})",
            env!("CARGO_PKG_VERSION"),
            env!("VIBE_BUILD_COMMIT")
        )
    );
}

#[test]
fn version_includes_build_commit() {
    let commit = env!("VIBE_BUILD_COMMIT");
    assert!(!commit.is_empty());
    let version = WtCli::try_parse_from(["vwt", "--version"]).unwrap_err();
    assert_eq!(version.kind(), clap::error::ErrorKind::DisplayVersion);
    assert!(version.to_string().contains(&format!("({commit})")));
}
