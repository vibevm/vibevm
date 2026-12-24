#![deny(unsafe_code)]
use crate::proxy_policy::{Env, Policy, Session};
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};
use url::Url;
#[derive(Clone, PartialEq, Eq)]
pub enum Route {
    Direct,
    Connect { proxy: Url, fallback: bool },
}
#[derive(Default)]
pub struct Routes {
    generation: u64,
    cache: VecDeque<(String, Instant, Route)>,
}
impl Routes {
    pub fn resolve(
        &mut self,
        s: &Session,
        ws: &Url,
        env: &Env,
        os: impl FnOnce(&Url) -> Option<Route>,
    ) -> Option<Route> {
        let (generation, p) = s.ready()?;
        if generation != self.generation {
            self.cache.clear();
            self.generation = generation
        }
        let mut url = ws.clone();
        let secure = match ws.scheme() {
            "ws" => false,
            "wss" => true,
            _ => return None,
        };
        url.set_scheme(if secure { "https" } else { "http" }).ok()?;
        let key = url.origin().ascii_serialization();
        self.cache
            .retain(|(_, t, _)| t.elapsed() < Duration::from_secs(10));
        if let Some((_, _, r)) = self.cache.iter().find(|(k, _, _)| *k == key) {
            return Some(r.clone());
        }
        let inherited = Policy::from_env(env, secure).ok()?;
        let route = if let Some(policy) = [inherited, p].into_iter().find(|p| p.proxy.is_some()) {
            if policy.bypass(&url) {
                Route::Direct
            } else {
                Route::Connect {
                    proxy: policy.proxy?,
                    fallback: false,
                }
            }
        } else {
            os(&url)?
        };
        if let Route::Connect { proxy, .. } = &route
            && !matches!(proxy.scheme(), "http" | "https")
        {
            return None;
        }
        if s.ready()?.0 != generation {
            return None;
        }
        if self.cache.len() == 32 {
            self.cache.pop_front();
        }
        self.cache.push_back((key, Instant::now(), route.clone()));
        Some(route)
    }
    pub fn forget(&mut self, proxy: &Url) {
        self.cache
            .retain(|(_, _, r)| !matches!(r,Route::Connect{proxy:p,..} if p==proxy))
    }
}
#[test]
fn precedence() {
    let mut r = Routes::default();
    let s = Session::default();
    let u = Url::parse("wss://host.test").unwrap();
    let e = Env::new();
    assert!(r.resolve(&s, &u, &e, |_| None).is_none());
    r.resolve(&s, &u, &e, |_| Some(Route::Direct)).unwrap();
    r.resolve(&s, &u, &e, |_| panic!()).unwrap();
    s.apply(Policy::new("http://proxy", "").unwrap(), |_| true);
    assert!(matches!(
        r.resolve(&s, &u, &e, |_| panic!()),
        Some(Route::Connect {
            fallback: false,
            ..
        })
    ))
}
