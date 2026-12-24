#![deny(unsafe_code)]
use std::net::{IpAddr, SocketAddr};
use url::Url;
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    BlockedAddress,
    InvalidUrl,
    Policy,
    Unavailable,
    Deadline,
    Redirects,
}
use Refusal::*;
pub fn public(a: IpAddr) -> bool {
    match a.to_canonical() {
        IpAddr::V4(v) => {
            let [a, b, c, _] = v.octets();
            !(v.is_private()
                || v.is_loopback()
                || v.is_link_local()
                || v.is_documentation()
                || a == 0
                || a >= 224
                || a == 100 && (64..128).contains(&b)
                || a == 198 && (18..=19).contains(&b)
                || a == 192 && (b == 0 && c == 0 || b == 88 && c == 99))
        }
        IpAddr::V6(v) => {
            let [a, b, ..] = v.segments();
            (0x2000..0x4000).contains(&a)
                && a != 0x2002
                && !(a == 0x2001 && (b == 0xdb8 || b < 0x200))
                && !(a == 0x3fff && b < 0x1000)
        }
    }
}
pub fn target(u: &Url, secure: bool) -> Result<(), Refusal> {
    if !(u.scheme() == "https" || !secure && u.scheme() == "http")
        || !u.username().is_empty()
        || u.password().is_some()
        || u.port() == Some(0)
    {
        return Err(InvalidUrl);
    }
    let host = u
        .host_str()
        .ok_or(InvalidUrl)?
        .trim_end_matches('.')
        .trim_matches(['[', ']']);
    if host.is_empty()
        || ["localhost", "internal", "local"].contains(&host)
        || [".localhost", ".internal", ".local"]
            .iter()
            .any(|suffix| host.ends_with(suffix))
        || host.parse().is_ok_and(|a| !public(a))
    {
        return Err(BlockedAddress);
    }
    Ok(())
}
pub fn records(addresses: Vec<SocketAddr>) -> Result<Vec<SocketAddr>, Refusal> {
    if addresses.is_empty() || addresses.iter().any(|a| !public(a.ip())) {
        Err(BlockedAddress)
    } else {
        Ok(addresses)
    }
}
#[test]
fn block() {
    for addr in [
        "0.0.0.0",
        "127.1.1.1",
        "10.1.1.1",
        "169.254.169.254",
        "::ffff:169.254.169.254",
        "::1",
        "100.90.1.1",
        "224.0.0.1",
        "fc00::",
        "ff00::",
        "fe80::",
        "::",
    ] {
        assert!(!public(addr.parse().unwrap()), "{addr}")
    }
    for u in [
        "http://a.localhost...",
        "https://[::1]",
        "http://x.internal",
        "http://user@a.test",
        "http://0x7f000001",
    ] {
        assert!(target(&Url::parse(u).unwrap(), false).is_err())
    }
    assert!(records(vec![]).is_err());
    assert!(
        records(vec![
            "8.8.8.8:80".parse().unwrap(),
            "[::1]:80".parse().unwrap()
        ])
        .is_err()
    );
    assert!(public("2606:4700:4700::1111".parse().unwrap()))
}
