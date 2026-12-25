#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-106-vibevm-agentic#surfaces");
pub mod hook_emit;
mod hooks;
mod ls_cmd;
mod marks;
pub(crate) mod mcp;
mod new_cmd;
mod preflight_cmd;
mod process_id;
pub(crate) mod runtime;
mod set_cmd;
pub(crate) mod status;
use anyhow::{Context, Result, ensure};
use std::path::PathBuf;

#[derive(Debug, clap::Args)]
#[command(after_help = "Exit codes: 8 = foreign-file consent required; 9 = script trust required.")]
pub struct Args {
    #[command(subcommand)]
    command: Command,
}
#[derive(Debug, clap::Subcommand)]
enum Command {
    /// Serve local sessions, inspect health or request shutdown.
    Daemon(runtime::Daemon),
    /// Recover a damaged profile after inspecting its recovery plan.
    Recover(runtime::Recover),
    /// Start an external terminal without taking focus.
    Launch(runtime::Launch),
    /// Focus a live terminal, or print a snapshot for JSON or redirected output.
    Attach {
        id: String,
    },
    /// Stop confirmed local sessions.
    Stop(runtime::Stop),
    /// Control automatic admission.
    #[command(subcommand)]
    Automation(runtime::Automation),
    /// Inspect portable settings and daemon health.
    Doctor,
    New(new_cmd::Options),
    Ls,
    Preflight(preflight_cmd::Options),
    Set(set_cmd::Options),
    /// Show canonical status, bilingual labels and inbox counts.
    Status,
    /// Inspect or edit managed hook entries.
    Hooks(hooks::Options),
    /// Check an agent ID or change an inbox event ID.
    Mark(marks::Options),
    /// Forward one native JSON observation, acknowledging before reading stdin.
    HookEmit {
        provider: String,
        payload_arg: Option<String>,
    },
}
pub(crate) fn state_dir() -> Result<PathBuf> {
    let path = match std::env::var_os("VIBE_AGENTS_STATE_DIR") {
        Some(p) => PathBuf::from(p),
        None => vibe_core::settings::settings_dir()
            .context("missing settings directory")?
            .join("agents/state"),
    };
    ensure!(path.is_absolute(), "VIBE_AGENTS_STATE_DIR must be absolute");
    Ok(path)
}
pub fn run(ctx: &crate::output::Context, args: Args) -> Result<()> {
    let value = match args.command {
        Command::HookEmit {
            provider,
            payload_arg,
        } => {
            hook_emit::emit(provider, payload_arg);
            return Ok(());
        }
        Command::New(o) => new_cmd::run(o, ctx.is_json())?,
        Command::Ls => {
            let mut v = ls_cmd::run()?;
            if let Ok(rows) = runtime::cli_request("pty.roster", serde_json::json!({})) {
                v["terminals"] = rows
            }
            v
        }
        Command::Recover(o) => runtime::recover(o)?,
        Command::Daemon(o) => runtime::daemon(o)?,
        Command::Launch(o) => runtime::launch(o)?,
        Command::Attach { id } => {
            use std::io::IsTerminal;
            let v = runtime::cli_request("vibe.pty.bind", serde_json::json!({"id":id}))?;
            if !ctx.is_json() && std::io::stdout().is_terminal() {
                return super::workspace_tui::attach_terminal(id);
            }
            v
        }
        Command::Stop(o) => runtime::stop(o)?,
        Command::Automation(runtime::Automation::Resume) => {
            runtime::cli_request("automation.resume", serde_json::json!({}))?
        }
        Command::Doctor => runtime::doctor()?,
        Command::Preflight(o) => preflight_cmd::run(o)?,
        Command::Set(o) => set_cmd::run(o)?,
        Command::Status => status::read()?,
        Command::Mark(o) => marks::apply(o)?,
        Command::Hooks(o) => hooks::run(o)?,
    };
    if ctx.is_json() {
        ctx.emit_json(&value)?
    } else if !ctx.is_quiet() {
        println!("{}", serde_json::to_string_pretty(&value)?)
    }
    if value["ok"] == false {
        anyhow::bail!("Hook update incomplete; inspect results[].detail and retry")
    }
    Ok(())
}
