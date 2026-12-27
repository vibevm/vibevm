#![deny(unsafe_code)]
use super::{runtime, surface::rpc};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{env, path::PathBuf};

#[derive(Debug, clap::Subcommand)]
pub(super) enum Command {
    /// Return the child-only launch environment. Keep the token private.
    Provision {
        #[arg(long)]
        shim_dir: PathBuf,
    },
    /// Forward tmux argv verbatim, e.g. teams command -- show-options -v default-shell.
    Command {
        #[arg(required = true, trailing_var_arg = true, allow_hyphen_values = true)]
        argv: Vec<String>,
    },
    Close {
        #[arg(long)]
        team: String,
    },
}

pub(super) fn run(command: Command, json_mode: bool) -> Result<Value> {
    let result = match command {
        Command::Provision { shim_dir } => {
            let mut params = json!({"cwd":env::current_dir()?,"shim_dir":shim_dir.canonicalize()?,"binary":env::current_exe()?});
            if let Ok(shell) = env::var("SHELL")
                && !shell.is_empty()
            {
                params["shell"] = json!(shell);
            }
            runtime::ensure_running()?;
            rpc("teams.provision", params)?
        }
        Command::Command { argv } => {
            let required = |name: &str| env::var(name).with_context(|| format!("missing {name}"));
            let v = rpc(
                "teams.command",
                json!({"team":required("VIBE_TEAM_ID")?,"token":required("VIBE_TEAM_TOKEN")?,"pane":required("TMUX_PANE")?,"argv":argv}),
            )?;
            if !json_mode {
                print!("{}", v["stdout"].as_str().unwrap_or_default());
                eprint!("{}", v["stderr"].as_str().unwrap_or_default());
                std::process::exit(if v["exit_code"] == 0 { 0 } else { 1 });
            }
            v
        }
        Command::Close { team } => {
            let v = rpc("teams.close", json!({"team":team}))?;
            ensure!(v["closed"] == true, "team cleanup incomplete; retry close");
            v
        }
    };
    Ok(json!({"ok":true,"result":result}))
}
