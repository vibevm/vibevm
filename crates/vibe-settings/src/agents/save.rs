#![deny(unsafe_code)]
use super::{Access, AgentSettings, Problem, SettingsIssue};
use crate::{
    loader::{Layer, LayeredRaw},
    persist::patch,
    schema::register::descriptor,
};
use std::{io, path::Path};
use toml::Value;
use toml_edit::{DocumentMut, Item, Table};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Writer {
    LocalCli,
    InteractiveTui,
    PairedTui,
    Script,
    Web,
    Phone,
}
#[derive(Debug, thiserror::Error)]
pub enum SaveError {
    #[error(transparent)]
    Invalid(#[from] SettingsIssue),
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("invalid settings document; no changes written")]
    Document,
}
/// Caller supplies the trusted host layer path. Never write a shared repository file.
pub fn save_setting(
    path: &Path,
    layer: Layer,
    writer: Writer,
    key: &str,
    value: Value,
) -> Result<(), SaveError> {
    writer.save(path, layer, key, value).map(drop)
}

impl Writer {
    /// Return the normalized value from the same transaction that installed it.
    pub fn save(
        self,
        path: &Path,
        layer: Layer,
        key: &str,
        value: Value,
    ) -> Result<Value, SaveError> {
        save_value(path, layer, self, key, value)
    }
}

fn writable(
    layer: Layer,
    writer: Writer,
    key: &str,
) -> Result<&'static crate::schema::register::Descriptor, SaveError> {
    let row = descriptor(key)
        .ok_or_else(|| SettingsIssue::new(layer, key, Problem::UnknownKey, "registered key"))?;
    if layer == Layer::L2 || !row.access.layers().contains(&layer) {
        return Err(SettingsIssue::new(
            layer,
            key,
            Problem::ForbiddenLayer,
            "choose an allowed personal layer",
        )
        .into());
    }
    if (row.access != Access::Shared || key == "agents.presets")
        && !matches!(
            writer,
            Writer::LocalCli | Writer::InteractiveTui | Writer::PairedTui
        )
    {
        return Err(SettingsIssue::new(
            layer,
            key,
            Problem::HumanOnly,
            format!("Human-only: setting {key} / Только для человека: настройка {key}"),
        )
        .into());
    }
    Ok(row)
}

