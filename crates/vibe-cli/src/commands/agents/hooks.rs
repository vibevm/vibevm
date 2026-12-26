#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-106-vibevm-agentic#surfaces");
use super::*;
use serde_json::{Value, json};
use std::io::{self, IsTerminal, Write};
use vibe_agents::{
    Tier1Agent,
    hooks::installer::{Action as EditAction, plan_install},
};
#[derive(Debug, clap::Args)]
pub struct Options {
    #[command(subcommand)]
    action: Action,
    #[arg(long, global = true)]
    dry_run: bool,
    #[arg(long, global = true, conflicts_with = "dry_run")]
    apply: Option<String>,
    #[arg(long,global=true,value_delimiter=',',value_parser=parse)]
    agents: Vec<Tier1Agent>,
}
fn parse(s: &str) -> Result<Tier1Agent, String> {
    Tier1Agent::from_app(s).ok_or_else(|| "unknown hook provider".into())
}
#[derive(Debug, clap::Subcommand, Clone, Copy)]
enum Action {
    Status,
    Plan,
    Install,
    Remove,
    Refresh,
}
pub(super) fn detected(p: Tier1Agent) -> bool {
    std::env::var_os("PATH").is_some_and(|paths| {
        std::env::split_paths(&paths).any(|dir| {
            let extensions: &[&str] = if cfg!(windows) {
                &[".exe", ".cmd", ".bat"]
            } else {
                &[""]
            };
            extensions
                .iter()
                .any(|ext| dir.join(format!("{}{ext}", p.slug())).is_file())
        })
    })
}
pub(super) fn status() -> Result<Value> {
    run(Options {
        action: Action::Status,
        dry_run: false,
        apply: None,
        agents: vec![],
    })
}
pub(super) fn nested(cmd: &str, p: &Value) -> Result<Value> {
    let action = match cmd {
        "hooks on" => Action::Install,
        "hooks off" => Action::Remove,
        _ => Action::Status,
    };
    let agents = p["agents"]
        .as_str()
        .map(|s| {
            s.split(',')
                .map(parse)
                .collect::<std::result::Result<Vec<_>, _>>()
        })
        .transpose()
        .map_err(anyhow::Error::msg)?
        .unwrap_or_default();
    let dry_run = p["dry_run"] == true;
    let apply = p["apply"].as_str().map(String::from);
    ensure!(!dry_run || apply.is_none(), "conflicting flags");
    run(Options {
        action,
        agents,
        dry_run,
        apply,
    })
}
pub fn run(o: Options) -> Result<Value> {
    let home = dirs::home_dir().context("missing home directory")?;
    let state = state_dir()?;
    let selected = if !o.agents.is_empty() {
        o.agents
    } else if matches!(o.action, Action::Plan | Action::Install) {
        Tier1Agent::ALL
            .into_iter()
            .filter(|p| detected(*p))
            .collect()
    } else {
        Tier1Agent::ALL.to_vec()
    };
    let mut plan = plan_install(&home, &state, &selected);
    if matches!(o.action, Action::Status) {
        let batch = plan.inspect();
        let mut out = serde_json::to_value(&batch)?;
        out["ok"] = json!(!batch.results.iter().any(|r| r.state == "error"));
        return Ok(out);
    }
    let (action, verb) = match o.action {
        Action::Plan | Action::Install => (EditAction::Install, "install"),
        Action::Remove => (EditAction::Remove, "remove"),
        Action::Refresh => (EditAction::Refresh, "refresh"),
        Action::Status => unreachable!(),
    };
    let preview = plan.preview(action)?;
    let selection = selected
        .iter()
        .map(|p| p.slug())
        .collect::<Vec<_>>()
        .join(",");
    let selection = if selection.is_empty() {
        String::new()
    } else {
        format!(" --agents {selection}")
    };
    let apply_hint = format!(
        "vibe agents hooks {verb}{selection} --apply {}",
        preview.plan_hash
    );
    let shown = json!({"targets":plan.targets(), "changes":preview.edits,
        "plan_hash":preview.plan_hash, "apply_hint":apply_hint,
        "QWEN_CODE_SYSTEM_SETTINGS_PATH":state.join("qwen-settings.json")});
    if o.dry_run || matches!(o.action, Action::Plan) {
        return Ok(shown);
    }
    let refusal = || crate::exit_code::ForeignConsentRequired {
        plan_hash: preview.plan_hash.clone(),
        apply_hint: apply_hint.clone(),
        message: format!(
            "Foreign-file consent required; review this plan and approve its exact hash: {shown}"
        ),
    };
    match o.apply.as_deref() {
        Some(hash) if hash == preview.plan_hash => (),
        Some(_) => return Err(refusal().into()),
        None if io::stdin().is_terminal() && io::stderr().is_terminal() => {
            eprintln!("{}", serde_json::to_string_pretty(&shown)?);
            eprint!("Apply these foreign-file changes? [y/N] ");
            io::stderr().flush()?;
            let mut answer = String::new();
            io::stdin().read_line(&mut answer)?;
            if !matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
                return Err(refusal().into());
            }
        }
        None => return Err(refusal().into()),
    }
    match plan.apply(action, &preview.plan_hash) {
        Ok(true) => (),
        Ok(false) => return Err(refusal().into()),
        Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Err(refusal().into()),
        Err(e) => return Err(e.into()),
    }
    let batch = plan.inspect();
    let mut out = serde_json::to_value(&batch)?;
    out["ok"] = json!(!batch.results.iter().any(|r| r.state == "error"));
    Ok(out)
}
