#![deny(unsafe_code)]
//! Standalone `vwt` worktree manager binary.

#![deny(unsafe_code)]

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

use clap::Parser;
use vibe_wt::cli::agent_forward::{agent_index, forward, forward_ctrl_e, forward_mode, mode_index};
use vibe_wt::{HostHooks, WtCli, WtEnv, WtError, WtResult, run_from_args_with_host};

use std::{ffi::OsString, io::IsTerminal};
fn run(mut argv: Vec<OsString>, env: &WtEnv, json_err: &mut bool) -> WtResult<i32> {
    *json_err = false;
    let has_json = |slice: &[OsString]| slice.iter().any(|a| a.as_encoded_bytes() == b"--json");
    let args = &argv[1..];
    if vibe_wt::display::terminal_help(args, "vwt") {
        return Ok(0);
    }
    if let Some(i) = agent_index(args) {
        *json_err = has_json(&args[..i]);
        forward(&args[..i], &args[i + 1..], env)?;
        return Ok(0);
    }
    if let Some(i) = mode_index(args) {
        *json_err = has_json(&args[..i]);
        if args[i] != "+simple" {
            forward_mode(args, env)?;
            return Ok(0);
        }
        if i + 1 != args.len() {
            return Err(WtError::InvalidInput {
                field: "+simple".into(),
                reason: "use vwt [global flags] +simple without other modes or commands".into(),
            });
        }
        // A targetless switch opens the local picker in either feature build.
        argv[i + 1] = "switch".into();
    }
    let args = &argv[1..];
    if vibe_wt::cli::agent_forward::first_command(args) == args.len()
        && !args.iter().any(|a| {
            matches!(
                a.as_encoded_bytes(),
                b"-h" | b"--help" | b"-V" | b"--version"
            )
        })
    {
        let mut probe = argv.clone();
        probe.push("recover".into());
        if let Ok(parsed) = WtCli::try_parse_from(&probe) {
            *json_err = parsed.json;
            if !(std::io::stdin().is_terminal()
                && std::io::stdout().is_terminal()
                && !parsed.plain
                && !parsed.json
                && !env.plain)
            {
                if parsed.json {
                    eprintln!(
                        "{}",
                        serde_json::json!({"ok":false,"error":"missing subcommand; run `vwt --help` for usage"})
                    );
                } else if !parsed.quiet {
                    eprintln!(
                        "Usage: vwt [OPTIONS] <COMMAND>\nTask Groups:
  Worktrees:             switch, init, remove, relocate, swap, sleep, wake
  Changes & Integration: diff, squash, rebase, advance, merge, publish
  Inspection & Recovery: status, list, family, undo, trash, df, doctor
  Agents & Maintenance:  agent, prune, hooks, resources, shell, for-each"
                    );
                }
                return Ok(2);
            }
            if !parsed.quiet {
                vibe_wt::cli::print_bare_tty_summary(parsed.chdir.as_deref(), env)?;
            }
            return Ok(0);
        }
    }
    let cli = match WtCli::try_parse_from(&argv) {
        Ok(cli) => {
            *json_err = cli.json;
            cli
        }
        Err(err)
            if matches!(
                err.kind(),
                clap::error::ErrorKind::DisplayHelp | clap::error::ErrorKind::DisplayVersion
            ) =>
        {
            let _ = err.print();
            return Ok(0);
        }
        Err(err) => {
            *json_err |= args
                .iter()
                .take_while(|a| a.as_encoded_bytes() != b"--")
                .any(|a| a.as_encoded_bytes() == b"--json");
            if *json_err {
                eprintln!(
                    "{}",
                    serde_json::json!({"ok":false,"error":err.to_string().trim()})
                );
            } else {
                if !vibe_wt::display::terminal_parse_error(args, err.kind()) {
                    let _ = err.print();
                }
            }
            return Ok(2);
        }
    };
    run_from_args_with_host(
        cli,
        env,
        &HostHooks {
            exec_agent: Some(&|path| forward_ctrl_e(path, env)),
            open_full: Some(&|path| forward_mode(&["-C".into(), path.into(), "+full".into()], env)),
            ..Default::default()
        },
    )
}

fn main() {
    let mut json_err = false;
    let code = match run(
        std::env::args_os().collect(),
        &WtEnv::from_process(),
        &mut json_err,
    ) {
        Ok(code) => code,
        Err(WtError::CommandExit { code, .. }) => code.unwrap_or(1),
        Err(err @ (WtError::GitIndexLocked { .. } | WtError::AcceptMessageRequired)) => {
            let message = vibe_wt::display::format_user_error(&err);
            if json_err {
                eprintln!(
                    "{}",
                    serde_json::json!({"ok":false,"error":{"code":err.error_code(),"message":message}})
                );
            } else {
                eprintln!("vwt error: {message}");
            }
            err.exit_code()
        }
        Err(ref err @ WtError::IndexMergeConflict { ref report }) if json_err => {
            eprintln!(
                "{}",
                serde_json::json!({"ok":false,"error":{"code":err.error_code(),"message":vibe_wt::display::format_user_error(err)},"index_merge":report})
            );
            1
        }
        Err(err) => {
            if !json_err
                && vibe_wt::display::print_terminal_error(
                    &err,
                    &std::env::args_os().skip(1).collect::<Vec<_>>(),
                )
            {
                std::process::exit(1)
            }
            let rendered = vibe_wt::display::format_user_error(&err);
            if json_err {
                eprintln!("{}", serde_json::json!({"ok":false,"error":rendered}));
            } else {
                eprintln!("vwt error: {rendered}");
            }
            1
        }
    };
    std::process::exit(code);
}
