#![deny(unsafe_code)]
use std::{
    collections::BTreeMap,
    net::IpAddr,
    sync::{Condvar, Mutex},
};
use url::Url;
pub const KEYS: [&str; 2] = [
    "SET-ADVANCED-HTTP-PROXY-URL",
    "SET-ADVANCED-HTTP-PROXY-BYPASS-RULES",
];
pub type Env = BTreeMap<String, String>;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Invalid {
    Length,
    Syntax,
    Protocol,
    Host,
}
#[derive(Default, Clone, PartialEq, Eq)]
pub struct Policy {
    pub(crate) proxy: Option<Url>,
    rules: Vec<String>,
}
impl std::fmt::Debug for Policy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Policy")
            .field("proxy", &self.redacted())
            .finish()
    }
}
fn entries(s: &str, env: bool) -> impl Iterator<Item = &str> {
    s.split(move |c: char| matches!(c, ';' | ',' | '\n') || env && c.is_whitespace())
        .map(str::trim)
        .filter(|x| !x.is_empty())
}
impl Policy {
    pub fn new(proxy: &str, bypass: &str) -> Result<Self, Invalid> {
        if proxy.len() > 2048 || bypass.len() > 4096 {
            return Err(Invalid::Length);
        }
        let proxy = if proxy.is_empty() {
            None
        } else {
            if proxy.chars().any(|c| c.is_whitespace() || c.is_control()) || !proxy.contains("://")
            {
                return Err(Invalid::Syntax);
            }
            let u = Url::parse(proxy).map_err(|e| {
                if e == url::ParseError::EmptyHost {
                    Invalid::Host
                } else {
                    Invalid::Syntax
                }
            })?;
            if !matches!(u.scheme(), "http" | "https" | "socks" | "socks4" | "socks5") {
                return Err(Invalid::Protocol);
            }
            if u.host().is_none() {
                return Err(Invalid::Host);
            }
            if !matches!(u.path(), "" | "/") || u.query().is_some() || u.fragment().is_some() {
                return Err(Invalid::Syntax);
            }
            Some(u)
        };
        Ok(Self {
            proxy,
            rules: entries(bypass, false)
                .map(str::to_ascii_lowercase)
                .collect(),
        })
    }
    pub fn from_env(env: &Env, https: bool) -> Result<Self, Invalid> {
        let find = |keys: &[&str]| {
            keys.iter()
                .filter_map(|k| env.get(*k))
                .map(|s| s.trim())
                .find(|s| !s.is_empty())
                .unwrap_or("")
        };
        let raw = find(if https {
            &[
                "HTTPS_PROXY",
                "https_proxy",
                "ALL_PROXY",
                "all_proxy",
                "HTTP_PROXY",
                "http_proxy",
            ]
        } else {
            &["HTTP_PROXY", "http_proxy", "ALL_PROXY", "all_proxy"]
        });
        let url = if raw.is_empty() || raw.contains("://") {
            raw.to_string()
        } else {
            format!("http://{raw}")
        };
        let bypass = find(&["NO_PROXY", "no_proxy"]);
        let mut p = Self::new(&url, bypass)?;
        p.rules.clear();
        for r in entries(bypass, true) {
            let key = r.trim_start_matches('.').to_ascii_lowercase();
            p.rules.push(key.clone());
            if !key.contains(['*', '/', '<']) && key.parse::<IpAddr>().is_err() {
                p.rules.push(format!("*.{key}"))
            }
        }
        Ok(p)
    }
    pub fn rules(&self) -> &[String] {
        &self.rules
    }
    pub fn redacted(&self) -> String {
        self.proxy
            .as_ref()
            .map(|u| {
                let mut x = u.clone();
                if !u.username().is_empty() || u.password().is_some() {
                    let _ = x.set_password(None);
                    let _ = x.set_username("***");
                }
                x.into()
            })
            .unwrap_or_default()
    }
    pub fn bypass(&self, url: &Url) -> bool {
        let host = url
            .host_str()
            .unwrap_or("")
            .trim_matches(['[', ']'])
            .trim_end_matches('.');
        let ip = host.parse::<IpAddr>().ok().map(|a| a.to_canonical());
        let implicit = host == "localhost"
            || host.ends_with(".localhost")
            || ip.is_some_and(|a| {
                a.is_loopback()
                    || match a {
                        IpAddr::V4(v) => v.is_link_local(),
                        IpAddr::V6(v) => v.is_unicast_link_local(),
                    }
            });
        let mut result = implicit;
        for rule in &self.rules {
            if rule == "<-loopback>" && implicit {
                result = false;
                continue;
            }
            let mut r = rule.as_str();
            if let Some((scheme, tail)) = r.split_once("://") {
                if scheme != url.scheme() {
                    continue;
                }
                r = tail
            }
            if let Some((h, p)) = r.rsplit_once(':')
                && !h.contains(':')
            {
                if p.parse::<u16>().ok() != url.port_or_known_default() {
                    continue;
                }
                r = h
            }
            let matches = match r {
                "*" => true,
                "<local>" => ip.is_none() && !host.contains('.'),
                _ if r.contains('/') => ip.is_some_and(|a| cidr(a, r)),
                _ if r.starts_with("*.") || r.starts_with('.') => {
                    host.ends_with(r.trim_start_matches('*'))
                }
                _ => host == r.trim_matches(['[', ']']),
            };
            if matches {
                result = true
            }
        }
        result
    }
}
fn cidr(ip: IpAddr, r: &str) -> bool {
    let Some((net, bits)) = r.split_once('/') else {
        return false;
    };
    let Ok(n) = bits.parse::<u32>() else {
        return false;
    };
    match (ip, net.parse()) {
        (IpAddr::V4(a), Ok(IpAddr::V4(b))) => (u32::from(a) ^ u32::from(b)).leading_zeros() >= n,
        (IpAddr::V6(a), Ok(IpAddr::V6(b))) => (u128::from(a) ^ u128::from(b)).leading_zeros() >= n,
        _ => false,
    }
}
const VARS: [&str; 4] = ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY", "NO_PROXY"];
fn aliases(env: &Env, key: &str, windows: bool) -> Option<(String, String)> {
    let lower = key.to_ascii_lowercase();
    let mixed = env
        .iter()
        .find(|(k, _)| windows && k.eq_ignore_ascii_case(key))
        .map(|(_, v)| v);
    let v = env.get(key).or(env.get(&lower)).or(mixed)?;
    Some((
        env.get(key).unwrap_or(v).clone(),
        env.get(&lower).unwrap_or(v).clone(),
    ))
}
impl Policy {
    /// An explicit launch replaces stale aliases. Helpers preserve the caller's setup.
    pub fn child(&self, env: &mut Env, overrides: &Env, windows: bool, helper: bool, go: bool) {
        for key in VARS {
            let lower = key.to_ascii_lowercase();
            let inherited = env
                .iter()
                .find(|(k, v)| k.eq_ignore_ascii_case(key) && !v.trim().is_empty())
                .map(|(_, v)| v.clone());
            let mut value = if key == "NO_PROXY" {
                let mut rules = self.rules.clone();
                if helper {
                    for (k, v) in env.iter() {
                        if k.eq_ignore_ascii_case(key) {
                            for r in entries(v, true) {
                                if !rules.iter().any(|s| s == r) {
                                    rules.push(r.into())
                                }
                            }
                        }
                    }
                }
                Some(rules.join(","))
            } else {
                self.proxy
                    .as_ref()
                    .filter(|p| !go || !matches!(p.scheme(), "socks" | "socks4"))
                    .map(|p| p.as_str().trim_end_matches('/').to_owned())
            };
            if helper && key != "NO_PROXY" && inherited.is_some() {
                value = inherited
            }
            let pair = aliases(overrides, key, windows).or_else(|| value.map(|v| (v.clone(), v)));
            if windows {
                env.retain(|k, _| !k.eq_ignore_ascii_case(key))
            } else if !helper {
                env.remove(key);
                env.remove(&lower);
            }
            if let Some((a, b)) = pair {
                env.insert(key.into(), a);
                env.insert(lower, b);
            }
        }
    }
    pub fn restore(&self, env: &mut Env, refused: &Env, windows: bool) {
        let mut defaults = Env::new();
        self.child(&mut defaults, &Env::new(), windows, false, false);
        for key in VARS {
            if let Some((a, b)) = aliases(refused, key, windows) {
                for k in [key.to_owned(), key.to_ascii_lowercase()] {
                    if env.get(&k).is_some_and(|x| x == &a || x == &b) {
                        env.remove(&k);
                        if let Some(v) = defaults.get(&k) {
                            env.insert(k, v.clone());
                        }
                    }
                }
            }
        }
    }
}
#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    Pending,
    #[default]
    Ready,
    Failed,
    Retired,
}
#[derive(Default)]
struct State {
    next: u64,
    done: u64,
    generation: u64,
    status: Status,
    policy: Policy,
}
#[derive(Default)]
pub struct Session {
    state: Mutex<State>,
    changed: Condvar,
}
impl Session {
    fn transition(&self, s: &mut State, status: Status) {
        s.generation += 1;
        s.status = status;
        self.changed.notify_all()
    }
    pub fn state(&self) -> (u64, Status) {
        let s = self.state.lock().unwrap();
        (s.generation, s.status)
    }
    pub fn ready(&self) -> Option<(u64, Policy)> {
        let s = self.state.lock().unwrap();
        (s.status == Status::Ready).then(|| (s.generation, s.policy.clone()))
    }
    pub fn apply(&self, p: Policy, work: impl FnOnce(&Policy) -> bool) -> bool {
        let mut s = self.state.lock().unwrap();
        if s.status == Status::Retired {
            return false;
        }
        let ticket = s.next;
        s.next += 1;
        self.transition(&mut s, Status::Pending);
        s = self
            .changed
            .wait_while(s, |s| s.done != ticket && s.status != Status::Retired)
            .unwrap();
        if s.status == Status::Retired {
            return false;
        }
        drop(s);
        let ok =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&p))).unwrap_or(false);
        let mut s = self.state.lock().unwrap();
        if s.status == Status::Retired {
            return false;
        }
        s.done += 1;
        if s.done == s.next {
            s.policy = if ok { p } else { Policy::default() };
            self.transition(&mut s, if ok { Status::Ready } else { Status::Failed })
        } else {
            self.changed.notify_all()
        }
        ok
    }
    pub fn wait(&self) -> bool {
        let s = self
            .changed
            .wait_while(self.state.lock().unwrap(), |s| s.status == Status::Pending)
            .unwrap();
        s.status == Status::Ready
    }
    pub fn retire(&self) {
        let mut s = self.state.lock().unwrap();
        s.policy = Policy::default();
        self.transition(&mut s, Status::Retired)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rules() {
        let p = Policy::new(
            "http://foo:secret@p",
            "a.test;http://b.test,10.0.0.0/8;<-loopback>",
        )
        .unwrap();
        assert!(!format!("{p:?}").contains("secret"));
        assert!(p.redacted().contains("***"));
        for (url, b) in [
            ("https://a.test", true),
            ("https://sub.a.test", false),
            ("https://b.test", false),
            ("http://b.test", true),
            ("http://10.2.3.4", true),
            ("http://127.0.0.9", false),
        ] {
            assert_eq!(p.bypass(&Url::parse(url).unwrap()), b)
        }
        let env = Env::from([
            ("HTTPS_PROXY".into(), " ".into()),
            ("all_proxy".into(), "proxy:90".into()),
            ("NO_PROXY".into(), "example.org local".into()),
        ]);
        let p = Policy::from_env(&env, true).unwrap();
        assert!(p.bypass(&Url::parse("https://sub.example.org").unwrap()));
        assert_eq!(p.redacted(), "http://proxy:90/")
    }
    #[test]
    fn lifecycle() {
        let s = Session::default();
        assert!(!s.apply(Policy::default(), |_| s.ready().is_some()));
        assert!(!s.wait());
        assert!(s.apply(Policy::default(), |_| true));
        assert_eq!(s.state(), (4, Status::Ready));
        s.retire();
        assert!(!s.wait() && !s.apply(Policy::default(), |_| true))
    }
    #[test]
    fn launch() {
        let p = Policy::new("http://global", "one").unwrap();
        let mut env = Env::from([("No_Proxy".into(), "two".into())]);
        let o = Env::from([("Http_Proxy".into(), "local".into())]);
        p.child(&mut env, &o, true, false, false);
        assert_eq!(env["http_proxy"], "local");
        assert_eq!(env["NO_PROXY"], "one");
        assert!(!env.contains_key("No_Proxy"));
        p.restore(&mut env, &o, true);
        assert_eq!(env["HTTP_PROXY"], "http://global");
        let mut env = Env::new();
        Policy::new("socks4://proxy", "")
            .unwrap()
            .child(&mut env, &o, false, true, true);
        assert!(!env.contains_key("http_proxy"))
    }
}
