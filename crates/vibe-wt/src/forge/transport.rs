#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

use super::{
    ForgeError,
    circuit::{Method, Request, Response},
    https,
};
use crate::env::SecretToken;
use crate::{WtEnv, config::UserPrefs};
use std::path::PathBuf;
use url::Url;

/// Show only the scheme and authority, never the supplied credentials or path.
/// ```
/// assert_eq!(vibe_wt::forge::redact_proxy_url("https://user@host/x"),"https://<redacted>@host");
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn redact_proxy_url(raw: &str) -> String {
    if let Ok(mut u) = Url::parse(raw.trim())
        && u.host_str().is_some()
        && matches!(u.scheme(), "http" | "https")
    {
        let had_creds = !u.username().is_empty() || u.password().is_some();
        let _ = u.set_password(None);
        let _ = u.set_username("");
        u.set_query(None);
        u.set_fragment(None);
        u.set_path("");
        let host = u.host_str().unwrap_or_default();
        let authority = match u.port() {
            Some(p) => format!("{host}:{p}"),
            None => host.to_owned(),
        };
        return if had_creds {
            format!("{}://<redacted>@{authority}", u.scheme())
        } else {
            format!("{}://{authority}", u.scheme())
        };
    }
    "<invalid-proxy-url>".to_owned()
}

/// Credential-free standalone network diagnostics.
/// ```
/// fn enabled(route:&vibe_wt::forge::NetRouteSummary)->bool { route.http_enabled }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct NetRouteSummary {
    pub offline: bool,
    pub http_enabled: bool,
    pub proxy_source: String,
    pub proxy_url_redacted: Option<String>,
    pub no_proxy_active: bool,
    pub ca_source: String,
    pub ca_bundle: Option<PathBuf>,
    pub available_forge_clis: Vec<String>,
    pub external_tools_note: String,
}
fn proxy_setting<'a>(env: &'a WtEnv, prefs: &'a UserPrefs) -> (String, Option<&'a str>) {
    if let Some(raw) = prefs.net_https_proxy.as_deref() {
        ("user-config".into(), Some(raw))
    } else if let Some(raw) = env.https_proxy.as_deref() {
        (
            format!("env:{}", env.https_proxy_var.unwrap_or("HTTPS_PROXY")),
            Some(raw),
        )
    } else if let Some(raw) = env.all_proxy.as_deref() {
        (
            format!("env:{}", env.all_proxy_var.unwrap_or("ALL_PROXY")),
            Some(raw),
        )
    } else {
        ("direct".into(), None)
    }
}
fn ca_setting(env: &WtEnv, prefs: &UserPrefs) -> (&'static str, Option<PathBuf>) {
    [
        ("user-config", &prefs.net_ca_bundle),
        ("env:SSL_CERT_FILE", &env.ssl_cert_file),
        ("env:GIT_SSL_CAINFO", &env.git_ssl_cainfo),
    ]
    .into_iter()
    .find_map(|(source, path)| path.as_ref().map(|p| (source, Some(p.clone()))))
    .unwrap_or(("system-roots", None))
}
fn available(env: &WtEnv, name: &str) -> bool {
    let Some(path) = &env.path else { return false };
    std::env::split_paths(path).any(|dir| {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            dir.join(name)
                .metadata()
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        }
        #[cfg(windows)]
        {
            ["exe", "cmd", "bat"]
                .iter()
                .any(|ext| dir.join(name).with_extension(ext).is_file())
        }
        #[cfg(not(any(unix, windows)))]
        {
            dir.join(name).is_file()
        }
    })
}
/// Resolve trusted route settings without sending requests or launching tools.
/// ```
/// let route=vibe_wt::forge::resolve_net_route(&vibe_wt::WtEnv::empty(),&Default::default(),false);
/// assert_eq!(route.proxy_source,"direct");
/// ```
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub fn resolve_net_route(
    env: &WtEnv,
    prefs: &UserPrefs,
    offline_override: bool,
) -> NetRouteSummary {
    let offline = env.offline || offline_override;
    let (proxy_source, raw) = if offline {
        ("disabled (offline)".into(), None)
    } else {
        proxy_setting(env, prefs)
    };
    let (ca_source, ca_bundle) = ca_setting(env, prefs);
    NetRouteSummary {
        offline,
        http_enabled: cfg!(feature = "forge-http") && !offline,
        proxy_source,
        proxy_url_redacted: raw.map(redact_proxy_url),
        no_proxy_active: env.no_proxy.is_some(),
        ca_source: ca_source.into(),
        ca_bundle,
        available_forge_clis: ["gh", "glab", "tea", "az"]
            .into_iter()
            .filter(|name| available(env, name))
            .map(String::from)
            .collect(),
        external_tools_note:
            "git and forge CLIs (gh, glab, tea, az) use their own network/TLS settings".into(),
    }
}

