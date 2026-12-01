use std::{
    cell::RefCell,
    net::{IpAddr, SocketAddr},
    time::Duration,
};
use vibe_core::spot::{SpotEndpointDecl, SpotRegistryConfig, SpotTransportKind as K};
use vibe_registry::spot::*;
#[derive(Default)]
struct Mock {
    bad: Option<&'static str>,
    links: Vec<&'static str>,
    dns: RefCell<Vec<String>>,
    probes: RefCell<Vec<String>>,
}
impl RedirectResolver for Mock {
    fn resolve_host(&self, host: &str, _: u16, _: Duration) -> Result<Vec<IpAddr>, SpotRouteError> {
        self.dns.borrow_mut().push(host.into());
        let mut ips = vec!["8.8.8.8".parse().unwrap()];
        if host == "blocked.example" {
            ips.push(self.bad.unwrap().parse().unwrap());
        }
        Ok(ips)
    }
    fn probe_redirect(
        &self,
        u: &reqwest::Url,
        addrs: &[SocketAddr],
        time: Duration,
    ) -> Result<Option<String>, SpotRouteError> {
        assert_eq!(addrs, ["8.8.8.8:443".parse::<SocketAddr>().unwrap()]);
        assert!(time <= Duration::from_secs(10));
        let mut calls = self.probes.borrow_mut();
        let next = self.links.get(calls.len()).map(|s| s.to_string());
        calls.push(u.to_string());
        Ok(next)
    }
}
fn config(url: &str, k: Option<K>) -> SpotRegistryConfig {
    SpotRegistryConfig {
        carrier: None,
        registry: SpotEndpointDecl {
            url: Some(url.into()),
            r#type: k,
        },
        data: None,
        depth: None,
        account: None,
        repo_id: None,
        key_ref: None,
    }
}
#[test]
fn spot_endpoint_matrix() {
    for a in [K::Telegram, K::Torrent] {
        for b in [K::Telegram, K::Torrent] {
            let m = Mock::default();
            let mut c = config("https://t.me/Sample", Some(a));
            c.data = Some(SpotEndpointDecl {
                url: None,
                r#type: Some(b),
            });
            let res = resolve_spot_route(&c, None, &m, Default::default());
            if a == K::Telegram {
                assert_eq!(
                    res.unwrap().peer,
                    CanonicalPeer::PublicUsername("sample".into())
                );
            } else {
                assert_eq!(
                    res.unwrap_err(),
                    SpotRouteError::UnsupportedPair {
                        registry: a,
                        data: b
                    }
                );
            }
            assert!(m.dns.borrow().is_empty() && m.probes.borrow().is_empty());
        }
    }
    let resolve =
        |m: &Mock, url: &str, k| resolve_spot_route(&config(url, k), None, m, Default::default());
    let m = Mock {
        links: vec!["/two", "https://telegram.me/Test"],
        ..Default::default()
    };
    assert_eq!(
        resolve(&m, "https://short.example/start", None).unwrap_err(),
        SpotRouteError::AmbiguousShortUrl
    );
    assert_eq!(
        resolve(&m, "https://short.example/start", Some(K::Telegram))
            .unwrap()
            .peer,
        CanonicalPeer::PublicUsername("test".into())
    );
    assert_eq!(m.probes.borrow().len(), 2);
    for bad in [
        "127.0.0.1",
        "10.0.0.1",
        "169.254.1.1",
        "100.64.0.1",
        "::ffff:127.0.0.1",
        "fc00::1",
        "fe80::1",
        "192.0.2.1",
        "ff02::1",
    ] {
        for initial in [true, false] {
            let m = Mock {
                bad: Some(bad),
                links: vec!["https://blocked.example/t"],
                ..Default::default()
            };
            let u = if initial {
                "https://blocked.example/t"
            } else {
                "https://start.example/t"
            };
            assert_eq!(
                resolve(&m, u, Some(K::Telegram)).unwrap_err(),
                SpotRouteError::UnsafeDestination
            );
            assert_eq!(m.probes.borrow().len(), usize::from(!initial));
        }
    }
    for (next, err) in [
        ("http://example.com/t", SpotRouteError::UnsafeDestination),
        ("https://x:y@t.me/abc", SpotRouteError::UnsafeDestination),
        ("https://start.example/", SpotRouteError::Cycle),
        ("magnet:?xt=urn:btih:abc", SpotRouteError::TransportMismatch),
    ] {
        let m = Mock {
            links: vec![next],
            ..Default::default()
        };
        assert_eq!(
            resolve(&m, "https://start.example/", Some(K::Telegram)).unwrap_err(),
            err
        );
    }
    let m = Mock::default();
    let mut c = config("https://t.me/+privateCanary", None);
    assert_eq!(
        resolve_spot_route(
            &c,
            Some(&CanonicalPeer::PublicUsername("other".into())),
            &m,
            Default::default()
        )
        .unwrap_err(),
        SpotRouteError::EnrolledPeerChanged
    );
    c.data = Some(SpotEndpointDecl {
        url: Some("https://t.me/other".into()),
        r#type: None,
    });
    assert_eq!(
        resolve_spot_route(&c, None, &m, Default::default()).unwrap_err(),
        SpotRouteError::DifferentPeers
    );
    assert!(
        !format!(
            "{:?}",
            CanonicalPeer::PrivateInviteHash("privateCanary".into())
        )
        .contains("privateCanary")
    );
    assert_eq!(
        resolve(&m, "https://short.example/", Some(K::Telegram)).unwrap_err(),
        SpotRouteError::TransportMismatch
    );
    assert_eq!(
        resolve_spot_route(
            &config("https://short.example/", Some(K::Telegram)),
            None,
            &m,
            RedirectLimits {
                max_hops: 0,
                ..Default::default()
            }
        )
        .unwrap_err(),
        SpotRouteError::HopLimit
    );
}

#[test]
fn torrent_data_does_not_probe_telegram_shorteners() {
    let m = Mock::default();
    for endpoint in [
        None,
        Some("http://127.0.0.1:7070/announce"),
        Some("udp://127.0.0.1:6969/announce"),
        Some("https://example.test/a.torrent"),
        Some("magnet:?xt=urn:btih:deadbeef"),
        Some("spot://torrent/local"),
    ] {
        let mut c = config("https://t.me/Sample", None);
        c.data = Some(SpotEndpointDecl {
            r#type: Some(K::Torrent),
            url: endpoint.map(str::to_string),
        });
        assert!(resolve_spot_route(&c, None, &m, Default::default()).is_ok());
        assert_eq!(
            resolve_spot_route(
                &c,
                Some(&CanonicalPeer::PublicUsername("other".into())),
                &m,
                Default::default()
            )
            .unwrap_err(),
            SpotRouteError::EnrolledPeerChanged
        );
    }
    assert!(m.dns.borrow().is_empty() && m.probes.borrow().is_empty());
}
