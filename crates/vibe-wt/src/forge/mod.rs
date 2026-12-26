#![deny(unsafe_code)]
//! Host-bound review resolution. Instance URLs must come from trusted user configuration,
//! never from a repository or a review response. Fetch plans contain data, not shell commands.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
pub mod auth;
mod azure;
pub mod ci;
pub mod circuit;
mod cli;
pub mod drafts;
pub mod gitea;
mod github;
pub mod gitlab;
pub mod gitverse;
pub mod markdown;
pub mod preferences;
pub(crate) mod registered;
pub mod trackers;
mod transport;
pub mod watch;
pub mod workflow;
pub mod workspace;
use crate::env::resolve_forge_token;
pub use cli::{CliTransport, ProcessCli};
use serde_json::Value;
#[cfg(feature = "forge-http")]
pub use transport::{ConfiguredReqwestTransport, ReqwestTransport};
pub use transport::{
    ForgeAuth, HttpTransport, NetRouteSummary, Reply, redact_proxy_url, resolve_net_route,
};
use url::Url;

/// Errors contain no server-provided strings or credentials.
/// ```
/// assert_eq!(format!("{:?}", vibe_wt::forge::ForgeError::Offline), "Offline");
/// ```
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum ForgeError {
    Offline,
    Unauthorized,
    Forbidden,
    NotFound,
    RateLimited,
    Incomplete,
    Conflict,
    ChooseAccount,
    BindingChanged,
    Timeout,
    Invalid,
    Transport,
    Unavailable,
}
/// Forge protocol, selected using an explicit trusted binding (never URL path shape alone).
/// ```
/// use vibe_wt::forge::Forge;
/// assert_ne!(Forge::GitVerse,Forge::Gitea);
/// ```
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum Forge {
    GitHub,
    GitLab,
    GitVerse,
    Gitea,
    Azure,
}
/// A bound project; `web` includes the repo path and `api` the trusted API prefix.
/// ```
/// use vibe_wt::forge::{Project,Forge};
/// assert!(Project::new(Forge::GitVerse,"https://gitverse.ru/me/demo","https://api.gitverse.ru").is_ok());
/// ```
pub struct Project {
    kind: Forge,
    web: Url,
    api: Url,
    repo: String,
}
fn https(u: &Url) -> Result<(), ForgeError> {
    if u.scheme() != "https"
        || u.host().is_none()
        || !u.username().is_empty()
        || u.password().is_some()
        || u.query().is_some()
        || u.fragment().is_some()
    {
        Err(ForgeError::Invalid)
    } else {
        Ok(())
    }
}
fn segment(s: &str) -> bool {
    !s.is_empty()
        && s != "."
        && s != ".."
        && !s.starts_with('-')
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
}
impl Project {
    /// Validate an explicitly approved repository and API base. Paths cannot contain userinfo or query secrets.
    /// ```
    /// use vibe_wt::forge::{Project,Forge};
    /// assert!(Project::new(Forge::GitHub,"https://x:y@github.com/me/demo","https://api.github.com").is_err());
    /// ```
    pub fn new(kind: Forge, web: &str, api: &str) -> Result<Self, ForgeError> {
        let web = Url::parse(web).map_err(|_| ForgeError::Invalid)?;
        let api = Url::parse(api).map_err(|_| ForgeError::Invalid)?;
        https(&web)?;
        https(&api)?;
        let repo = web.path().trim_matches('/').to_owned();
        let parts: Vec<_> = repo.split('/').collect();
        if parts.iter().any(|s| !segment(s))
            || match kind {
                Forge::GitLab => parts.len() < 2,
                Forge::Azure => parts.len() != 4 || parts[2] != "_git",
                _ => parts.len() != 2,
            }
        {
            return Err(ForgeError::Invalid);
        }
        Ok(Self {
            kind,
            web,
            api,
            repo,
        })
    }
    fn endpoint(&self, s: &str) -> Result<Url, ForgeError> {
        Url::parse(&format!(
            "{}/{}",
            self.api.as_str().trim_end_matches('/'),
            s
        ))
        .map_err(|_| ForgeError::Invalid)
    }
    pub fn host(&self) -> String {
        self.web[url::Position::BeforeHost..url::Position::AfterPort].to_owned()
    }
}
/// A verified-format review source. Use `matches_oid` after fetching and before checkout.
/// ```
/// fn verify(r:&vibe_wt::forge::Review, oid:&str)->bool {r.matches_oid(oid)}
/// ```
#[derive(Debug, serde::Serialize)]
pub struct Review {
    number: u32,
    oid: String,
    branch: String,
    clone_url: Option<String>,
    #[serde(skip)]
    kind: Forge,
}
impl Review {
    fn contains_secret(&self, token: &str) -> bool {
        self.branch.contains(token)
            || self.oid.contains(token)
            || self.clone_url.as_ref().is_some_and(|s| s.contains(token))
    }
    /// Verify the actual fetched object, not just the ref name.
    /// ```
    /// let _ = vibe_wt::forge::Review::matches_oid;
    /// ```
    pub fn matches_oid(&self, oid: &str) -> bool {
        self.oid.eq_ignore_ascii_case(oid)
    }
    /// Ordered `(source, refspec)` candidates. Attempt the second only for a missing synthetic ref.
    /// ```
    /// let _ = vibe_wt::forge::Review::fetch_plan;
    /// ```
    pub fn fetch_plan(&self, remote: &str) -> Result<Vec<(String, String)>, ForgeError> {
        if !segment(remote) {
            return Err(ForgeError::Invalid);
        }
        let ns = if self.kind == Forge::GitLab {
            "merge-requests"
        } else {
            "pull"
        };
        let dst = format!("refs/remotes/{remote}/pr/{}", self.number);
        let mut v = vec![(
            remote.into(),
            format!("refs/{ns}/{}/head:{dst}", self.number),
        )];
        if self.kind == Forge::Azure {
            v.push((remote.into(), format!("refs/heads/{}:{dst}", self.branch)));
        }
        if let Some(url) = &self.clone_url {
            v.push((url.clone(), format!("refs/heads/{}:{dst}", self.branch)));
        }
        Ok(v)
    }
}
fn oid(s: &str) -> bool {
    matches!(s.len(), 40 | 64) && s.bytes().all(|c| c.is_ascii_hexdigit())
}
fn review(p: &Project, n: u32, v: &Value) -> Result<Review, ForgeError> {
    let (sha, branch, url) = match p.kind {
        Forge::GitLab => (v.get("sha"), v.get("source_branch"), None),
        Forge::Azure => {
            fn canonical(s: &str) -> &str {
                s.trim_end_matches('/').trim_end_matches(".git")
            }
            if v.pointer("/repository/webUrl")
                .and_then(Value::as_str)
                .map(canonical)
                != Some(canonical(p.web.as_str()))
            {
                return Err(ForgeError::Invalid);
            }
            (
                v.pointer("/lastMergeSourceCommit/commitId"),
                v.get("sourceRefName"),
                None,
            )
        }
        _ => (
            v.pointer("/head/sha"),
            v.pointer("/head/ref"),
            v.pointer("/head/repo/clone_url"),
        ),
    };
    let sha = sha
        .and_then(Value::as_str)
        .filter(|s| oid(s))
        .ok_or(ForgeError::Invalid)?;
    let branch = branch
        .and_then(Value::as_str)
        .ok_or(ForgeError::Invalid)?
        .trim_start_matches("refs/heads/");
    if branch.contains("..")
        || branch
            .split('/')
            .any(|s| !segment(s) || s.starts_with('.') || s.ends_with('.') || s.ends_with(".lock"))
    {
        return Err(ForgeError::Invalid);
    }
    let clone_url = if let Some(s) = url.and_then(Value::as_str) {
        let u = Url::parse(s).map_err(|_| ForgeError::Invalid)?;
        https(&u)?;
        if u.origin() != p.web.origin()
            || u.path()
                .trim_start_matches('/')
                .split('/')
                .any(|s| !segment(s))
        {
            return Err(ForgeError::Invalid);
        }
        Some(u.to_string())
    } else {
        None
    };
    Ok(Review {
        number: n,
        oid: sha.to_owned(),
        branch: branch.into(),
        clone_url,
        kind: p.kind,
    })
}
/// Host-selected forge provider. Resolution never prompts or accesses credentials while offline.
/// ```
/// use vibe_wt::forge::{ForgeProvider,Project};
/// fn provider(p:&Project)->&dyn ForgeProvider { p }
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub trait ForgeProvider {
    /// Probe state without fetching a review head.
    /// ```
    /// fn probe(p:&dyn vibe_wt::forge::ForgeProvider){let _=p.review_state(1,true,None,None);}
    /// ```
    fn review_state(
        &self,
        n: u32,
        offline: bool,
        cli: Option<&dyn CliTransport>,
        http: Option<&dyn HttpTransport>,
    ) -> Result<ReviewState, ForgeError> {
        let _ = (n, offline, cli, http);
        Err(ForgeError::Unavailable)
    }
    /// Parse a shortcut or an exact project-bound HTTPS URL.
    /// ```
    /// use vibe_wt::forge::{Forge,ForgeProvider,Project};
    /// let p=Project::new(Forge::GitVerse,"https://gitverse.ru/a/b","https://api.gitverse.ru").ok();
    /// assert_eq!(p.and_then(|p|p.parse("mr:42")),Some(42));
    /// ```
    fn parse(&self, input: &str) -> Option<u32>;
    /// Resolve via CLI where supported, falling back to the injected REST transport.
    /// ```
    /// use vibe_wt::forge::ForgeProvider;
    /// fn check(p:&dyn ForgeProvider){assert!(p.resolve(1,true,None,None).is_err());}
    /// ```
    fn resolve(
        &self,
        n: u32,
        offline: bool,
        cli: Option<&dyn CliTransport>,
        http: Option<&dyn HttpTransport>,
    ) -> Result<Review, ForgeError>;
}
impl ForgeProvider for Project {
    fn parse(&self, input: &str) -> Option<u32> {
        let suffix = match self.kind {
            Forge::GitHub => "pull",
            Forge::GitLab => "-/merge_requests",
            Forge::Azure => "pullrequest",
            _ => "pulls",
        };
        let n = if let Some(n) = input.strip_prefix("pr:") {
            n
        } else if let Some(n) = input
            .strip_prefix("mr:")
            .filter(|_| matches!(self.kind, Forge::GitLab | Forge::GitVerse))
        {
            n
        } else {
            let u = Url::parse(input).ok()?;
            https(&u).ok()?;
            if u.origin() != self.web.origin() {
                return None;
            }
            u.path()
                .strip_prefix(&format!("/{}/{suffix}/", self.repo))?
                .parse::<u32>()
                .ok()
                .filter(|n| *n > 0)?;
            input.rsplit('/').next()?
        };
        if !n.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        n.parse().ok().filter(|n| *n > 0)
    }
    fn review_state(
        &self,
        n: u32,
        offline: bool,
        cli: Option<&dyn CliTransport>,
        http: Option<&dyn HttpTransport>,
    ) -> Result<ReviewState, ForgeError> {
        if offline {
            return Err(ForgeError::Offline);
        }
        if n == 0 {
            return Err(ForgeError::Invalid);
        }
        let (program, args, path, token, accept) = match self.kind {
            Forge::GitHub => github::route(self, n),
            Forge::GitLab => gitlab::route(self, n),
            Forge::Gitea => gitea::route(self, n),
            Forge::Azure => azure::route(self, n),
            Forge::GitVerse => gitverse::route(self, n),
        };
        let credential = registered::credential(self, token)?;
        if credential.is_none()
            && let (Some(prog), Some(c)) = (program, cli)
            && let Ok(bytes) = c.run(prog, &args)
            && bytes.len() <= 1_048_576
            && let Ok(v) = serde_json::from_slice(&bytes)
            && let Ok(state) = parse_review_state(self.kind, &v)
        {
            return Ok(state);
        }
        let h = http.ok_or(ForgeError::Unavailable)?;
        let auth = credential.as_ref().map(|t| match self.kind {
            Forge::Azure => ForgeAuth::BasicEmptyUser(t),
            _ => ForgeAuth::Bearer(t),
        });
        let v = transport::json_with_auth(h, self.endpoint(&path)?, accept, auth)?;
        parse_review_state(self.kind, &v)
    }
    fn resolve(
        &self,
        n: u32,
        offline: bool,
        cli: Option<&dyn CliTransport>,
        http: Option<&dyn HttpTransport>,
    ) -> Result<Review, ForgeError> {
        if offline {
            return Err(ForgeError::Offline);
        }
        if n == 0 {
            return Err(ForgeError::Invalid);
        }
        let (program, args, path, token, accept) = match self.kind {
            Forge::GitHub => github::route(self, n),
            Forge::GitLab => gitlab::route(self, n),
            Forge::Gitea => gitea::route(self, n),
            Forge::Azure => azure::route(self, n),
            Forge::GitVerse => gitverse::route(self, n),
        };
        let credential = registered::credential(self, token)?;
        if credential.is_none()
            && let (Some(prog), Some(c)) = (program, cli)
            && let Ok(bytes) = c.run(prog, &args)
            && bytes.len() <= 1_048_576
            && let Ok(v) = serde_json::from_slice(&bytes)
            && let Ok(r) = review(self, n, &v)
            && !credential
                .as_ref()
                .is_some_and(|t| r.contains_secret(t.expose()))
        {
            return Ok(r);
        }
        let h = http.ok_or(ForgeError::Unavailable)?;
        let auth = credential.as_ref().map(|t| match self.kind {
            Forge::Azure => ForgeAuth::BasicEmptyUser(t),
            _ => ForgeAuth::Bearer(t),
        });
        let v = transport::json_with_auth(h, self.endpoint(&path)?, accept, auth)?;
        let r = review(self, n, &v)?;
        if credential
            .as_ref()
            .is_some_and(|t| r.contains_secret(t.expose()))
        {
            return Err(ForgeError::Invalid);
        }
        Ok(r)
    }
}
type Route = (
    Option<&'static str>,
    Vec<String>,
    String,
    &'static str,
    &'static str,
);