/// A host-routed builder, created lazily after offline/cache checks.
#[cfg(feature = "forge-http")]
pub struct Routed<F>(F);
#[cfg(feature = "forge-http")]
impl<F> HttpTransport for Routed<F>
where
    F: Fn(reqwest::blocking::ClientBuilder) -> Result<reqwest::blocking::ClientBuilder, ForgeError>
        + Send
        + Sync,
{
    fn get(&self, url: &Url, accept: &str, bearer: Option<&SecretToken>) -> GetResult {
        send_get(self.client()?, url, accept, bearer.map(ForgeAuth::Bearer))
    }
    fn execute(&self, r: Request) -> Result<Response, ForgeError> {
        execute(self.client()?, r)
    }
}
#[cfg(feature = "forge-http")]
impl<F> Routed<F>
where
    F: Fn(reqwest::blocking::ClientBuilder) -> Result<reqwest::blocking::ClientBuilder, ForgeError>,
{
    fn client(&self) -> Result<reqwest::blocking::Client, ForgeError> {
        (self.0)(reqwest::blocking::Client::builder())?
            .https_only(true)
            .user_agent("vwt")
            .redirect(reqwest::redirect::Policy::none())
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .map_err(|_| ForgeError::Transport)
    }
}
/// Lazy standalone transport with explicit routing and trust settings.
/// ```
/// let _ = vibe_wt::forge::ConfiguredReqwestTransport::from_env_and_prefs;
/// ```
#[cfg(feature = "forge-http")]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
)]
pub struct ConfiguredReqwestTransport {
    offline: bool,
    proxy_url: Option<String>,
    no_proxy: Option<String>,
    ca_bundle: Option<PathBuf>,
}
#[cfg(feature = "forge-http")]
impl std::fmt::Debug for ConfiguredReqwestTransport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConfiguredReqwestTransport")
            .field("offline", &self.offline)
            .field(
                "proxy_url",
                &self.proxy_url.as_deref().map(redact_proxy_url),
            )
            .field("no_proxy", &self.no_proxy)
            .field("ca_bundle", &self.ca_bundle)
            .finish()
    }
}
#[cfg(feature = "forge-http")]
impl ConfiguredReqwestTransport {
    /// Snapshot the user and process settings; offline policy takes priority.
    /// ```
    /// let _ = vibe_wt::forge::ConfiguredReqwestTransport::from_env_and_prefs(&vibe_wt::WtEnv::empty(),&Default::default(),true);
    /// ```
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-UX-AND-RESOURCE-LIFECYCLES"
    )]
    pub fn from_env_and_prefs(env: &WtEnv, prefs: &UserPrefs, offline_override: bool) -> Self {
        Self {
            offline: env.offline || offline_override,
            proxy_url: proxy_setting(env, prefs).1.map(str::to_owned),
            no_proxy: env.no_proxy.clone(),
            ca_bundle: ca_setting(env, prefs).1,
        }
    }
}
#[cfg(feature = "forge-http")]
impl HttpTransport for ConfiguredReqwestTransport {
    fn parallel_reads(&self) -> bool {
        true
    }
    fn get(&self, url: &Url, accept: &str, bearer: Option<&SecretToken>) -> GetResult {
        self.get_with_auth(url, accept, bearer.map(ForgeAuth::Bearer))
    }
    fn get_with_auth(&self, url: &Url, accept: &str, auth: Option<ForgeAuth<'_>>) -> GetResult {
        send_get(self.client()?, url, accept, auth)
    }
    fn execute(&self, r: Request) -> Result<Response, ForgeError> {
        execute(self.client()?, r)
    }
}
#[cfg(feature = "forge-http")]
impl ConfiguredReqwestTransport {
    fn client(&self) -> Result<reqwest::blocking::Client, ForgeError> {
        if self.offline {
            return Err(ForgeError::Offline);
        }
        let mut builder = reqwest::blocking::Client::builder()
            .user_agent("vwt")
            .https_only(true)
            .timeout(std::time::Duration::from_secs(8))
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy();
        if let Some(raw_proxy) = &self.proxy_url {
            let mut proxy = reqwest::Proxy::https(raw_proxy).map_err(|_| ForgeError::Transport)?;
            if let Some(np) = &self.no_proxy {
                proxy = proxy.no_proxy(reqwest::NoProxy::from_string(np));
            }
            builder = builder.proxy(proxy);
        }
        if let Some(ca_path) = &self.ca_bundle {
            let pem = std::fs::read(ca_path).map_err(|_| ForgeError::Transport)?;
            let certs =
                reqwest::Certificate::from_pem_bundle(&pem).map_err(|_| ForgeError::Transport)?;
            if certs.is_empty() {
                return Err(ForgeError::Transport);
            }
            for cert in certs {
                builder = builder.add_root_certificate(cert);
            }
        }
        builder.build().map_err(|_| ForgeError::Transport)
    }
}

