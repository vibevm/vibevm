//! Offline-only route resolver for already enrolled Telegram endpoints.
use super::*;
pub(super) struct NoNetworkRedirectResolver;
impl RedirectResolver for NoNetworkRedirectResolver {
    fn resolve_host(
        &self,
        _host: &str,
        _port: u16,
        _timeout: std::time::Duration,
    ) -> Result<Vec<std::net::IpAddr>, SpotRouteError> {
        Err(SpotRouteError::Fetch)
    }

    fn probe_redirect(
        &self,
        _url: &reqwest::Url,
        _vetted: &[std::net::SocketAddr],
        _timeout: std::time::Duration,
    ) -> Result<Option<String>, SpotRouteError> {
        Err(SpotRouteError::Fetch)
    }
}
