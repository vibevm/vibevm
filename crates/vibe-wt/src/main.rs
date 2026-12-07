//! Standalone `vwt` worktree manager binary.

#![deny(unsafe_code)]

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

use std::process::ExitCode;

use clap::Parser;
use vibe_wt::cli::{WtCli, run_from_args};
use vibe_wt::env::WtEnv;
use vibe_wt::error::WtError;

fn main() -> ExitCode {
    let cli = WtCli::parse();
    let env = WtEnv::from_process();
    match run_from_args(cli, &env) {
        Ok(()) => ExitCode::SUCCESS,
        Err(WtError::CommandExit { code, .. }) => {
            let status = code.and_then(|c| u8::try_from(c).ok()).unwrap_or(1);
            ExitCode::from(status)
        }
        Err(err) => {
            eprintln!("vwt error: {err}");
            ExitCode::FAILURE
        }
    }
}
