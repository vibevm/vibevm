#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-106-vibevm-agentic#surfaces");
mod agent_cmd;
mod browser_cmd;
mod chat_cmd;
mod doctor_cmd;
pub mod hook_emit;
mod hooks;
mod link_cmd;
mod ls_cmd;
mod marks;
pub(crate) mod mcp;
mod new_cmd;
mod orchestration_cmd;
mod preflight_cmd;
mod process_id;
pub(crate) mod runtime;
mod set_cmd;
pub(crate) mod status;
mod surface;
mod teams_cmd;
mod terminal_cmd;
mod worktree_cmd;
use anyhow::{Context, Result, ensure};
use std::path::PathBuf;

#[derive(Debug, clap::Args)]
#[command(after_help = "Exit codes: 8 = foreign-file consent required; 9 = script trust required.")]
pub struct Args {
    #[command(subcommand)]
    command: Command,
    #[arg(long)]
    host: Vec<String>,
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
    Doctor(doctor_cmd::Options),
    /// Offline command and flag catalogue.
    #[command(visible_alias = "agent-context")]
    Schema,
    /// Manage local browser tabs and permissions.
    #[command(subcommand)]
    Browser(browser_cmd::Command),
    /// Coordinate runs, tasks, gates, mail and workers.
    Orchestration(surface::Invocation),
    /// Provision a team, route a tmux command, or close the team.
    #[command(subcommand)]
    Teams(teams_cmd::Command),
    /// Inspect, launch and message coding sessions.
    Agent(surface::Invocation),
    /// Rename a conversation.
    Chat(surface::Invocation),
    /// Manage terminal sessions without taking focus.
    Terminal(surface::Invocation),
    /// Inspect or restart the local terminal service.
    TerminalDaemon(surface::Invocation),
    /// Manage workspace issue links.
    Link(surface::Invocation),
    /// Resolve and manage worktrees.
    Worktree(surface::Invocation),
    /// Preview stale workspace registrations.
    Workspace(surface::Invocation),
    /// Register or list projects.
    Project(surface::Invocation),
    /// Register or list repositories.
    Repo(surface::Invocation),
    New(new_cmd::Options),
    Ls,
    Preflight(preflight_cmd::Options),
    Set(set_cmd::Options),
    /// Show canonical status, bilingual labels and inbox counts.
    Status,
    /// Inspect or edit managed hook entries.
    Hooks(hooks::Options),
    /// Connect, run or inspect local MCP server helpers.
    Mcp(mcp::McpArgs),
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
    if surface::session()?.is_some()
        && !matches!(
            &args.command,
            Command::HookEmit { .. }
                | Command::Browser(_)
                | Command::Schema
                | Command::Teams(teams_cmd::Command::Command { .. })
                | Command::Orchestration(_)
                | Command::Agent(_)
                | Command::Chat(_)
                | Command::Terminal(_)
        )
    {
        anyhow::bail!("forbidden")
    }
    if let Command::Browser(command) = args.command {
        return browser_cmd::run(ctx, command, args.host);
    }
    let check = matches!(&args.command, Command::Orchestration(o) if o.args.first().is_some_and(|s| s == "check"));
    let execute = |group: &str, o| surface::execute(group, o, args.host, ctx.is_json());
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
        Command::Doctor(o) => doctor_cmd::run(o)?,
        Command::Schema => surface::schema(None),
        Command::Browser(_) => unreachable!(),
        Command::Teams(o) => teams_cmd::run(o, ctx.is_json())?,
        Command::Orchestration(o) => execute("orchestration", o)?,
        Command::Agent(o) => execute("agent", o)?,
        Command::Chat(o) => execute("chat", o)?,
        Command::Terminal(o) => execute("terminal", o)?,
        Command::TerminalDaemon(o) => execute("terminal-daemon", o)?,
        Command::Link(o) => execute("link", o)?,
        Command::Worktree(o) => execute("worktree", o)?,
        Command::Workspace(o) => execute("workspace", o)?,
        Command::Project(o) => execute("project", o)?,
        Command::Repo(o) => execute("repo", o)?,
        Command::Preflight(o) => preflight_cmd::run(o)?,
        Command::Set(o) => set_cmd::run(o)?,
        Command::Status => status::read()?,
        Command::Mark(o) => marks::apply(o)?,
        Command::Hooks(o) => hooks::run(o)?,
        Command::Mcp(args) => return mcp::run_cli(args),
    };
    if ctx.is_json() {
        ctx.emit_json(&value)?
    } else if !ctx.is_quiet() {
        if check && let Some(text) = orchestration_cmd::formatted_check(&value["result"]) {
            println!("{text}")
        } else {
            println!("{}", serde_json::to_string_pretty(&value)?)
        }
    }
    if let Some(code) = result_exit(&value["result"]) {
        std::process::exit(code)
    }
    if value["ok"] == false {
        anyhow::bail!("Hook update incomplete; inspect results[].detail and retry")
    }
    Ok(())
}

fn result_exit(result: &serde_json::Value) -> Option<i32> {
    if result["timed_out"] == true {
        return Some(2);
    }
    result["exit_code"].as_i64().filter(|n| *n != 0).map(|n| {
        i32::try_from(n)
            .ok()
            .filter(|n| (1..=255).contains(n))
            .unwrap_or(1)
    })
}
fn confirm_plan(p: &serde_json::Value, plan: &serde_json::Value) -> Result<String> {
    use sha2::{Digest, Sha256};
    use std::io::IsTerminal;
    let hash = format!("sha256:{:x}", Sha256::digest(serde_json::to_vec(plan)?));
    if p["dry_run"] == true || p["apply"] == hash {
        return Ok(hash);
    }
    if p.get("apply").is_none()
        && !crate::output::resolve_unattended(false)
        && std::io::stdin().is_terminal()
        && std::io::stderr().is_terminal()
    {
        eprintln!("{plan}");
        if crate::output::prompts::confirm("Apply this exact plan?", false)? {
            return Ok(hash);
        }
        return Err(crate::exit_code::InstallError::UserDeclined.into());
    }
    Err(crate::exit_code::ForeignConsentRequired {
        message: format!("Review {plan} and repeat with --apply {hash}"),
        apply_hint: format!("--apply {hash}"),
        plan_hash: hash,
    }
    .into())
}
#[test]
fn unconfirmed_release_and_timeout_are_failures() {
    use serde_json::json;
    assert_eq!(
        result_exit(&json!({"exit_code":1,"state":"release_unknown"})),
        Some(1)
    );
    assert_eq!(result_exit(&json!({"timed_out":true})), Some(2));
    assert_eq!(result_exit(&json!({"exit_code":0})), None);
}
