#![deny(unsafe_code)]
use std::{collections::BTreeMap, path::Path};

/// Resolve at the PTY boundary, not from caller-supplied RPC environment.
/// Both proxy keys are Host settings: checkout files must not redirect traffic.
pub fn apply(cwd: &Path, env: &mut BTreeMap<String, String>) {
    let agents = crate::sessions::history::layered_agents(Some(cwd));
    let Some(advanced) = agents.get("advanced") else {
        return;
    };
    mirror(
        advanced
            .get("node_dist_mirror_url")
            .and_then(toml::Value::as_str)
            .unwrap_or_default(),
        env,
    );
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

fn mirror(value: &str, env: &mut BTreeMap<String, String>) {
    let url = value.trim();
    let Some((scheme, rest)) = url.split_once("://") else {
        return;
    };
    if !scheme.eq_ignore_ascii_case("https")
        || url.len() > 2048
        || url.contains(['?', '#', '\\'])
        || url.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return;
    }
    let authority = rest.split('/').next().unwrap_or_default();
    let valid = if authority.starts_with('[') {
        authority.parse::<std::net::SocketAddrV6>().is_ok()
            || authority
                .strip_suffix(']')
                .is_some_and(|s| s[1..].parse::<std::net::Ipv6Addr>().is_ok())
    } else {
        let (host, port) = authority
            .split_once(':')
            .map_or((authority, None), |(h, p)| (h, Some(p)));
        !host.is_empty()
            && host.split('.').all(|part| {
                !part.is_empty()
                    && !part.starts_with('-')
                    && !part.ends_with('-')
                    && part.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
            })
            && port.is_none_or(|p| p.parse::<u16>().is_ok())
    };
    if valid {
        for name in ["NVM_NODEJS_ORG_MIRROR", "NODE_DIST_MIRROR"] {
            env.insert(name.into(), url.trim_end_matches('/').into());
        }
    }
}
#[test]
fn node_mirror_only_accepts_https() {
    let mut env = BTreeMap::new();
    for url in [
        "",
        "http://example.org",
        "https:///x",
        "https://user@example.org",
        "https://example.org?q",
    ] {
        mirror(url, &mut env);
        assert!(env.is_empty());
    }
    let url = "https://example.org/dist";
    mirror(url, &mut env);
    for name in ["NVM_NODEJS_ORG_MIRROR", "NODE_DIST_MIRROR"] {
        assert_eq!(env[name], url);
    }
}