/// Credentials scoped to one request origin.
/// ```
/// let _: Option<vibe_wt::forge::ForgeAuth<'_>> = None;
/// ```
#[derive(Copy, Clone)]
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT"
)]
pub enum ForgeAuth<'a> {
    Bearer(&'a SecretToken),
    BasicEmptyUser(&'a SecretToken),
}
impl<'a> ForgeAuth<'a> {
    pub(super) fn secret(self) -> &'a str {
        match self {
            Self::Bearer(t) | Self::BasicEmptyUser(t) => t.expose(),
        }
    }
}
/// One GET response. The transport must disable automatic redirects and bound body size.
/// ```
/// let _ = vibe_wt::forge::Reply {status:404,location:None,body:vec![]};
/// ```
pub struct Reply {
    pub status: u16,
    pub location: Option<String>,
    pub body: Vec<u8>,
}
type GetResult = Result<Reply, ForgeError>;
/// Host-injectable HTTP policy. Implementations must not log URLs, headers, bodies or credentials.
/// ```
/// use vibe_wt::forge::HttpTransport;
/// fn installed(_: &dyn HttpTransport) {}
/// ```
pub trait HttpTransport: Send + Sync {
    /// Ordered transports must opt in before independent reads can be reordered.
    fn parallel_reads(&self) -> bool {
        false
    }
    fn execute(&self, r: Request) -> Result<Response, ForgeError> {
        if r.method != Method::Get || r.etag.is_some() {
            return Err(ForgeError::Unavailable);
        }
        if r.auth.is_some() {
            return Err(ForgeError::Unavailable);
        }
        let reply = self.get_with_auth(r.url, r.accept, None)?;
        Ok(Response {
            status: reply.status,
            body: reply.body,
            ..Default::default()
        })
    }
    /// Make exactly one request; redirects are handled by the provider layer.
    /// ```
    /// use vibe_wt::forge::HttpTransport;
    /// fn check(t:&dyn HttpTransport,u:&url::Url){let _=t.get(u,"application/json",None);}
    /// ```
    fn get(
        &self,
        url: &Url,
        accept: &str,
        bearer: Option<&SecretToken>,
    ) -> Result<Reply, ForgeError>;
    /// Legacy transports reject unsupported authentication schemes.
    /// ```
    /// fn check(t:&dyn vibe_wt::forge::HttpTransport,u:&url::Url){let _=t.get_with_auth(u,"application/json",None);}
    /// ```
    fn get_with_auth(&self, url: &Url, accept: &str, auth: Option<ForgeAuth<'_>>) -> GetResult {
        match auth {
            Some(ForgeAuth::BasicEmptyUser(_)) => Err(ForgeError::Unavailable),
            Some(ForgeAuth::Bearer(t)) => self.get(url, accept, Some(t)),
            None => self.get(url, accept, None),
        }
    }
}
/// Standalone native-root, environment-proxy HTTP adapter. Client construction is lazy.
/// ```
/// let _ = vibe_wt::forge::ReqwestTransport;
/// ```
#[cfg(feature = "forge-http")]
pub struct ReqwestTransport;
#[cfg(feature = "forge-http")]
impl HttpTransport for ReqwestTransport {
    fn parallel_reads(&self) -> bool {
        true
    }
    fn execute(&self, r: Request) -> Result<Response, ForgeError> {
        execute(
            reqwest::blocking::Client::builder()
                .https_only(true)
                .user_agent("vwt")
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .map_err(|_| ForgeError::Transport)?,
            r,
        )
    }
    fn get(
        &self,
        url: &Url,
        accept: &str,
        bearer: Option<&SecretToken>,
    ) -> Result<Reply, ForgeError> {
        self.get_with_auth(url, accept, bearer.map(ForgeAuth::Bearer))
    }
    fn get_with_auth(&self, url: &Url, accept: &str, auth: Option<ForgeAuth<'_>>) -> GetResult {
        let client = reqwest::blocking::Client::builder()
            .user_agent("vwt")
            .timeout(std::time::Duration::from_secs(8))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| ForgeError::Transport)?;
        send_get(client, url, accept, auth)
    }
}
#[cfg(feature = "forge-http")]
fn send_get(
    client: reqwest::blocking::Client,
    url: &Url,
    accept: &str,
    auth: Option<ForgeAuth<'_>>,
) -> GetResult {
    use std::io::Read;
    let mut req = client.get(url.clone()).header("Accept", accept);
    req = match auth {
        Some(ForgeAuth::Bearer(t)) => req.bearer_auth(t.expose()),
        Some(ForgeAuth::BasicEmptyUser(t)) => req.basic_auth("", Some(t.expose())),
        None => req,
    };
    let res = req.send().map_err(|_| ForgeError::Transport)?;
    let status = res.status().as_u16();
    let location = res
        .headers()
        .get("location")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let mut body = Vec::new();
    if (200..300).contains(&status) {
        res.take(1_048_577)
            .read_to_end(&mut body)
            .map_err(|_| ForgeError::Transport)?;
    }
    Ok(Reply {
        status,
        location,
        body,
    })
}
#[cfg(feature = "forge-http")]
fn execute(client: reqwest::blocking::Client, r: Request) -> Result<Response, ForgeError> {
    use std::io::Read;
    let method = match r.method {
        Method::Get => reqwest::Method::GET,
        Method::Post => reqwest::Method::POST,
        Method::Put => reqwest::Method::PUT,
        Method::Patch => reqwest::Method::PATCH,
        Method::Delete => reqwest::Method::DELETE,
    };
    let mut req = client
        .request(method, r.url.clone())
        .header("Accept", r.accept)
        .timeout(r.timeout);
    if !r.body.is_empty() {
        req = req
            .header("Content-Type", "application/json")
            .body(r.body.to_owned())
    }
    if let Some(tag) = r.etag {
        req = req.header("If-None-Match", tag)
    }
    if let Some(t) = r.auth {
        req = if r.token_scheme {
            req.header("Authorization", format!("token {t}"))
        } else {
            req.bearer_auth(t)
        }
    }
    let res = req.send().map_err(|e| {
        if e.is_timeout() {
            ForgeError::Timeout
        } else {
            ForgeError::Transport
        }
    })?;
    let header = |k: &str| res.headers().get(k).and_then(|v| v.to_str().ok());
    let number = |k: &str| header(k).and_then(|s| s.parse().ok());
    let mut reply = Response {
        status: res.status().as_u16(),
        etag: header("etag").map(String::from),
        remaining: number("x-ratelimit-remaining").or_else(|| number("ratelimit-remaining")),
        reset: number("x-ratelimit-reset"),
        retry_after: number("retry-after"),
        next: header("x-next-page").map(String::from),
        body: vec![],
    };
    res.take(2 * 1024 * 1024 + 1)
        .read_to_end(&mut reply.body)
        .map_err(|_| ForgeError::Transport)?;
    Ok(reply)
}
pub(super) fn json(
    http: &dyn HttpTransport,
    url: Url,
    accept: &str,
    bearer: Option<&SecretToken>,
) -> Result<serde_json::Value, ForgeError> {
    json_with_auth(http, url, accept, bearer.map(ForgeAuth::Bearer))
}
pub(super) fn json_with_auth(
    http: &dyn HttpTransport,
    mut url: Url,
    accept: &str,
    mut auth: Option<ForgeAuth<'_>>,
) -> Result<serde_json::Value, ForgeError> {
    let initial_secret = auth.map(|a| a.secret().to_owned());
    for _ in 0..4 {
        let r = http.get_with_auth(&url, accept, auth)?;
        match r.status {
            200..=299 if r.body.len() <= 1_048_576 => {
                if initial_secret
                    .as_deref()
                    .is_some_and(|t| r.body.windows(t.len()).any(|s| s == t.as_bytes()))
                {
                    return Err(ForgeError::Invalid);
                }
                return serde_json::from_slice(&r.body).map_err(|_| ForgeError::Invalid);
            }
            301 | 302 | 303 | 307 | 308 => {
                let next = url
                    .join(r.location.as_deref().ok_or(ForgeError::Invalid)?)
                    .map_err(|_| ForgeError::Invalid)?;
                https(&next)?;
                if next.origin() != url.origin() {
                    auth = None;
                }
                url = next;
            }
            401 => return Err(ForgeError::Unauthorized),
            403 => return Err(ForgeError::Forbidden),
            404 => return Err(ForgeError::NotFound),
            429 => return Err(ForgeError::RateLimited),
            _ => return Err(ForgeError::Invalid),
        }
    }
    Err(ForgeError::Invalid)
}

#[cfg(feature = "forge-http")]
impl ReqwestTransport {
    pub fn routed<F>(route: F) -> impl HttpTransport
    where
        F: Fn(
                reqwest::blocking::ClientBuilder,
            ) -> Result<reqwest::blocking::ClientBuilder, ForgeError>
            + Send
            + Sync,
    {
        Routed(route)
    }
}
