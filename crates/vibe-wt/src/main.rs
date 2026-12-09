//! Standalone `vwt` worktree manager binary.

#![deny(unsafe_code)]

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

use clap::Parser;
use vibe_wt::cli::agent_forward::{agent_index, forward, forward_ctrl_e, forward_mode, mode_index};
use vibe_wt::{HostHooks, WtCli, WtEnv, WtError, WtResult, run_from_args_with_host};

fn run() -> WtResult<i32> {
    let mut argv: Vec<_> = std::env::args_os().collect();
    let env = WtEnv::from_process();
    let args = &argv[1..];
    if let Some(i) = agent_index(args) {
        forward(&args[..i], &args[i + 1..], &env)?;
        return Ok(0);
    }
    if let Some(i) = mode_index(args) {
        if args[i] != "+simple" {
            forward_mode(args, &env)?;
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
    let cli = WtCli::parse_from(argv);
    run_from_args_with_host(
        cli,
        &env,
        &HostHooks {
            exec_agent: Some(&|path| forward_ctrl_e(path, &env)),
            open_full: Some(&|path| {
                forward_mode(&["-C".into(), path.into(), "+full".into()], &env)
            }),
            ..Default::default()
        },
    )
}

fn main() {
    let code = match run() {
        Ok(code) => code,
        Err(WtError::CommandExit { code, .. }) => code.unwrap_or(1),
        Err(err) => {
            eprintln!("vwt error: {err}");
            1
        }
    };
    std::process::exit(code);
}
