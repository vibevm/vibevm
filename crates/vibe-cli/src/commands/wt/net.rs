//! Single-request forge transport bound to the host's network session.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use reqwest::{Url, blocking::Client, redirect::Policy};
use std::{io::Read, time::Duration};
use vibe_net::http::{Ambient, route};
use vibe_wt::{
    env::SecretToken,
    forge::{ForgeAuth, ForgeError, HttpTransport, Reply},
};

pub(super) struct Transport {
    pub offline: bool,
}

fn build_request(
    client: &Client,
    url: &Url,
    accept: &str,
    auth: Option<ForgeAuth<'_>>,
) -> Result<reqwest::blocking::Request, ForgeError> {
    let mut request = client.get(url.clone()).header("Accept", accept);
    match auth {
        Some(ForgeAuth::Bearer(token)) => request = request.bearer_auth(token.expose()),
        Some(ForgeAuth::BasicEmptyUser(token)) => {
            request = request.basic_auth("", Some(token.expose()))
        }
        None => {}
    }
    request.build().map_err(|_| ForgeError::Transport)
}

impl HttpTransport for Transport {
    fn get(
        &self,
        url: &Url,
        accept: &str,
        bearer: Option<&SecretToken>,
    ) -> Result<Reply, ForgeError> {
        self.get_with_auth(url, accept, bearer.map(ForgeAuth::Bearer))
    }

    fn get_with_auth(
        &self,
        url: &Url,
        accept: &str,
        auth: Option<ForgeAuth<'_>>,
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
        let request = build_request(&client, url, accept, auth)?;
        let response = client.execute(request).map_err(|_| ForgeError::Transport)?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosted_transport_auth_headers_and_offline_modes() {
        const CHILD_NONCE: &str = "vibe-wt-net-synthetic-9f3c2a";
        const DONE_MARKER: &str = "VIBE_WT_NET_AUTH_HEADERS_VERIFIED_OK";
        match std::env::var_os("VIBE_WT_NET_AUTH_CHILD") {
            Some(v) if v == std::ffi::OsStr::new(CHILD_NONCE) => {
                assert!(
                    std::env::var("AZURE_DEVOPS_EXT_PAT").as_deref() == Ok("ado-synthetic-pat")
                        && std::env::var("GITHUB_TOKEN").as_deref() == Ok("gh-synthetic-tok")
                        && std::env::var_os("GH_TOKEN").is_none(),
                    "unexpected synthetic credential fixture"
                );
                let pat = vibe_wt::env::resolve_forge_token("AZURE_DEVOPS_EXT_PAT").unwrap();
                let url = Url::parse("https://dev.azure.com/org/proj/_apis/git/repositories/r/pullRequests/7?api-version=7.1").unwrap();
                let gh = vibe_wt::env::resolve_forge_token("GITHUB_TOKEN").unwrap();
                let accept = "application/json";
                let offline = Transport { offline: true };
                for auth in [
                    Some(ForgeAuth::BasicEmptyUser(&pat)),
                    Some(ForgeAuth::Bearer(&gh)),
                    None,
                ] {
                    assert!(matches!(
                        offline.get_with_auth(&url, accept, auth),
                        Err(ForgeError::Offline)
                    ));
                }
                let client = Client::new();
                let basic =
                    build_request(&client, &url, accept, Some(ForgeAuth::BasicEmptyUser(&pat)))
                        .unwrap();
                assert!(basic.headers()["Authorization"] == "Basic OmFkby1zeW50aGV0aWMtcGF0");
                assert_eq!(basic.headers()["Accept"], accept);
                let bearer =
                    build_request(&client, &url, accept, Some(ForgeAuth::Bearer(&gh))).unwrap();
                assert!(bearer.headers()["Authorization"] == "Bearer gh-synthetic-tok");
                let anon = build_request(&client, &url, accept, None).unwrap();
                assert!(anon.headers().get("Authorization").is_none());
                assert_eq!(anon.headers()["Accept"], accept);
                println!("{DONE_MARKER}");
            }
            Some(_) => panic!("unexpected VIBE_WT_NET_AUTH_CHILD sentinel"),
            None => {
                let out = std::process::Command::new(std::env::current_exe().unwrap())
                    .env("VIBE_WT_NET_AUTH_CHILD", CHILD_NONCE)
                    .env("AZURE_DEVOPS_EXT_PAT", "ado-synthetic-pat")
                    .env("GITHUB_TOKEN", "gh-synthetic-tok")
                    .env_remove("GH_TOKEN")
                    .args([
                        "--exact",
                        "commands::wt::net::tests::hosted_transport_auth_headers_and_offline_modes",
                        "--nocapture",
                    ])
                    .output()
                    .unwrap();
                let stdout = String::from_utf8_lossy(&out.stdout);
                assert!(out.status.success());
                assert!(stdout.contains("1 passed;"));
                assert!(stdout.contains(DONE_MARKER));
            }
        }
    }
}
