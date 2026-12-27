#![deny(unsafe_code)]
use super::{
    Caller, Refusal,
    hosts::{Attempt, Catalog},
    random,
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    net::{Ipv4Addr, SocketAddrV4},
};
use subtle::ConstantTimeEq;
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Capability {
    View,
    Dispatch,
    Message,
    Browser,
}
/// Only changes to pairing reach invalidate an outstanding code. Existing
/// authenticated devices retain their grants until explicitly revoked.
#[derive(PartialEq, Default)]
struct Reach {
    interface: Option<(String, std::net::IpAddr)>,
    address: String,
    local_only: bool,
    advertise: bool,
    policy: serde_json::Value,
    bind: Option<(Option<String>, u16)>,
}
impl Reach {
    fn parse_bind(value: &serde_json::Value) -> Result<Option<(Option<String>, u16)>, Refusal> {
        if value.is_null() || value.as_object().is_some_and(|o| o.is_empty()) {
            return Ok(None);
        }
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Bind {
            #[serde(default, alias = "host")]
            bind: Option<String>,
            port: std::num::NonZeroU16,
        }
        let Bind { bind, port } =
            <Bind as serde::Deserialize>::deserialize(value).map_err(|_| Refusal::Invalid)?;
        if let Some(bind) = bind.as_deref() {
            let name = bind.strip_suffix('.').unwrap_or(bind);
            if bind.parse::<std::net::IpAddr>().is_err()
                && (name.len() > 253
                    || name.bytes().all(|b| b.is_ascii_digit() || b == b'.')
                    || !name.split('.').all(|label| {
                        (1..=63).contains(&label.len())
                            && !label.starts_with('-')
                            && !label.ends_with('-')
                            && label
                                .bytes()
                                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
                    }))
            {
                return Err(Refusal::Invalid);
            }
        }
        Ok(Some((bind, port.get())))
    }

    fn routes(&self) -> serde_json::Value {
        use serde_json::json;
        let relay = !self.local_only;
        let lan = self.local_only || self.advertise;
        let mut routes = Vec::new();
        if relay {
            routes.push(json!({"kind":"relay"}));
        }
        if lan {
            let mut endpoint = json!({"kind":"lan"});
            if let Some((bind, port)) = &self.bind {
                if let Some(bind) = bind {
                    endpoint["bind"] = json!(bind);
                    endpoint["host"] = json!(bind);
                }
                endpoint["port"] = json!(port);
            }
            if let Some((adapter, ip)) = &self.interface {
                endpoint["adapter"] = json!(adapter);
                endpoint["host"] = json!(ip);
            } else if !self.address.is_empty() {
                endpoint["host"] = json!(self.address);
            }
            routes.push(endpoint);
        }
        json!({"relay_enabled":relay,"lan_advertised":lan,"routes":routes})
    }

    fn from_settings(v: &serde_json::Value) -> Result<Self, Refusal> {
        let mobile = &v["mobile"];
        let remote = &v["remote"];
        let pair = &remote["pairing_interface"];
        let interface = if pair.is_null() {
            None
        } else {
            let adapter = pair["adapter"]
                .as_str()
                .or_else(|| pair["name"].as_str())
                .filter(|v| !v.trim().is_empty())
                .ok_or(Refusal::Invalid)?;
            let ip = pair["ip"]
                .as_str()
                .or_else(|| pair["address"].as_str())
                .ok_or(Refusal::Invalid)?
                .parse()
                .map_err(|_| Refusal::Invalid)?;
            Some((adapter.to_owned(), ip))
        };
        Ok(Self {
            interface,
            address: mobile["pairing_host_address"]
                .as_str()
                .unwrap_or_default()
                .into(),
            local_only: match mobile["pairing_route_policy"]
                .as_str()
                .unwrap_or("automatic")
            {
                "automatic" => false,
                "local-only" => true,
                _ => return Err(Refusal::Invalid),
            },
            advertise: mobile["pairing_advertise_lan_with_relay"] != false,
            policy: remote["serve_pairing_and_public_policy"].clone(),
            bind: Self::parse_bind(&remote["serve_port_and_bind"])?,
        })
    }
}
struct Offer {
    reach: Reach,
    verifier: [u8; 32],
    issued: u64,
    capabilities: BTreeSet<Capability>,
    kind: Caller,
}
pub struct Devices {
    host: String,
    pin: [u8; 32],
    pending: Option<Offer>,
    devices: BTreeMap<[u8; 32], Offer>,
}
pub struct Grant {
    host: String,
    device: [u8; 32],
    revision: [u8; 32],
    kind: Caller,
}
pub struct Code(String);
impl Code {
    pub fn qr_payload(&self) -> &str {
        &self.0
    }
}
impl Devices {
    /// A changed installation invalidates both pending codes and all in-memory grants.
    pub fn local(state: &std::path::Path) -> Result<Self, Refusal> {
        Ok(Self::for_installation(super::hosts::Installation::open(
            state,
        )?))
    }
    fn for_installation(identity: super::hosts::Installation) -> Self {
        Self::new(
            URL_SAFE_NO_PAD.encode(identity.id),
            Sha256::digest(identity.seed).into(),
        )
    }

