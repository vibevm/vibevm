#![deny(unsafe_code)]
//! Per-page listener and protocol boundary. Authenticated HTTP and WebSocket transport.
mod wire;
use super::{
    Error,
    gate::{Agent, Approval, Caller, Class, Gate},
    normalize,
};
use serde_json::{Value, json};
use std::net::TcpListener;
use subtle::ConstantTimeEq;
pub use wire::Client;
pub const MAX_FRAME: usize = 100 * 1024 * 1024;
pub struct Proxy {
    pub(super) agent: Agent,
    listener: TcpListener,
    token: String,
    target: Value,
    generation: u64,
    active: Option<std::net::TcpStream>,
}
#[derive(Debug, PartialEq)]
pub enum Dispatch {
    Reply(Value),
    Forward(Value),
    MaskedTree(Value),
}
#[derive(Debug, PartialEq)]
pub enum Http {
    Forbidden,
    NotFound,
    Json(Value),
    Upgrade(u64),
}
impl Gate {
    pub fn issue(
        &mut self,
        agent: Agent,
        tree: &str,
        page: &str,
        url: &str,
        title: &str,
    ) -> Result<String, Error> {
        self.admit(
            Caller::Automation(&agent),
            tree,
            Class::Observe,
            "proxy",
            None,
        )?;
        let listener =
            TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).map_err(|_| Error::Retry)?;
        listener.set_nonblocking(true).map_err(|_| Error::Retry)?;
        let mut bytes = [0; 32];
        getrandom::fill(&mut bytes).map_err(|_| Error::Retry)?;
        let token: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        let endpoint = format!(
            "ws://{}/{token}",
            listener.local_addr().map_err(|_| Error::Retry)?
        );
        let target = json!({"type":"page","targetId":"page","id":"page","url":clean(url),"title":clean(title)});
        self.proxies.insert(
            page.into(),
            Proxy {
                agent,
                listener,
                token,
                target,
                generation: 0,
                active: None,
            },
        );
        Ok(endpoint)
    }
    pub fn proxy(&mut self, page: &str) -> Result<&mut Proxy, Error> {
        self.proxies.get_mut(page).ok_or(Error::TabNotFound)
    }
    pub fn command(
        &mut self,
        page: &str,
        generation: u64,
        raw: &[u8],
        answer: Option<Approval>,
    ) -> Result<Dispatch, Error> {
        let p = self.proxy(page)?;
        if generation == 0 || generation != p.generation {
            return Err(Error::Retry);
        }
        let a = p.agent.clone();
        let target = p.target.clone();
        if raw.len() > MAX_FRAME {
            return Err(Error::InvalidCommand);
        }
        let mut cmd = serde_json::from_slice(raw).map_err(|_| Error::InvalidCommand)?;
        let (class, method) = match screen(&mut cmd, 0) {
            Ok(v) => v,
            Err(e) => {
                self.history
                    .push((a.name, "rejected".into(), Class::Observe));
                return Err(e);
            }
        };
        self.admit(Caller::Automation(&a), &a.tree, class, &method, answer)?;
        let reply = match method.as_str() {
            "Target.getTargets" => json!({"targetInfos":[target]}),
            "Target.getTargetInfo" => json!({"targetInfo":target}),
            "Browser.getVersion" => version(),
            "Target.activateTarget" | "Page.bringToFront" => json!({}),
            "Accessibility.getFullAXTree" => return Ok(Dispatch::MaskedTree(cmd)),
            "Input.dispatchMouseEvent" => {
                self.pointer = cmd["params"]["x"].as_i64().zip(cmd["params"]["y"].as_i64());
                return Ok(Dispatch::Forward(cmd));
            }
            "Emulation.setDeviceMetricsOverride" => {
                self.sized_by = Some(a.name);
                return Ok(Dispatch::Forward(cmd));
            }
            _ => return Ok(Dispatch::Forward(cmd)),
        };
        Ok(Dispatch::Reply(reply))
    }
}
fn version() -> Value {
    json!({"Browser":"Chromium","Protocol-Version":"1.3","protocolVersion":"1.3","product":"Chromium"})
}
pub(super) fn clean(s: &str) -> String {
    static TOKEN: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?i)([?&](?:[^?&#=\s]*(?:token|session|auth|secret|cookie|%[0-9a-f]{2})[^?&#=\s]*|api[_-]?key)=)[^&#\s]*").unwrap()
    });
    TOKEN.replace_all(s, "${1}[redacted]").into_owned()
}
fn valid_host(host: &str, addr: std::net::SocketAddr) -> bool {
    host == addr.to_string() || host == format!("localhost:{}", addr.port())
}
impl Proxy {
    /// Verify the *client* socket owner, not the accepted socket's owner.
    /// No fallback to trusting arbitrary loopback users on unsupported hosts.
    pub fn accept(&self) -> std::io::Result<std::net::TcpStream> {
        use std::io::{Error, ErrorKind};
        let (stream, peer) = self.listener.accept()?;
        #[cfg(target_os = "linux")]
        if peer.ip() == std::net::Ipv4Addr::LOCALHOST {
            use std::os::unix::fs::MetadataExt;
            let uid = std::fs::metadata("/proc/self")?.uid().to_string();
            let src = format!("0100007F:{:04X}", peer.port());
            let dst = format!("0100007F:{:04X}", stream.local_addr()?.port());
            if std::fs::read_to_string("/proc/net/tcp")?
                .lines()
                .any(|row| {
                    let mut fields = row.split_ascii_whitespace().skip(1);
                    fields.next() == Some(src.as_str())
                        && fields.next() == Some(dst.as_str())
                        && fields.next() == Some("01")
                        && fields.nth(3) == Some(uid.as_str())
                })
            {
                return Ok(stream);
            }
        }
        drop((stream, peer));
        Err(Error::new(ErrorKind::PermissionDenied, "unverified peer"))
    }
    /// Pass all header instances, including empty ones, before changing client state.
    pub fn request(
        &mut self,
        headers: &[(&str, &str)],
        path: &str,
        upgrade: bool,
        same_owner: bool,
    ) -> Http {
        let Ok(addr) = self.listener.local_addr() else {
            return Http::Forbidden;
        };
        let hosts: Vec<_> = headers
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case("host"))
            .map(|(_, v)| *v)
            .collect();
        if !same_owner
            || headers
                .iter()
                .any(|(k, _)| k.eq_ignore_ascii_case("origin"))
            || hosts.len() != 1
            || !valid_host(hosts[0], addr)
        {
            return Http::Forbidden;
        }
        let Some(rest) = path.strip_prefix('/') else {
            return Http::NotFound;
        };
        let (token, route) = rest.split_once('/').unwrap_or((rest, ""));
        if !bool::from(token.as_bytes().ct_eq(self.token.as_bytes())) {
            return Http::NotFound;
        }
        match (upgrade, route) {
            (true, "") => {
                self.disconnect();
                self.generation += 1;
                Http::Upgrade(self.generation)
            }
            (false, "json/version") => Http::Json(version()),
            (false, "json" | "json/list") => Http::Json(json!([self.target])),
            _ => Http::NotFound,
        }
    }
}
pub fn event(mut value: Value) -> Option<Vec<u8>> {
    super::gate::redact(&mut value);
    serde_json::to_vec(&value)
        .ok()
        .filter(|b| b.len() <= MAX_FRAME)
}
fn screen(cmd: &mut Value, depth: u8) -> Result<(Class, String), Error> {
    use Class::*;
    if depth > 8 {
        return Err(Error::InvalidCommand);
    }
    let method = cmd["method"]
        .as_str()
        .ok_or(Error::InvalidCommand)?
        .to_owned();
    if cmd.get("params").is_some_and(|p| !p.is_object())
        || cmd["params"].get("browserContextId").is_some()
    {
        return Err(Error::Denied);
    }
    let p = &mut cmd["params"];
    let class = match method.as_str() {
        "Target.sendMessageToTarget" => {
            let mut nested: Value =
                serde_json::from_str(p["message"].as_str().ok_or(Error::InvalidCommand)?)
                    .map_err(|_| Error::InvalidCommand)?;
            let result = screen(&mut nested, depth + 1)?;
            // Route the screened command only to this page, not an arbitrary target.
            *cmd = nested;
            return Ok(result);
        }
        "Network.clearBrowserCookies" | "Storage.clearCookies" => return Err(Error::Denied),
        "Storage.clearDataForOrigin" | "Storage.clearDataForStorageKey" => {
            let field = if method.ends_with("Origin") {
                "origin"
            } else {
                "storageKey"
            };
            let scope = p[field].as_str().ok_or(Error::InvalidCommand)?;
            let cookies = p["storageTypes"].as_str().is_none_or(|types| {
                types.split(',').any(|t| {
                    !matches!(
                        t.trim(),
                        "local_storage"
                            | "indexeddb"
                            | "cache_storage"
                            | "websql"
                            | "service_workers"
                            | "file_systems"
                            | "session_storage"
                    )
                })
            });
            if cookies {
                if !(scope.starts_with("http://") || scope.starts_with("https://"))
                    || scope.contains('@')
                {
                    return Err(Error::Denied);
                }
                let url = normalize(scope, false)?;
                let (scheme, rest) = url.split_once("://").ok_or(Error::Denied)?;
                p[field] = format!(
                    "{scheme}://{}",
                    rest.split(['/', '?', '#']).next().unwrap_or_default()
                )
                .into()
            }
            Secrets
        }
        "Network.getAllCookies"
        | "Network.getCookies"
        | "Storage.getCookies"
        | "Network.setCookie"
        | "Network.setCookies"
        | "Storage.setCookies"
        | "Network.deleteCookies"
        | "DOMStorage.setDOMStorageItem"
        | "DOMStorage.removeDOMStorageItem"
        | "DOMStorage.clear"
        | "DOMStorage.getDOMStorageItems" => Secrets,
        "Target.setAutoAttach" => {
            p["waitForDebuggerOnStart"] = false.into();
            Interact
        }
        "Page.navigate" => {
            let url = p["url"].as_str().ok_or(Error::InvalidAddress)?;
            if !url.starts_with("https://") && !url.starts_with("http://") {
                return Err(Error::InvalidAddress);
            }
            p["url"] = normalize(url, false)?.into();
            Interact
        }
        "Page.reload"
        | "Page.handleJavaScriptDialog"
        | "Input.dispatchMouseEvent"
        | "Input.insertText"
        | "Emulation.setDeviceMetricsOverride" => Interact,
        "Browser.getVersion"
        | "Target.getTargets"
        | "Target.getTargetInfo"
        | "Page.bringToFront"
        | "Target.activateTarget"
        | "Accessibility.getFullAXTree"
        | "Page.captureScreenshot"
        | "Page.getLayoutMetrics"
        | "Page.enable"
        | "Network.enable" => Observe,
        _ => return Err(Error::Denied),
    };
    Ok((class, method))
}
