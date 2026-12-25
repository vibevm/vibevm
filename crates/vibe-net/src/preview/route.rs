#![deny(unsafe_code)]
use super::guard::{self, Refusal, Refusal::*};
use crate::proxy_policy::{Env, Policy as Settings, Session};
use std::{
    io::Read,
    net::{SocketAddr, ToSocketAddrs},
    sync::Arc,
    time::Instant,
};
use url::Url;
#[derive(Clone)]
pub enum Route {
    Direct,
    Proxies(Vec<Url>, bool),
}
pub struct Hop {
    pub status: u16,
    pub location: Option<String>,
    pub mime: String,
    pub length: Option<u64>,
    pub body: Box<dyn Read + Send>,
}
pub trait Transport: Send + Sync {
    fn resolve(&self, url: &Url) -> Result<Vec<SocketAddr>, Refusal>;
    fn get(
        &self,
        url: &Url,
        addresses: &[SocketAddr],
        proxy: Option<&Url>,
        deadline: Instant,
    ) -> Result<Hop, Refusal>;
}
struct GuardedBody {
    inner: Box<dyn Read + Send>,
    session: Arc<Session>,
    generation: u64,
    end: Instant,
}
impl Read for GuardedBody {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let valid = || {
            self.session.state() == (self.generation, crate::proxy_policy::Status::Ready)
                && Instant::now() < self.end
        };
        if !valid() {
            return Err(std::io::ErrorKind::ConnectionAborted.into());
        }
        let n = self.inner.read(buf)?;
        if !valid() {
            return Err(std::io::ErrorKind::ConnectionAborted.into());
        }
        Ok(n)
    }
}
pub struct Http;
impl Transport for Http {
    fn resolve(&self, url: &Url) -> Result<Vec<SocketAddr>, Refusal> {
        let host = url.host_str().ok_or(InvalidUrl)?.trim_matches(['[', ']']);
        Ok((host, url.port_or_known_default().ok_or(InvalidUrl)?)
            .to_socket_addrs()
            .map_err(|_| BlockedAddress)?
            .collect())
    }
    fn get(
        &self,
        url: &Url,
        addresses: &[SocketAddr],
        proxy: Option<&Url>,
        deadline: Instant,
    ) -> Result<Hop, Refusal> {
        use reqwest::{blocking::Client, header, redirect};
        let mut client = Client::builder()
            .no_proxy()
            .redirect(redirect::Policy::none())
            .referer(false);
        if let Some(p) = proxy {
            client = client.proxy(reqwest::Proxy::all(p.as_str()).map_err(|_| Policy)?)
        } else {
            if addresses.is_empty() {
                return Err(BlockedAddress);
            }
            client = client.resolve_to_addrs(url.host_str().ok_or(InvalidUrl)?, addresses)
        }
        let response = client
            .timeout(
                deadline
                    .checked_duration_since(Instant::now())
                    .ok_or(Deadline)?,
            )
            .build()
            .map_err(|_| Unavailable)?
            .get(url.clone())
            .header(header::CACHE_CONTROL, "no-store")
            .send()
            .map_err(|_| Unavailable)?;
        let field = |key| {
            response
                .headers()
                .get(key)?
                .to_str()
                .ok()
                .map(str::to_string)
        };
        Ok(Hop {
            status: response.status().as_u16(),
            location: field(header::LOCATION),
            mime: field(header::CONTENT_TYPE).unwrap_or_default(),
            length: response.content_length(),
            body: Box::new(response),
        })
    }
}
pub type Resolver = dyn Fn(&Url) -> Result<Route, Refusal> + Send + Sync;
pub struct Context {
    pub session: Arc<Session>,
    pub env: Env,
    pub fallback: Option<Arc<Resolver>>,
    pub transport: Arc<dyn Transport>,
}
impl Context {
    pub fn check(&self, generation: u64, end: Instant) -> Result<(), Refusal> {
        if self.session.state() != (generation, crate::proxy_policy::Status::Ready) {
            return Err(Policy);
        }
        if Instant::now() >= end {
            return Err(Deadline);
        }
        Ok(())
    }
    fn route(&self, u: &Url, g: u64) -> Result<Route, Refusal> {
        let (n, mut p) = self.session.ready().ok_or(Policy)?;
        if n != g {
            return Err(Policy);
        }
        if p.proxy.is_none() {
            p = Settings::from_env(&self.env, u.scheme() == "https").map_err(|_| Policy)?
        }
        if p.bypass(u) {
            return Ok(Route::Direct);
        }
        if let Some(proxy) = p.proxy {
            return Ok(Route::Proxies(vec![proxy], false));
        }
        self.fallback
            .as_ref()
            .map_or(Ok(Route::Direct), |resolve| resolve(u))
    }
    pub fn fetch(
        &self,
        mut u: Url,
        secure: bool,
        g: u64,
        end: Instant,
    ) -> Result<(Url, Hop), Refusal> {
        for i in 0..=4 {
            guard::target(&u, secure)?;
            self.check(g, end)?;
            let route = self.route(&u, g)?;
            self.check(g, end)?;
            let mut response = None;
            if let Route::Proxies(proxies, direct) = route {
                for p in proxies {
                    if !matches!(p.scheme(), "http" | "https") {
                        return Err(Policy);
                    }
                    self.check(g, end)?;
                    let result = self.transport.get(&u, &[], Some(&p), end);
                    self.check(g, end)?;
                    match result {
                        Ok(h) => {
                            response = Some(h);
                            break;
                        }
                        Err(Unavailable) => (),
                        Err(e) => return Err(e),
                    }
                }
                if response.is_none() && !direct {
                    return Err(Unavailable);
                }
            }
            let mut hop = if let Some(h) = response {
                h
            } else {
                let addresses = guard::records(self.transport.resolve(&u)?)?;
                self.check(g, end)?;
                self.transport.get(&u, &addresses, None, end)?
            };
            self.check(g, end)?;
            match hop.status {
                301 | 302 | 303 | 307 | 308 => {
                    if i == 4 {
                        return Err(Redirects);
                    }
                    u = u
                        .join(hop.location.as_deref().ok_or(InvalidUrl)?)
                        .map_err(|_| InvalidUrl)?;
                    u.set_fragment(None)
                }
                200..=299 => {
                    hop.body = Box::new(GuardedBody {
                        inner: hop.body,
                        session: self.session.clone(),
                        generation: g,
                        end,
                    });
                    return Ok((u, hop));
                }
                _ => return Err(Unavailable),
            }
        }
        Err(Redirects)
    }
}
