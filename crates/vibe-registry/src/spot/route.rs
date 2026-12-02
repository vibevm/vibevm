specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-ROUTE");
use reqwest::Url;
use std::{
    collections::HashSet,
    fmt,
    net::{IpAddr, SocketAddr, ToSocketAddrs},
    time::{Duration, Instant},
};
use vibe_core::spot::{SpotRegistryConfig, SpotTransportKind as Kind};

/// Stable route identity; a private invite is always redacted when formatted.
#[derive(Clone, PartialEq, Eq)]
pub enum CanonicalPeer {
    PublicUsername(String),
    PrivateInviteHash(String),
    LocalLocatorRef(String),
    PrivateChannelId(i64),
}
impl fmt::Debug for CanonicalPeer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}
impl fmt::Display for CanonicalPeer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PrivateChannelId(id) => write!(f, "c/{id}"),
            Self::PublicUsername(s) | Self::LocalLocatorRef(s) => f.write_str(s),
            Self::PrivateInviteHash(_) => f.write_str("[REDACTED]"),
        }
    }
}
/// Redacted route failure; no untrusted locator is carried in errors.
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-ROUTE"
)]
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum SpotRouteError {
    #[error(
        "opaque Spot URL requires an explicit type (telegram or torrent; spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-ROUTE)"
    )]
    AmbiguousShortUrl,
    #[error(
        "unsupported Spot transport pair {registry:?}/{data:?} (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-ROUTE)"
    )]
    UnsupportedPair { registry: Kind, data: Kind },
    #[error(
        "unsafe Spot redirect destination (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-ROUTE)"
    )]
    UnsafeDestination,
    #[error(
        "Spot transport mismatch (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-ROUTE)"
    )]
    TransportMismatch,
    #[error(
        "Spot routes reach different peers (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-ROUTE)"
    )]
    DifferentPeers,
    #[error(
        "enrolled Spot peer changed (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-HEAD)"
    )]
    EnrolledPeerChanged,
    #[error(
        "Spot redirect cycle (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-ROUTE)"
    )]
    Cycle,
    #[error(
        "Spot redirect hop limit exceeded (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-ROUTE)"
    )]
    HopLimit,
    #[error(
        "Spot route deadline expired (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-ROUTE)"
    )]
    Timeout,
    #[error(
        "Spot endpoint resolution failed (spec://org.vibevm.core/vibevm/modules/vibe-registry/PROP-086#SPOT-ROUTE)"
    )]
    Fetch,
}
/// Limits shared across both endpoints of one route resolution.
#[derive(Clone, Copy)]
pub struct RedirectLimits {
    pub max_hops: usize,
    pub max_total_time: Duration,
}
impl Default for RedirectLimits {
    fn default() -> Self {
        Self {
            max_hops: 5,
            max_total_time: Duration::from_secs(10),
        }
    }
}
/// Injected DNS and HTTPS I/O. Probes must use only the supplied socket addresses.
///
/// ```
/// use vibe_core::spot::{SpotEndpointDecl, SpotRegistryConfig};
/// use vibe_registry::spot::{
///     CanonicalPeer, HttpsRedirectResolver, RedirectLimits, RedirectResolver, resolve_spot_route,
/// };
///
/// let cfg = SpotRegistryConfig {
///     carrier:None,
///     registry: SpotEndpointDecl { r#type: None, url: Some("https://t.me/demo_spot".into()) },
///     data: None,
///     depth: None,
///     account: None,
///     repo_id: None,
///     key_ref: None,
/// };
/// let resolver: &dyn RedirectResolver = &HttpsRedirectResolver;
/// let resolved = resolve_spot_route(&cfg, None, resolver, RedirectLimits::default()).unwrap();
/// assert_eq!(resolved.peer, CanonicalPeer::PublicUsername("demo_spot".into()));
/// ```
pub trait RedirectResolver {
    fn resolve_host(
        &self,
        host: &str,
        port: u16,
        timeout: Duration,
    ) -> Result<Vec<IpAddr>, SpotRouteError>;
    fn probe_redirect(
        &self,
        url: &Url,
        vetted: &[SocketAddr],
        timeout: Duration,
    ) -> Result<Option<String>, SpotRouteError>;
}
/// An anonymous, TLS-verifying HTTPS probe with DNS pinned per hop.
pub struct HttpsRedirectResolver;
impl RedirectResolver for HttpsRedirectResolver {
    fn resolve_host(
        &self,
        host: &str,
        port: u16,
        timeout: Duration,
    ) -> Result<Vec<IpAddr>, SpotRouteError> {
        let host = host.to_owned();
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        std::thread::Builder::new()
            .spawn(move || {
                let result = (host.as_str(), port)
                    .to_socket_addrs()
                    .map(|v| v.map(|s| s.ip()).collect());
                let _ = tx.send(result);
            })
            .map_err(|_| SpotRouteError::Fetch)?;
        rx.recv_timeout(timeout)
            .map_err(|_| SpotRouteError::Timeout)?
            .map_err(|_| SpotRouteError::Fetch)
    }
    fn probe_redirect(
        &self,
        url: &Url,
        vetted: &[SocketAddr],
        timeout: Duration,
    ) -> Result<Option<String>, SpotRouteError> {
        let host = url.host_str().ok_or(SpotRouteError::UnsafeDestination)?;
        let c = reqwest::blocking::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .resolve_to_addrs(host, vetted)
            .timeout(timeout)
            .build()
            .map_err(|_| SpotRouteError::Fetch)?;
        let r = c.head(url.clone()).send().map_err(|e| {
            if e.is_timeout() {
                SpotRouteError::Timeout
            } else {
                SpotRouteError::Fetch
            }
        })?;
        if matches!(r.status().as_u16(), 301 | 302 | 303 | 307 | 308) {
            return r
                .headers()
                .get("location")
                .and_then(|s| s.to_str().ok())
                .map(|s| Some(s.to_owned()))
                .ok_or(SpotRouteError::Fetch);
        }
        Ok(None)
    }
}
fn global(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            let [a, b, c, _] = v.octets();
            !(a == 0
                || a == 10
                || a == 127
                || a >= 224
                || (a == 100 && (64..128).contains(&b))
                || (a == 169 && b == 254)
                || (a == 172 && (16..32).contains(&b))
                || (a == 192
                    && (b == 168 || (b == 0 && matches!(c, 0 | 2)) || (b == 88 && c == 99)))
                || (a == 198 && (matches!(b, 18 | 19) || (b == 51 && c == 100)))
                || (a == 203 && b == 0 && c == 113))
        }
        IpAddr::V6(v) => {
            if let Some(v4) = v.to_ipv4_mapped() {
                return global(IpAddr::V4(v4));
            }
            let s = v.segments();
            s[0] & 0xe000 == 0x2000
                && !(s[0] == 0x2001 && (s[1] < 0x200 || s[1] == 0xdb8))
                && s[0] != 0x2002
                && !(s[0] == 0x3fff && s[1] < 0x1000)
        }
    }
}
/// Reject local names, absent DNS answers and mixed public/private answers.
pub fn check_public_host_and_ip(host: &str, ips: &[IpAddr]) -> Result<(), SpotRouteError> {
    let h = host
        .trim_end_matches('.')
        .trim_matches(['[', ']'])
        .to_ascii_lowercase();
    if h.is_empty()
        || ["localhost", "local", "internal"]
            .iter()
            .any(|s| h == *s || h.ends_with(&format!(".{s}")))
        || h.parse::<IpAddr>().is_ok_and(|i| !global(i))
        || ips.is_empty()
        || !ips.iter().copied().all(global)
    {
        return Err(SpotRouteError::UnsafeDestination);
    }
    Ok(())
}
fn token(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}
/// Telegram internal share links may append a topic and message number.
pub(crate) fn channel_id_path(path: &str) -> Option<i64> {
    let mut segments = path.trim_end_matches('/').strip_prefix("c/")?.split('/');
    let number = |s: &str| {
        (!s.is_empty() && s.bytes().all(|c| c.is_ascii_digit()))
            .then(|| s.parse::<i64>().ok())
            .flatten()
            .filter(|id| *id > 0)
    };
    let id = number(segments.next()?)?;
    for (i, segment) in segments.enumerate() {
        if i >= 2 || number(segment).is_none() {
            return None;
        }
    }
    Some(id)
}
fn peer(u: &Url) -> Option<CanonicalPeer> {
    if !u.username().is_empty() || u.password().is_some() || u.port().is_some() {
        return None;
    }
    let path = u.path().trim_start_matches('/');
    let public = |s: &str| {
        (!s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'))
            .then(|| CanonicalPeer::PublicUsername(s.to_ascii_lowercase()))
    };
    let private = |s: &str| token(s).then(|| CanonicalPeer::PrivateInviteHash(s.into()));
    match (u.scheme(), u.host_str()) {
        ("https", Some("t.me" | "telegram.me")) => {
            if let Some(hash) = path
                .strip_prefix('+')
                .or_else(|| path.strip_prefix("joinchat/"))
            {
                private(hash)
            } else {
                channel_id_path(path)
                    .map(CanonicalPeer::PrivateChannelId)
                    .or_else(|| public(path))
            }
        }
        ("tg", Some("resolve")) => u
            .query_pairs()
            .find(|(k, _)| k == "domain")
            .and_then(|(_, v)| public(&v)),
        ("tg", Some("join")) => u
            .query_pairs()
            .find(|(k, _)| k == "invite")
            .and_then(|(_, v)| private(&v)),
        ("spot" | "spot-ref", Some("telegram")) if token(path) => {
            Some(CanonicalPeer::LocalLocatorRef(path.into()))
        }
        _ => None,
    }
}
/// Infer only recognized direct locators; generic shorteners need an explicit type.
pub fn infer_transport_kind(raw: &str) -> Option<Kind> {
    let normalized = crate::spot::normalize_social_spot_url(raw);
    let raw = normalized.as_deref().unwrap_or(raw);
    let u = Url::parse(raw).ok()?;
    if peer(&u).is_some() {
        Some(Kind::Telegram)
    } else if (u.scheme() == "magnet"
        && u.query_pairs().any(|(k, v)| {
            k == "xt"
                && ["urn:btih:", "urn:btmh:"]
                    .iter()
                    .any(|p| v.strip_prefix(p).is_some_and(|h| !h.is_empty()))
        }))
        || (u.scheme() == "udp" && u.host_str().is_some())
        || (u.scheme() == "https" && u.path().ends_with(".torrent"))
        || (matches!(u.scheme(), "spot" | "spot-ref")
            && u.host_str() == Some("torrent")
            && token(u.path().trim_start_matches('/')))
    {
        Some(Kind::Torrent)
    } else {
        None
    }
}
/// Supported registry/data pair with its common peer identity.
#[derive(Debug)]
pub struct ResolvedSpotRoute {
    pub peer: CanonicalPeer,
}
/// Resolve both endpoints under one bounded budget before session access.
pub fn resolve_spot_route(
    c: &SpotRegistryConfig,
    enrolled: Option<&CanonicalPeer>,
    r: &dyn RedirectResolver,
    limits: RedirectLimits,
) -> Result<ResolvedSpotRoute, SpotRouteError> {
    let reg = c
        .registry
        .url
        .as_deref()
        .ok_or(SpotRouteError::UnsafeDestination)?;
    let data = c
        .data
        .as_ref()
        .and_then(|e| e.url.as_deref())
        .unwrap_or(reg);
    let kind = |raw: &str, k: Option<Kind>| {
        k.or_else(|| infer_transport_kind(raw))
            .ok_or(SpotRouteError::AmbiguousShortUrl)
    };
    let rk = kind(reg, c.registry.r#type)?;
    let dk = kind(
        data,
        c.data
            .as_ref()
            .and_then(|e| e.r#type)
            .or((data == reg).then_some(rk)),
    )?;
    if rk != Kind::Telegram {
        return Err(SpotRouteError::UnsupportedPair {
            registry: rk,
            data: dk,
        });
    }
    let start = Instant::now();
    let remaining = || {
        limits
            .max_total_time
            .checked_sub(start.elapsed())
            .filter(|t| !t.is_zero())
            .ok_or(SpotRouteError::Timeout)
    };
    let mut hops = 0;
    let mut resolve = |raw: &str| {
        let normalized = super::normalize_social_spot_url(raw);
        let mut url = Url::parse(normalized.as_deref().unwrap_or(raw))
            .map_err(|_| SpotRouteError::UnsafeDestination)?;
        let mut seen = HashSet::new();
        loop {
            remaining()?;
            if !url.username().is_empty() || url.password().is_some() {
                return Err(SpotRouteError::UnsafeDestination);
            }
            if let Some(peer) = peer(&url) {
                return Ok(peer);
            }
            if infer_transport_kind(url.as_str()) == Some(Kind::Torrent) {
                return Err(SpotRouteError::TransportMismatch);
            }
            if url.scheme() != "https" {
                return Err(SpotRouteError::UnsafeDestination);
            }
            url.set_fragment(None);
            if !seen.insert(url.clone()) {
                return Err(SpotRouteError::Cycle);
            }
            if hops >= limits.max_hops {
                return Err(SpotRouteError::HopLimit);
            }
            let host = url
                .host_str()
                .ok_or(SpotRouteError::UnsafeDestination)?
                .trim_matches(['[', ']']);
            let port = url
                .port_or_known_default()
                .ok_or(SpotRouteError::UnsafeDestination)?;
            let ips = if let Ok(ip) = host.parse() {
                vec![ip]
            } else {
                r.resolve_host(host, port, remaining()?)?
            };
            check_public_host_and_ip(host, &ips)?;
            let addrs = ips
                .into_iter()
                .map(|i| SocketAddr::new(i, port))
                .collect::<Vec<_>>();
            let next = r.probe_redirect(&url, &addrs, remaining()?)?;
            remaining()?;
            url = url
                .join(&next.ok_or(SpotRouteError::TransportMismatch)?)
                .map_err(|_| SpotRouteError::UnsafeDestination)?;
            hops += 1;
        }
    };
    let peer = resolve(reg)?;
    if dk == Kind::Torrent
        && let Some(raw) = c.data.as_ref().and_then(|e| e.url.as_deref())
    {
        let u = Url::parse(raw).map_err(|_| SpotRouteError::UnsafeDestination)?;
        if !u.username().is_empty()
            || u.password().is_some()
            || !(matches!(u.scheme(), "http" | "https" | "udp") && u.host_str().is_some()
                || infer_transport_kind(raw) == Some(Kind::Torrent))
        {
            return Err(SpotRouteError::UnsafeDestination);
        }
    }
    if dk == Kind::Telegram && reg != data && resolve(data)? != peer {
        return Err(SpotRouteError::DifferentPeers);
    }
    if enrolled.is_some_and(|e| e != &peer) {
        return Err(SpotRouteError::EnrolledPeerChanged);
    }
    Ok(ResolvedSpotRoute { peer })
}

pub const SPOT_TELEGRAM_SCHEME_PREFIX: &str = "spot://telegram/";
pub fn spot_telegram_locator(repo_id: &str) -> String {
    format!("{SPOT_TELEGRAM_SCHEME_PREFIX}{repo_id}")
}
pub fn strip_spot_telegram_locator(raw: &str) -> Option<&str> {
    raw.strip_prefix(SPOT_TELEGRAM_SCHEME_PREFIX)
        .or_else(|| raw.strip_prefix("spot-ref://telegram/"))
}
pub fn is_spot_locator(raw: &str) -> bool {
    raw.starts_with("spot://") || raw.starts_with("spot-ref://")
}
