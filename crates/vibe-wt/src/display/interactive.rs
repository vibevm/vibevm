#![deny(unsafe_code)]
use super::{
    human::{ErrorParts, terminal},
    *,
};
use crate::WtError;
use std::ffi::OsString;

pub(crate) fn interactive_policy(env: &WtEnv) -> DisplayPolicy {
    #[cfg(feature = "tui")]
    let unicode = console::Term::stderr().features().wants_emoji();
    #[cfg(not(feature = "tui"))]
    let unicode = false;
    if env.no_color || env.plain || !cfg!(feature = "tui") {
        DisplayPolicy::Plain
    } else if !unicode || env.term.as_deref() == Some("dumb") {
        DisplayPolicy::Ascii
    } else {
        DisplayPolicy::Rich
    }
}
fn policy(args: &[OsString]) -> DisplayPolicy {
    if args.iter().any(|a| {
        matches!(
            a.to_str(),
            Some("--json" | "--quiet" | "--plain" | "--unattended" | "-q")
        ) || a
            .to_string_lossy()
            .strip_prefix('-')
            .is_some_and(|s| !s.starts_with('-') && s.contains('q'))
    }) {
        return DisplayPolicy::Plain;
    }
    interactive_policy(&WtEnv::from_process())
}
fn parts(what: &str, why: &str, fix: &str) -> ErrorParts {
    fn sentence(text: &str) -> String {
        let mut s = strip_spec_uris(text);
        if let Some((before, after)) = s.split_once("since ") {
            let digits = after.bytes().take_while(u8::is_ascii_digit).count();
            if digits == 10
                && let Ok(epoch) = after[..digits].parse()
            {
                s = format!(
                    "{before}since {}{}",
                    format_utc_deadline(epoch),
                    &after[digits..]
                );
            }
        }
        if let Some(c) = s.get_mut(..1) {
            c.make_ascii_uppercase()
        }
        if !s.ends_with(['.', '!', '?']) {
            s.push('.')
        }
        s
    }
    ErrorParts {
        what: sentence(what),
        why: sentence(why),
        fix: sentence(fix),
    }
}
fn explain(err: &WtError) -> ErrorParts {
    match err {
        WtError::InvalidInput { field, reason }
            if field == "undo" && reason.ends_with(" diverged") =>
        {
            parts(
                "Cannot undo this operation",
                &format!("The {reason} since the operation was recorded"),
                "Inspect `git log` and `vwt undo --list`; preserve newer commits before restoring the branch",
            )
        }
        WtError::SafetyGate { gate, path, reason } => match gate.as_str() {
            "remote-auth" => {
                let name = path.to_string_lossy();
                let alias = if name
                    .chars()
                    .all(|c| c.is_alphanumeric() || "-_ .".contains(c))
                {
                    format!(" for remote `{name}`")
                } else {
                    String::new()
                };
                parts(
                    &format!("Authentication failed{alias}"),
                    "The server did not accept the available credentials",
                    "Load your key in ssh-agent or configure a Git credential helper, then retry",
                )
            }
            "push-rejected" => parts(
                "Push rejected",
                "The remote has commits missing from this branch",
                "Pull the remote changes and retry the push",
            ),
            "worktree-preflight" => parts(
                &format!("Cannot update {}", path.display()),
                reason,
                "Inspect `git status` and resolve the problem before retrying",
            ),
            _ => errors::explain(err, parts),
        },
        _ => errors::explain(err, parts),
    }
}
/// Render a worktree domain failure only on an interactive pair of streams.
pub fn print_terminal_error(err: &WtError, args: &[OsString]) -> bool {
    let Some(mut h) = terminal(io::stderr(), policy(args)) else {
        return false;
    };
    h.error(explain(err));
    true
}
/// Show compact top-level or agent usage without changing clap's wire output.
pub fn terminal_help(args: &[OsString], name: &str) -> bool {
    let Some(mut h) = human(policy(args)) else {
        return false;
    };
    let words: Vec<_> = args
        .iter()
        .map(|a| a.to_str().unwrap_or_default())
        .collect();
    match words.as_slice() {
        ["--help" | "-h"] => {
            h.paragraph("Usage: ", &format!("{name} [OPTIONS] <COMMAND>"), 7);
            h.section();
            for (label, text) in [
                (
                    "Worktrees",
                    "switch, init, remove, relocate, swap, sleep, wake, branch",
                ),
                (
                    "Changes",
                    "status, diff, commit, rollback, changelist, shelf, conflicts",
                ),
                (
                    "Integration",
                    "merge, squash, rebase, advance, publish, fetch, pull, push",
                ),
                (
                    "Inspection",
                    "list, family, log, tag, history, df, doctor, resources",
                ),
                ("Recovery", "undo, trash, recover, reset, revert"),
                ("Automation", "agent, hooks, step, prune, shell, for-each"),
            ] {
                h.paragraph(&format!("{label:<14}"), text, 14)
            }
            h.section();
            h.paragraph(
                "Options: ",
                "-C <DIR>, --config <FILE>, --offline, --json, --plain, --quiet, --yes",
                9,
            );
            h.finish(
                &format!("Run `{name} <command> --help` for details."),
                false,
            );
        }
        ["agent", "--help" | "-h"] => {
            h.paragraph(
                "Usage: ",
                &format!("{name} agent [OPTIONS] [LAUNCHER] [ARGS]"),
                7,
            );
            h.section();
            for (k, v) in [
                ("+wt", "Run in a separate worktree."),
                ("+wt=<name>", "Select a named worktree."),
                ("+child", "Create a child worktree."),
                ("+merge", "Merge changes on exit."),
                ("+ask", "Ask what to do on exit."),
            ] {
                h.paragraph(&format!("{k:<14}"), v, 14)
            }
            h.finish(
                "Use `--` before arguments intended for the launcher.",
                false,
            )
        }
        _ => return false,
    }
    true
}
/// Handle rejected worktree verbs without recommending destructive corrections.
pub fn terminal_parse_error(args: &[OsString], kind: clap::error::ErrorKind) -> bool {
    use clap::error::ErrorKind::*;
    let Some(mut h) = terminal(io::stderr(), policy(args)) else {
        return false;
    };
    if kind == MissingRequiredArgument && args.first().is_some_and(|a| a == "move") {
        h.error(parts(
            "Cannot move a subtree",
            "A target and destination are required",
            "See `vwt move --help`; to move a worktree use `vwt relocate`",
        ))
    } else if kind == InvalidSubcommand {
        h.error(parts(
            "Unknown worktree command",
            "The subcommand is not recognized",
            "Run `vwt --help` to see the available commands",
        ))
    } else {
        return false;
    }
    true
}