    pub fn new(host: String, pin: [u8; 32]) -> Self {
        Self {
            host,
            pin,
            pending: None,
            devices: BTreeMap::new(),
        }
    }
    /// Owner-console entry point only; paired grants never confer administration.
    pub fn issue(
        &mut self,
        admin: Caller,
        tty: bool,
        kind: Caller,
        caps: BTreeSet<Capability>,
        now: u64,
    ) -> Result<Code, Refusal> {
        self.issue_with(
            &crate::catalog::settings::global(),
            admin,
            tty,
            kind,
            caps,
            now,
        )
    }
    pub fn issue_with(
        &mut self,
        prefs: &serde_json::Value,
        admin: Caller,
        tty: bool,
        kind: Caller,
        caps: BTreeSet<Capability>,
        now: u64,
    ) -> Result<Code, Refusal> {
        admin.person()?;
        let reach = Reach::from_settings(prefs)?;
        if reach.policy["pairing"] == false
            || !tty
            || self.host.is_empty()
            || kind == Caller::Agent
            || kind == Caller::Mobile && caps.iter().any(|c| *c != Capability::View)
        {
            return Err(Refusal::Denied);
        }
        let raw = [self.pin, random()?].concat();
        self.pending = Some(Offer {
            reach,
            issued: now,
            verifier: Sha256::digest(&raw).into(),
            capabilities: caps,
            kind,
        });
        Ok(Code(URL_SAFE_NO_PAD.encode(raw)))
    }
    pub fn pending_reach(&self) -> Option<serde_json::Value> {
        self.pending.as_ref().map(|offer| offer.reach.routes())
    }

