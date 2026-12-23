#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-106-vibevm-agentic#surfaces");
use super::*;
use serde_json::{Value, json};
use vibe_agents::{Tier1Agent, hooks::installer::plan_install};
#[derive(Debug, clap::Args)]
pub struct Options {
    #[command(subcommand)]
    action: Action,
    #[arg(long, global = true)]
    yes: bool,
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
fn detected(p: Tier1Agent) -> bool {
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
        yes: false,
        agents: vec![],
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
    let batch = match o.action {
        Action::Plan | Action::Install if !o.yes || matches!(o.action, Action::Plan) => {
            return Ok(
                json!({"targets":plan.targets(),"consent":"Review selected entries, then run hooks install --yes with the same --agents selection", "QWEN_CODE_SYSTEM_SETTINGS_PATH":state.join("qwen-settings.json")}),
            );
        }
        Action::Status => plan.inspect(),
        Action::Install => plan.install(true),
        Action::Remove => plan.remove(),
        Action::Refresh => plan.refresh(),
        Action::Plan => unreachable!(),
    };
    let mut out = serde_json::to_value(&batch)?;
    out["ok"] = json!(!batch.results.iter().any(|r| r.state == "error"));
    Ok(out)
}
