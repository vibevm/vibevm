specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

use super::{ForgeError, https};
use crate::env::SecretToken;
use url::Url;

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
    fn get(
        &self,
        url: &Url,
        accept: &str,
        bearer: Option<&SecretToken>,
    ) -> Result<Reply, ForgeError> {
        self.get_with_auth(url, accept, bearer.map(ForgeAuth::Bearer))
    }
    fn get_with_auth(&self, url: &Url, accept: &str, auth: Option<ForgeAuth<'_>>) -> GetResult {
        use std::io::Read;
        let client = reqwest::blocking::Client::builder()
            .user_agent("vwt")
            .timeout(std::time::Duration::from_secs(8))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| ForgeError::Transport)?;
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