/// Lifecycle state independent of the review head.
/// ```
/// use vibe_wt::forge::ReviewState;
/// assert_ne!(ReviewState::Open,ReviewState::ClosedOrMerged);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub enum ReviewState {
    Open,
    ClosedOrMerged,
}
fn parse_review_state(kind: Forge, v: &Value) -> Result<ReviewState, ForgeError> {
    use ReviewState::*;
    let state = v.get("state").and_then(Value::as_str);
    match kind {
        Forge::GitLab => match state {
            Some("merged" | "closed") => Ok(ClosedOrMerged),
            Some("opened" | "locked") => Ok(Open),
            _ => Err(ForgeError::Invalid),
        },
        Forge::Azure => match v.get("status").and_then(Value::as_str) {
            Some("completed" | "abandoned") => Ok(ClosedOrMerged),
            Some("active") => Ok(Open),
            _ => Err(ForgeError::Invalid),
        },
        _ if v.get("merged").and_then(Value::as_bool) == Some(true)
            || v.get("merged_at").is_some_and(|m| !m.is_null()) =>
        {
            Ok(ClosedOrMerged)
        }
        _ => match state {
            Some("closed" | "merged") => Ok(ClosedOrMerged),
            Some("open" | "opened") => Ok(Open),
            _ => Err(ForgeError::Invalid),
        },
    }
}
