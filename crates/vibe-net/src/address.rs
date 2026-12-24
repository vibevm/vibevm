#![deny(unsafe_code)]
use std::net::{IpAddr, Ipv6Addr};
fn port(s: &str) -> bool {
    !s.starts_with('0') && s.bytes().all(|b| b.is_ascii_digit()) && s.parse::<u16>().is_ok()
}
pub fn valid(input: &str) -> bool {
    let s = input.trim();
    if s.is_empty()
        || s.len() > 2048
        || s.chars()
            .any(|c| c.is_control() || c.is_whitespace() || c == '\\')
    {
        return false;
    }
    let host = if let Some((scheme, tail)) = s.split_once("://") {
        if !matches!(scheme, "http" | "https" | "ws" | "wss") || url::Url::parse(s).is_err() {
            return false;
        }
        tail.split(['/', '?', '#']).next().unwrap()
    } else {
        s
    };
    if let Some(v) = host.strip_prefix('[') {
        return v.split_once(']').is_some_and(|(addr, suffix)| {
            addr.parse::<Ipv6Addr>()
                .is_ok_and(|a| !IpAddr::V6(a).to_canonical().is_unspecified())
                && (suffix.is_empty() || suffix.strip_prefix(':').is_some_and(port))
        });
    }
    if let Ok(a) = host.parse::<IpAddr>() {
        return !a.to_canonical().is_unspecified();
    }
    let h = if let Some((h, p)) = host.split_once(':') {
        if !port(p) {
            return false;
        }
        h
    } else {
        host
    };
    if let Ok(a) = h.parse::<std::net::Ipv4Addr>() {
        return !a.is_unspecified();
    }
    let last = h.rsplit('.').next().unwrap().to_ascii_lowercase();
    h.len() <= 253
        && !last.bytes().all(|b| b.is_ascii_digit())
        && !last
            .strip_prefix("0x")
            .is_some_and(|s| s.bytes().all(|b| b.is_ascii_hexdigit()))
        && h.split('.').all(|l| {
            !l.is_empty()
                && l.len() <= 63
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}
#[test]
fn endpoints() {
    for x in [
        "1.2.3.4:80",
        "[::1]:443",
        "localhost",
        " wss://a.test:32/path ",
        "2001:db8::1",
    ] {
        assert!(valid(x), "{x}")
    }
    for x in [
        "::",
        "0.0.0.0:90",
        "a.123",
        "x.0xff",
        "*",
        "x:01",
        "ws://[::]",
        "a a",
        "x:65536",
    ] {
        assert!(!valid(x), "{x}")
    }
}
