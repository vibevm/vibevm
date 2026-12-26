#![deny(unsafe_code)]
use super::super::runtime;
use super::{Path, Result, Tier1Agent, Value, theme};
use vibe_agents::chat::view_bridge::Launch;

pub(super) fn prepare(
    agent: Tier1Agent,
    cwd: &Path,
    args: &mut Vec<String>,
    hooks: bool,
) -> Result<Option<Launch>> {
    if agent.slug() != "claude" {
        return Ok(None);
    }
    theme::apply(cwd, args);
    runtime::claude_plugins(args, hooks)
}

pub(super) fn register(view: Option<Launch>, row: &Value) {
    // The session has already launched. Never report a failed launch or retry it.
    if let Some(view) = view
        && let Err(e) = view.register_pty(row)
    {
        eprintln!("View registration unavailable: {e}");
    }
}
