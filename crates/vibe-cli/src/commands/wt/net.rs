//! Single-request forge transport bound to the host's network session.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use reqwest::{Url, blocking::Client, redirect::Policy};
use std::{io::Read, time::Duration};
use vibe_net::http::{Ambient, route};
use vibe_wt::{
    env::SecretToken,
    forge::{ForgeError, HttpTransport, Reply},
};

pub(super) struct Transport {
    pub offline: bool,
}
impl HttpTransport for Transport {
    fn get(
        &self,
        url: &Url,
        accept: &str,
        bearer: Option<&SecretToken>,
    ) -> Result<Reply, ForgeError> {
        if self.offline {
            return Err(ForgeError::Offline);
        }
        let builder = Client::builder()
            .user_agent("vibe-wt")
            .https_only(true)
            .timeout(Duration::from_secs(8))
            .redirect(Policy::none());
        let client = route(builder, Ambient::Inherit)
            .map_err(|_| ForgeError::Transport)?
            .build()
            .map_err(|_| ForgeError::Transport)?;
        let mut request = client.get(url.clone()).header("Accept", accept);
        if let Some(token) = bearer {
            request = request.bearer_auth(token.expose());
        }
        let response = request.send().map_err(|_| ForgeError::Transport)?;
        let status = response.status();
        let location = response
            .headers()
            .get("location")
            .and_then(|h| h.to_str().ok())
            .map(str::to_owned);
        let mut body = Vec::new();
        if status.is_success() {
            response
                .take(1_048_577)
                .read_to_end(&mut body)
                .map_err(|_| ForgeError::Transport)?;
        }
        Ok(Reply {
            status: status.as_u16(),
            location,
            body,
        })
    }
}
