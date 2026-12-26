#![deny(unsafe_code)]
use super::claude_home::{Reset, reset};
use serde_json::Value;

/// Resolve the provider-specific preference only after the caller has established local authority.
pub fn reset_decision(settings: &Value, request: &Value, remaining: u32, ru: bool) -> Reset {
    let key = match request["provider"].as_str() {
        None | Some("claude") => "skip_claude_reset_confirm",
        Some("codex") => "skip_codex_reset_confirm",
        _ => return Reset::Denied,
    };
    reset(
        true,
        request["kinds"].as_u64().unwrap_or(1) as usize,
        remaining,
        request[key].as_bool().unwrap_or(settings[key] == true),
        request["confirmed"] == true,
        ru,
    )
}
