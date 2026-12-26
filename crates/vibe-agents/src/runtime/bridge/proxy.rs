#![deny(unsafe_code)]
use std::{collections::BTreeMap, path::Path};

/// Resolve at the PTY boundary, not from caller-supplied RPC environment.
/// Both proxy keys are Host settings: checkout files must not redirect traffic.
pub fn apply(cwd: &Path, env: &mut BTreeMap<String, String>) {
    let agents = crate::sessions::history::layered_agents(Some(cwd));
    let Some(advanced) = agents.get("advanced") else {
        return;
    };
    if let Some(url) = advanced
        .get("http_proxy_url")
        .and_then(toml::Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        for key in ["HTTP_PROXY", "HTTPS_PROXY", "http_proxy", "https_proxy"] {
            env.insert(key.into(), url.into());
        }
    }
    if let Some(rules) = advanced
        .get("http_proxy_bypass_rules")
        .and_then(toml::Value::as_str)
    {
        let rules = rules
            .split([',', ';', '\n'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(",");
        for key in ["NO_PROXY", "no_proxy"] {
            env.insert(key.into(), rules.clone());
        }
    }
}