fn save_value(
    path: &Path,
    layer: Layer,
    writer: Writer,
    key: &str,
    mut value: Value,
) -> Result<Value, SaveError> {
    let row = writable(layer, writer, key)?;
    // Explicit edits must not silently clamp a range or replace a typo with a default.
    if matches!(writer, Writer::LocalCli | Writer::Script)
        && !row.rule.valid(&value)
        && (matches!(row.rule, crate::schema::register::Rule::Number(..))
            || matches!(
                row.relative(),
                "list_group_by"
                    | "workspaces.inline_agent_detail"
                    | "workspaces.project_order_by"
                    | "hook_prompt_policy"
            ))
    {
        return Err(SettingsIssue::new(
            layer,
            key,
            Problem::InvalidValue,
            format!("{:?}", row.rule),
        )
        .into());
    }
    if let Value::String(s) = &mut value {
        match row.relative() {
            // Commit calls the ungrouped view flat; the register stores it as list.
            "git.source_control_view_mode" if s == "flat" => *s = "list".into(),
            "advanced.http_proxy_url" => *s = validate_proxy_url(s).unwrap_or_default(),
            "advanced.node_dist_mirror_url" => {
                let url = s.trim();
                *s = if valid_url(url, row.relative()) {
                    url.trim_end_matches('/').to_owned()
                } else {
                    String::new()
                };
            }
            "browser.home_page" => {
                let url = s.trim();
                if !url.is_empty() && !valid_url(url, row.relative()) {
                    return Err(SettingsIssue::new(
                        layer,
                        key,
                        Problem::InvalidValue,
                        "HTTP or HTTPS URL up to 2048 characters",
                    )
                    .into());
                }
                *s = url.to_owned();
            }
            "advanced.http_proxy_bypass_rules" => {
                if s.chars().count() > 4096 {
                    return Err(SettingsIssue::new(
                        layer,
                        key,
                        Problem::InvalidValue,
                        "at most 4096 characters",
                    )
                    .into());
                }
                *s = s
                    .lines()
                    .map(|line| {
                        line.split([',', ';'])
                            .map(str::trim)
                            .filter(|v| !v.is_empty())
                            .collect::<Vec<_>>()
                            .join(",")
                    })
                    .filter(|line| !line.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n");
            }
            _ => {}
        }
    }
    value = super::layers::normalize(row, &value);
    let base = patch::read(path)?;
    let raw = base.0.as_deref().unwrap_or_default();
    let mut doc = raw
        .trim_start_matches('\u{feff}')
        .parse::<DocumentMut>()
        .map_err(|_| SaveError::Document)?;
    // Convert the entire legacy list in the same transaction as the first flag edit.
    if key.starts_with("agents.attention.notify.") {
        if let Some(old) = doc
            .get_mut("agents")
            .and_then(|a| a.get_mut("attention"))
            .and_then(|a| a.get_mut("notify"))
            .and_then(Item::as_value_mut)
            .filter(|v| v.is_array())
        {
            let events = old
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().map(Value::from).ok_or(SaveError::Document))
                .collect::<Result<Vec<_>, _>>()?;
            let flags = super::layers::notification_flags(&Value::Array(events))
                .ok_or(SaveError::Document)?;
            let mut table = toml_edit::InlineTable::new();
            for (name, enabled) in flags {
                table.insert(name, enabled.as_bool().unwrap().into());
            }
            let mut new = toml_edit::Value::InlineTable(table);
            *new.decor_mut() = old.decor().clone();
            *old = new;
        }
    }
    if key.starts_with("agents.cleanup.")
        && doc.get("agents").and_then(|a| a.get("cleanup")).is_none()
    {
        let defaults = super::layers::defaults(super::Platform::current());
        let source = toml::to_string(&defaults["cleanup"]).map_err(|_| SaveError::Document)?;
        let policy = source
            .parse::<DocumentMut>()
            .map_err(|_| SaveError::Document)?
            .into_table();
        doc.entry("agents")
            .or_insert(Item::Table(Table::new()))
            .as_table_like_mut()
            .ok_or(SaveError::Document)?
            .insert("cleanup", Item::Table(policy));
    }
    let mut t: &mut dyn toml_edit::TableLike = doc.as_table_mut();
    let mut parts = key.split('.').peekable();
    while let Some(k) = parts.next() {
        if parts.peek().is_none() {
            let source = toml::to_string(&toml::Table::from_iter([("x".into(), value.clone())]))
                .map_err(|_| SaveError::Document)?;
            let mut new = source
                .parse::<DocumentMut>()
                .map_err(|_| SaveError::Document)?
                .remove("x")
                .ok_or(SaveError::Document)?;
            if let Some(old) = t.get_mut(k) {
                if let (Some(a), Some(b)) = (old.as_value(), new.as_value_mut()) {
                    *b.decor_mut() = a.decor().clone()
                }
                *old = new;
            } else {
                t.insert(k, new);
            }
            break;
        }
        if !t.contains_key(k) {
            t.insert(k, Item::Table(Table::new()));
        }
        t = t
            .get_mut(k)
            .and_then(Item::as_table_like_mut)
            .ok_or(SaveError::Document)?;
    }
    install(path, layer, &base, doc)?;
    Ok(value)
}

