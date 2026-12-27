#![deny(unsafe_code)]
use super::{Forge, ForgeError as E, HttpTransport, Project, auth::Identity};
use serde_json::Value;
use std::{collections::VecDeque, time::Duration};
use url::Url;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Put,
    Patch,
    Delete,
}
pub struct Request<'a> {
    pub url: &'a Url,
    pub method: Method,
    pub accept: &'a str,
    pub body: &'a [u8],
    pub etag: Option<&'a str>,
    pub auth: Option<&'a str>,
    pub timeout: Duration,
    pub token_scheme: bool,
}
#[derive(Default)]
pub struct Response {
    pub status: u16,
    pub body: Vec<u8>,
    pub etag: Option<String>,
    pub remaining: Option<u64>,
    pub reset: Option<u64>,
    pub retry_after: Option<u64>,
    pub next: Option<String>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bucket {
    Core,
    Search,
    Graphql,
}
impl Bucket {
    fn parse(path: &str) -> Self {
        match path.split(['/', '?']).next() {
            Some("graphql") => Self::Graphql,
            Some("search") => Self::Search,
            _ => Self::Core,
        }
    }
}
struct Budget {
    runtime: String,
    host: String,
    account: String,
    bucket: Bucket,
    until: u64,
    remaining: Option<u64>,
    probe_after: u64,
}
#[derive(Default)]
pub struct Circuit {
    budgets: VecDeque<Budget>,
    cache: VecDeque<(Identity, Url, Response)>,
}
impl Circuit {
    fn budget(&mut self, id: &Identity, bucket: Bucket) -> &mut Budget {
        let entry = self
            .budgets
            .iter()
            .position(|b| {
                b.runtime == id.runtime
                    && b.host == id.host
                    && b.account == id.account
                    && b.bucket == bucket
            })
            .and_then(|i| self.budgets.remove(i))
            .unwrap_or_else(|| Budget {
                runtime: id.runtime.clone(),
                host: id.host.clone(),
                account: id.account.clone(),
                bucket,
                until: 0,
                remaining: None,
                probe_after: 0,
            });
        self.budgets.push_front(entry);
        self.budgets.truncate(1024);
        &mut self.budgets[0]
    }
    pub fn wait(&mut self, id: &Identity, bucket: Bucket, now: u64) -> u64 {
        self.budget(id, bucket).until.saturating_sub(now)
    }
    pub fn remaining(&mut self, id: &Identity, bucket: Bucket) -> Option<u64> {
        self.budget(id, bucket).remaining
    }
}
/// A live credential source must re-read the user binding before issuing a token.
pub trait Credentials: Sync {
    fn resolve(&self, id: &Identity) -> Result<&str, E>;
}
pub struct Client<'a> {
    pub project: &'a Project,
    pub identity: &'a Identity,
    pub credentials: Option<&'a dyn Credentials>,
    pub http: &'a dyn HttpTransport,
    pub circuit: &'a mut Circuit,
    pub now: u64,
}
impl Client<'_> {
    pub fn json(&mut self, method: Method, path: &str, data: Option<&Value>) -> Result<Value, E> {
        self.page(method, path, data).map(|p| p.0)
    }
    pub fn page(
        &mut self,
        method: Method,
        path: &str,
        data: Option<&Value>,
    ) -> Result<(Value, Option<String>), E> {
        let r = self.send(method, path, data)?;
        let v = if r.body.is_empty() && r.status == 204 {
            Value::Null
        } else {
            serde_json::from_slice(&r.body).map_err(|_| E::Invalid)?
        };
        Ok((v, r.next))
    }
    pub fn send(
        &mut self,
        method: Method,
        path: &str,
        data: Option<&Value>,
    ) -> Result<Response, E> {
        let p = self.project;
        let id = self.identity;
        if p.host() != id.host
            || p.repo != id.repo
            || p.api.as_str() != id.api
            || path.starts_with('/')
            || path.contains(['#', '\\'])
            || path
                .split('?')
                .next()
                .unwrap_or_default()
                .split('/')
                .any(|s| matches!(s, "." | ".."))
        {
            return Err(E::Invalid);
        }
        let url = p.endpoint(path)?;
        if url.origin() != p.api.origin()
            || !url
                .path()
                .starts_with(&format!("{}/", p.api.path().trim_end_matches('/')))
        {
            return Err(E::Invalid);
        }
        let bucket = Bucket::parse(path);
        let probe = path == "rate_limit";
        if !probe && self.circuit.wait(id, bucket, self.now) > 0 {
            return Err(E::RateLimited);
        }
        let read = method == Method::Get;
        if !read && self.credentials.is_none() {
            return Err(E::Unauthorized);
        }
        let body = data.map(Value::to_string).unwrap_or_default();
        let cacheable =
            read && self.credentials.is_some() && !probe && !url.path().ends_with("/trace");
        let key = |entry: &(Identity, Url, Response)| entry.0 == *id && entry.1 == url;
        let etag = self
            .circuit
            .cache
            .iter()
            .find(|e| cacheable && key(e))
            .and_then(|e| e.2.etag.clone());
        let mut attempt = 0;
        let r = loop {
            let auth = self.credentials.map(|c| c.resolve(id)).transpose()?;
            if auth.is_some_and(|a| a.trim().is_empty() || a.chars().any(char::is_control)) {
                return Err(E::Unauthorized);
            }
            let result = self.http.execute(Request {
                url: &url,
                method,
                body: body.as_bytes(),
                accept: if p.kind == Forge::GitVerse {
                    super::gitverse::V1
                } else {
                    "application/json"
                },
                auth,
                etag: etag.as_deref(),
                timeout: Duration::from_secs(if read && !path.ends_with("/trace") {
                    30
                } else {
                    60
                }),
                token_scheme: p.kind == Forge::Gitea,
            });
            let transient = match &result {
                Err(E::Transport | E::Timeout) => true,
                Ok(r) => match r.status {
                    429 => r.retry_after.is_none(),
                    500 | 502..=504 => r.retry_after.unwrap_or(0) <= 30,
                    _ => false,
                },
                _ => false,
            };
            if read && attempt < 2 && transient {
                let delay = result
                    .as_ref()
                    .ok()
                    .and_then(|r| r.retry_after)
                    .map(Duration::from_secs)
                    .unwrap_or(Duration::from_millis([250, 1000][attempt]));
                attempt += 1;
                std::thread::sleep(delay);
                continue;
            }
            let r = result?;
            if let Some(source) = self.credentials {
                source.resolve(id)?;
            }
            if r.body.len() > 2 * 1024 * 1024
                || auth.is_some_and(|a| {
                    let s = a;
                    s.is_empty()
                        || r.body.windows(s.len()).any(|w| w == s.as_bytes())
                        || r.etag.as_ref().is_some_and(|t| t.contains(s))
                })
            {
                return Err(E::Invalid);
            }
            break r;
        };
        if r.status == 304 && etag.is_some() {
            let e = self
                .circuit
                .cache
                .iter()
                .find(|e| key(e))
                .ok_or(E::Invalid)?;
            return Ok(Response {
                status: 200,
                body: e.2.body.clone(),
                next: e.2.next.clone(),
                ..Default::default()
            });
        }
        let b = self.circuit.budget(id, bucket);
        if !probe {
            b.remaining = r
                .remaining
                .or_else(|| b.remaining.map(|n| n.saturating_sub(1)));
        }
        let secondary = r.status == 403
            && (r.retry_after.is_some()
                || String::from_utf8_lossy(&r.body)
                    .to_ascii_lowercase()
                    .contains("secondary rate limit"));
        if secondary {
            return Err(E::RateLimited);
        }
        if !probe && (r.status == 429 || r.remaining == Some(0)) {
            b.until = r.reset.filter(|t| *t > self.now).unwrap_or_else(|| {
                self.now
                    .saturating_add(if bucket == Bucket::Search { 70 } else { 300 })
            });
            if p.kind == Forge::GitHub && b.probe_after <= self.now {
                b.probe_after = self.now.saturating_add(30);
                if let Ok(v) = self.json(Method::Get, "rate_limit", None) {
                    for (name, k) in [
                        ("core", Bucket::Core),
                        ("search", Bucket::Search),
                        ("graphql", Bucket::Graphql),
                    ] {
                        let q = &v["resources"][name];
                        if let Some(n) = q["remaining"].as_u64() {
                            let b = self.circuit.budget(id, k);
                            b.remaining = Some(n);
                            if n > 0 || q["limit"] == 0 {
                                b.until = 0
                            } else if let Some(t) = q["reset"].as_u64() {
                                b.until = t
                            }
                        }
                    }
                }
            }
            if r.status >= 400 {
                return Err(E::RateLimited);
            }
        }
        match r.status {
            200..=299 => (),
            401 => return Err(E::Unauthorized),
            403 => return Err(E::Forbidden),
            404 => return Err(E::NotFound),
            409 | 412 => return Err(E::Conflict),
            429 => return Err(E::RateLimited),
            500..=599 => return Err(E::Transport),
            _ => return Err(E::Invalid),
        }
        if !read {
            self.circuit.cache.retain(|e| e.0 != *id)
        } else if cacheable {
            let cache = &mut self.circuit.cache;
            cache.retain(|e| !key(e));
            if r.etag.is_some() && serde_json::from_slice::<Value>(&r.body).is_ok() {
                cache.push_front((
                    id.clone(),
                    url,
                    Response {
                        etag: r.etag.clone(),
                        body: r.body.clone(),
                        next: r.next.clone(),
                        ..Default::default()
                    },
                ));
                while cache.len() > 512
                    || cache.iter().map(|e| e.2.body.len()).sum::<usize>() > 16 * 1024 * 1024
                {
                    cache.pop_back();
                }
            }
        }
        Ok(r)
    }
    /// Independent GETs share the same identity and fold rate limits back before the next page.
    pub(super) fn parallel_pages(
        &mut self,
        paths: &[String],
    ) -> Result<Vec<Result<Vec<Value>, E>>, E> {
        if paths.len() > 4 {
            return Err(E::Invalid);
        }
        if !self.http.parallel_reads() {
            return Ok(paths.iter().map(|path| self.pages(path, 100)).collect());
        }
        let mut results = vec![Ok(vec![]); paths.len()];
        let mut pending: Vec<_> = (0..paths.len()).collect();
        let (project, identity, credentials, http, now) = (
            self.project,
            self.identity,
            self.credentials,
            self.http,
            self.now,
        );
        for page in 1..=50 {
            if self.circuit.wait(identity, Bucket::Core, now) > 0 {
                return Err(E::RateLimited);
            }
            let replies = std::thread::scope(|scope| {
                let mut handles = vec![];
                for i in pending.drain(..) {
                    handles.push(scope.spawn(move || {
                        let mut circuit = Circuit::default();
                        let mut client = Client {
                            project,
                            identity,
                            credentials,
                            http,
                            now,
                            circuit: &mut circuit,
                        };
                        let data = client.page(
                            Method::Get,
                            &format!("{}?page={page}&per_page=100", paths[i]),
                            None,
                        );
                        (i, data, circuit)
                    }));
                }
                handles
                    .into_iter()
                    .map(|h| h.join().map_err(|_| E::Incomplete))
                    .collect::<Result<Vec<_>, _>>()
            })?;
            for (_, _, circuit) in &replies {
                for b in &circuit.budgets {
                    let budget = self.circuit.budget(identity, b.bucket);
                    budget.until = budget.until.max(b.until);
                    budget.remaining = budget.remaining.into_iter().chain(b.remaining).min();
                }
            }
            for (i, data, _) in replies {
                let (v, next) = match data {
                    Ok(pair) => pair,
                    Err(e) if page == 1 => {
                        results[i] = Err(e);
                        continue;
                    }
                    Err(_) => return Err(E::Incomplete),
                };
                let rows = v
                    .as_array()
                    .filter(|r| r.len() <= 100)
                    .ok_or(E::Incomplete)?;
                results[i]
                    .as_mut()
                    .map_err(|_| E::Incomplete)?
                    .extend_from_slice(rows);
                match next.as_deref() {
                    Some("") => (),
                    None if rows.len() < 100 => (),
                    Some(n) if n.parse::<usize>() != Ok(page + 1) => return Err(E::Incomplete),
                    _ => pending.push(i),
                }
            }
            if pending.is_empty() {
                return Ok(results);
            }
        }
        Err(E::Incomplete)
    }
    pub fn pages(&mut self, path: &str, size: usize) -> Result<Vec<Value>, E> {
        if !(1..=100).contains(&size) {
            return Err(E::Invalid);
        }
        let mut all = vec![];
        let sep = if path.contains('?') { '&' } else { '?' };
        for page in 1..=50 {
            let (v, next) = self
                .page(
                    Method::Get,
                    &format!(
                        "{path}{sep}page={page}&{}={size}",
                        if self.project.kind == Forge::Gitea {
                            "limit"
                        } else {
                            "per_page"
                        }
                    ),
                    None,
                )
                .map_err(|e| if page == 1 { e } else { E::Incomplete })?;
            let rows = v.as_array().ok_or(E::Incomplete)?;
            all.extend_from_slice(rows);
            match next.as_deref() {
                Some("") => return Ok(all),
                None if rows.len() < size => return Ok(all),
                Some(n) if n.parse::<usize>() != Ok(page + 1) => return Err(E::Incomplete),
                _ => (),
            }
        }
        Err(E::Incomplete)
    }
}

pub fn label_color(raw: Option<&str>) -> Option<&str> {
    raw.filter(|s| s.len() == 6 && s.bytes().all(|c| c.is_ascii_hexdigit()))
}