    /// Called inside the authenticated tunnel, with the verified device public key.
    pub fn exchange(&mut self, code: &str, device: [u8; 32], now: u64) -> Result<Grant, Refusal> {
        self.exchange_with(&crate::catalog::settings::global(), code, device, now)
    }
    pub fn exchange_with(
        &mut self,
        prefs: &serde_json::Value,
        code: &str,
        device: [u8; 32],
        now: u64,
    ) -> Result<Grant, Refusal> {
        let pending = self.pending.as_ref().ok_or(Refusal::Denied)?;
        if Reach::from_settings(prefs).as_ref().ok() != Some(&pending.reach) {
            self.pending = None;
            return Err(Refusal::Superseded);
        }
        if now.checked_sub(pending.issued).is_none_or(|d| d >= 600) {
            self.pending = None;
            return Err(Refusal::Expired);
        }
        if code.len() != 86 {
            return Err(Refusal::Denied);
        }
        let raw = URL_SAFE_NO_PAD.decode(code).map_err(|_| Refusal::Denied)?;
        if !bool::from(pending.verifier.ct_eq(&Sha256::digest(raw))) {
            return Err(Refusal::Denied);
        }
        let revision = random()?;
        let mut offer = self.pending.take().unwrap();
        offer.verifier = revision;
        let kind = offer.kind;
        self.devices.insert(device, offer);
        Ok(Grant {
            host: self.host.clone(),
            device,
            revision,
            kind,
        })
    }
    pub(crate) fn request_revoke(
        &mut self,
        admin: Caller,
        device: [u8; 32],
        confirmed: bool,
    ) -> Result<(), &'static str> {
        admin.person().map_err(|_| "forbidden")?;
        if !confirmed
            && crate::catalog::settings::global()["general"]["confirm_remove_phone"] != false
        {
            return Err("confirmation_required");
        }
        if !self.devices.contains_key(&device) {
            return Err("invalid_device");
        }
        self.revoke(admin, device).map_err(|_| "pair_denied")
    }
    pub fn revoke(&mut self, admin: Caller, device: [u8; 32]) -> Result<(), Refusal> {
        admin.person()?;
        self.devices.remove(&device);
        Ok(())
    }
    pub fn route(
        &self,
        catalog: &Catalog,
        target: &Attempt,
        g: &Grant,
        principal: Caller,
        cap: Capability,
    ) -> Result<Caller, Refusal> {
        catalog.ready(target)?;
        let current = self.devices.get(&g.device).ok_or(Refusal::Revoked)?;
        if !bool::from(current.verifier.ct_eq(&g.revision)) {
            return Err(Refusal::Revoked);
        }
        if g.host != self.host
            || target.host() != self.host
            || !current.capabilities.contains(&cap)
            || g.kind != principal && !(g.kind == Caller::Person && principal == Caller::Agent)
            || principal == Caller::Agent && cap == Capability::Browser
        {
            return Err(Refusal::Denied);
        }
        Ok(principal)
    }
}
/// Ephemeral browser channel. The token is sent in-band, never in the URL.
pub struct BrowserTunnel {
    attempt: Attempt,
    local: SocketAddrV4,
    remote: SocketAddrV4,
    secret: [u8; 32],
    device: [u8; 32],
    revision: [u8; 32],
}
impl BrowserTunnel {
    pub fn plan(
        devices: &Devices,
        catalog: &Catalog,
        attempt: &Attempt,
        g: &Grant,
        local: u16,
        remote: u16,
    ) -> Result<Self, Refusal> {
        devices.route(catalog, attempt, g, Caller::Person, Capability::Browser)?;
        if local == 0 || remote == 0 {
            return Err(Refusal::Invalid);
        }
        let addr = |p| SocketAddrV4::new(Ipv4Addr::LOCALHOST, p);
        Ok(Self {
            attempt: attempt.clone(),
            local: addr(local),
            remote: addr(remote),
            secret: random()?,
            device: g.device,
            revision: g.revision,
        })
    }
    pub fn endpoints(&self) -> (SocketAddrV4, SocketAddrV4) {
        (self.local, self.remote)
    }
    pub fn token(&self) -> &[u8; 32] {
        &self.secret
    }
    pub fn authorize(
        &self,
        devices: &Devices,
        catalog: &Catalog,
        g: &Grant,
        origin: &str,
        token: &[u8; 32],
    ) -> Result<(), Refusal> {
        devices.route(
            catalog,
            &self.attempt,
            g,
            Caller::Person,
            Capability::Browser,
        )?;
        if g.device != self.device
            || g.revision != self.revision
            || origin != format!("http://{}", self.local)
            || !bool::from(self.secret.ct_eq(token))
        {
            return Err(Refusal::Denied);
        }
        Ok(())
    }
}

#[test]
fn clone_rotates_identity_without_touching_catalog() {
    use super::hosts::Installation;
    use std::fs;
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let path = dir.join("installation.json");
    fs::write(dir.join("hosts.json"), "preserve me").unwrap();
    let open = |marker| Devices::for_installation(Installation::load(dir, marker).unwrap());
    let original = open(Some(b"original-instance"));
    assert_eq!(open(None).host, original.host);
    assert_eq!(open(Some(b"original-instance")).pin, original.pin);
    let clone = open(Some(b"cloned-instance"));
    assert_ne!(original.host, clone.host);
    assert_ne!(original.pin, clone.pin);
    assert_eq!(open(None).host, clone.host);
    assert!(
        !fs::read_to_string(&path)
            .unwrap()
            .contains("cloned-instance")
    );
    assert_eq!(
        fs::read_to_string(dir.join("hosts.json")).unwrap(),
        "preserve me"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    fs::write(&path, "broken").unwrap();
    assert!(matches!(
        Installation::load(dir, Some(b"new")),
        Err(Refusal::Storage)
    ));
    assert_eq!(fs::read_to_string(path).unwrap(), "broken");
}
