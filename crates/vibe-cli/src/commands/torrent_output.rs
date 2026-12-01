//! Public-only tracker validation and secret-free torrent presentation.
use anyhow::{Result, bail};

/// Accept only public announce endpoints, never account credentials or passkeys.
pub(crate) fn validate_tracker(value: &str) -> Result<()> {
    let invalid = || {
        anyhow::anyhow!(
            "expected a public http, https, or udp tracker announce URL without credentials, passkeys, query, or fragment"
        )
    };
    let url = reqwest::Url::parse(value).map_err(|_| invalid())?;
    let raw_path = value
        .split_once("://")
        .and_then(|(_, rest)| rest.find('/').map(|index| &rest[index..]))
        .unwrap_or_default();
    if !matches!(raw_path, "" | "/" | "/announce" | "/announce/")
        || value.contains(['%', '\\'])
        || value.len() > 2048
        || value.chars().any(char::is_control)
        || !matches!(url.scheme(), "http" | "https" | "udp")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || !matches!(url.path(), "" | "/" | "/announce" | "/announce/")
    {
        bail!(invalid());
    }
    Ok(())
}

/// Never show opaque paths, query values, fragments, or embedded credentials.
pub(crate) fn safe_tracker(value: &str) -> String {
    if validate_tracker(value).is_ok() {
        value.to_owned()
    } else {
        "[redacted tracker]".into()
    }
}

/// Keep only a valid BitTorrent infohash and public tracker endpoints for sharing.
pub(crate) fn safe_magnet(value: &str) -> String {
    let Ok(url) = reqwest::Url::parse(value) else {
        return "[redacted magnet]".into();
    };
    if url.scheme() != "magnet" {
        return "[redacted magnet]".into();
    }
    let pairs: Vec<_> = url.query_pairs().collect();
    let Some(hash) = pairs.iter().find_map(|(key, value)| {
        (key == "xt")
            .then(|| value.strip_prefix("urn:btih:"))
            .flatten()
            .filter(|hash| hash.len() == 40 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
    }) else {
        return "[redacted magnet]".into();
    };
    let mut magnet = format!("magnet:?xt=urn:btih:{hash}");
    for (key, tracker) in &pairs {
        if key == "tr" && validate_tracker(tracker).is_ok() {
            let query = reqwest::Url::parse("https://example.invalid").map_or_else(
                |_| String::new(),
                |mut url| {
                    url.query_pairs_mut().append_pair("tr", tracker);
                    url.query().unwrap_or_default().to_owned()
                },
            );
            if !query.is_empty() {
                magnet.push('&');
                magnet.push_str(&query);
            }
        }
    }
    magnet
}

#[cfg(test)]
#[path = "torrent_output_tests.rs"]
mod tests;