impl Writer {
    /// Clear just one registered setting without rebuilding neighboring sections.
    pub fn clear(self, path: &Path, layer: Layer, key: &str) -> Result<(), SaveError> {
        writable(layer, self, key)?;
        let base = patch::read(path)?;
        let Some(raw) = base.0.as_deref() else {
            return Ok(());
        };
        let mut doc = raw
            .trim_start_matches('\u{feff}')
            .parse::<DocumentMut>()
            .map_err(|_| SaveError::Document)?;
        let mut table: &mut dyn toml_edit::TableLike = doc.as_table_mut();
        let mut parts = key.split('.');
        let leaf = parts.next_back().ok_or(SaveError::Document)?;
        for part in parts {
            let Some(item) = table.get_mut(part) else {
                return Ok(());
            };
            table = item.as_table_like_mut().ok_or(SaveError::Document)?;
        }
        if table.remove(leaf).is_none() {
            return Ok(());
        }
        install(path, layer, &base, doc)
    }
}
fn install(
    path: &Path,
    layer: Layer,
    base: &patch::Revision,
    doc: DocumentMut,
) -> Result<(), SaveError> {
    let raw = base.0.as_deref().unwrap_or_default();
    let mut text = doc.to_string();
    if raw.starts_with('\u{feff}') {
        text.insert(0, '\u{feff}')
    }
    if !raw.is_empty() && !raw.ends_with('\n') && text.ends_with('\n') {
        text.pop();
    }
    if raw.contains("\r\n") {
        text = text.replace("\r\n", "\n").replace('\n', "\r\n")
    }
    let mut candidate = LayeredRaw::new();
    let target = if layer == Layer::L1 {
        &mut candidate.l1
    } else {
        &mut candidate.l3
    };
    *target = toml::from_str(&text).map_err(|_| SaveError::Document)?;
    AgentSettings::resolve_checked(&candidate)?;
    patch::install(path, base, text)?;
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ProxyUrlError {
    #[error("proxy URL exceeds 2048 characters")]
    OverLength,
    #[error("invalid proxy URL syntax")]
    InvalidSyntax,
    #[error("unsupported proxy protocol")]
    UnsupportedProtocol,
    #[error("missing proxy host")]
    MissingHost,
}

/// Return the normalized setting, never including input in diagnostics.
pub fn validate_proxy_url(input: &str) -> Result<String, ProxyUrlError> {
    use ProxyUrlError::*;
    let url = input.trim();
    if url.is_empty() {
        return Ok(String::new());
    }
    if url.chars().count() > 2048 {
        return Err(OverLength);
    }
    let (scheme, rest) = url.split_once("://").ok_or(InvalidSyntax)?;
    if !scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        || !scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
        || rest.contains(['\\', '?', '#'])
        || url.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(InvalidSyntax);
    }
    if !matches!(
        scheme.to_ascii_lowercase().as_str(),
        "http" | "https" | "socks" | "socks4" | "socks4a" | "socks5" | "socks5h"
    ) {
        return Err(UnsupportedProtocol);
    }
    let authority = rest.split('/').next().unwrap_or_default();
    let host = if let Some((info, host)) = authority.rsplit_once('@') {
        if info.is_empty() || info.contains(['@', '[', ']']) {
            return Err(InvalidSyntax);
        }
        host
    } else {
        authority
    };
    if host.is_empty() || host.starts_with(':') {
        return Err(MissingHost);
    }
    if !valid_host_port(host) || host.contains(['%', '<', '>', '^', '|', '"']) {
        return Err(InvalidSyntax);
    }
    Ok(url.trim_end_matches('/').to_owned())
}

/// Mask the entire userinfo, including percent-encoded credentials.
pub fn redact_proxy_url(url: &str) -> String {
    let (prefix, rest) = url.find("://").map_or(("", url), |i| url.split_at(i + 3));
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    match authority.rfind('@') {
        Some(i) => format!("{prefix}***{}", &rest[i..]),
        None => url.to_owned(),
    }
}

