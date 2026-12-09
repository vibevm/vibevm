//! Standalone `vwt` worktree manager binary.

#![deny(unsafe_code)]

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

use clap::Parser;
use vibe_wt::cli::agent_forward::{agent_index, forward, forward_ctrl_e};
use vibe_wt::{HostHooks, WtCli, WtEnv, WtError, WtResult, run_from_args_with_host};

fn run() -> WtResult<i32> {
    let argv: Vec<_> = std::env::args_os().collect();
    let env = WtEnv::from_process();
    let args = &argv[1..];
    if let Some(i) = agent_index(args) {
        forward(&args[..i], &args[i + 1..], &env)?;
        return Ok(0);
    }
    let cli = WtCli::parse_from(argv);
    run_from_args_with_host(
        cli,
        &env,
        &HostHooks {
            exec_agent: Some(&|path| forward_ctrl_e(path, &env)),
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