fn valid_url(url: &str, key: &str) -> bool {
    let Some((scheme, rest)) = url.split_once("://") else {
        return false;
    };
    let scheme = scheme.to_ascii_lowercase();
    let home = key == "browser.home_page";
    if url.chars().count() > 2048
        || url.contains('\\')
        || (!home && rest.contains(['?', '#']))
        || url.chars().any(|c| c.is_control() || c.is_whitespace())
        || (key == "advanced.node_dist_mirror_url" && scheme != "https")
        || (home && !matches!(scheme.as_str(), "http" | "https"))
    {
        return false;
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.contains('@') {
        return false;
    }
    valid_host_port(authority)
}

fn valid_host_port(authority: &str) -> bool {
    if authority.starts_with('[') {
        return authority.parse::<std::net::SocketAddrV6>().is_ok()
            || authority
                .strip_suffix(']')
                .is_some_and(|s| s[1..].parse::<std::net::Ipv6Addr>().is_ok());
    }
    let (host, port) = authority
        .split_once(':')
        .map_or((authority, None), |(h, p)| (h, Some(p)));
    !host.is_empty()
        && !host.contains(['[', ']'])
        && port.is_none_or(|p| p.bytes().all(|b| b.is_ascii_digit()) && p.parse::<u16>().is_ok())
}

#[test]
fn url_save_policy() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("settings.toml");
    let save = |key, url: &str| Writer::LocalCli.save(&path, Layer::L1, key, url.into());
    let home = "agents.browser.home_page";
    for url in [
        "javascript:alert(1)",
        "file:///etc/passwd",
        "data:,x",
        "https:///path",
        &format!("https://a/{}", "x".repeat(2048)),
    ] {
        assert!(matches!(save(home, url), Err(SaveError::Invalid(_))));
    }
    for url in ["", "https://example.com", "HTTP://example.com/?a#b"] {
        assert_eq!(save(home, url).unwrap().as_str(), Some(url));
    }
    for url in ["socks4a://proxy.test:1080", "socks5h://proxy.test:1080"] {
        assert_eq!(
            save("agents.advanced.http_proxy_url", url)
                .unwrap()
                .as_str(),
            Some(url)
        );
        assert!(save(home, url).is_err());
    }
    for key in [
        "agents.advanced.http_proxy_url",
        "agents.advanced.node_dist_mirror_url",
    ] {
        for bad in [
            "not-a-valid://[url",
            "https://user@@host",
            "https://host?q",
            "https://host#f",
            &format!("https://a/{}", "x".repeat(2048)),
        ] {
            assert_eq!(save(key, bad).unwrap().as_str(), Some(""));
        }
        assert_eq!(
            save(key, "https://example.com/").unwrap().as_str(),
            Some("https://example.com")
        );
    }
    assert_eq!(
        save("agents.advanced.node_dist_mirror_url", "http://example.com")
            .unwrap()
            .as_str(),
        Some("")
    );
}

#[test]
fn proxy_credentials_and_failures() {
    use ProxyUrlError::*;
    for (url, expected) in [
        ("ftp://host", UnsupportedProtocol),
        ("host", InvalidSyntax),
        ("http://user:pass@:80", MissingHost),
        ("https://[bad", InvalidSyntax),
        ("https://host:+80", InvalidSyntax),
        ("https://bad|host", InvalidSyntax),
        ("http://host:99999", InvalidSyntax),
        (&"x".repeat(2049), OverLength),
    ] {
        assert_eq!(validate_proxy_url(url), Err(expected));
    }
    assert_eq!(
        validate_proxy_url("  socks5://user:p%40ss@[::1]:8080/ ").unwrap(),
        "socks5://user:p%40ss@[::1]:8080"
    );
    assert_eq!(
        redact_proxy_url("socks5://user:p%40ss@[::1]:8080"),
        "socks5://***@[::1]:8080"
    );
    assert_eq!(redact_proxy_url("https://host/path"), "https://host/path");
}
