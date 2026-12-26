#![deny(unsafe_code)]
use super::{Caller, Refusal, Target};
use crate::state_api::w9_w10::Hosts;
use std::{collections::BTreeMap, path::Path};

// hosts.json owns membership. Its legacy writer serializes only the names,
// so keep optional connection metadata keyed by that exact normalized name.
const FILE: &str = "ssh-targets.json";
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostRecord {
    pub host: String,
    pub username: Option<String>,
    pub port: u16,
    pub jump_host: Option<String>,
    pub identity_file: Option<String>,
    pub strict_host_key: bool,
}
impl HostRecord {
    pub fn parse(input: &str) -> Result<Self, Refusal> {
        let name = Hosts::normalize(input).map_err(|_| Refusal::Invalid)?;
        let (username, server) = name
            .split_once('@')
            .map_or((None, name.as_str()), |(u, s)| (Some(u.to_owned()), s));
        let (host, port) = match server.rsplit_once(':') {
            Some((h, p)) if !server.ends_with(']') => (h, p.parse().map_err(|_| Refusal::Invalid)?),
            _ => (server, 22),
        };
        Ok(Self {
            host: host.trim_matches(['[', ']']).into(),
            username,
            port,
            jump_host: None,
            identity_file: None,
            strict_host_key: false,
        })
    }
    fn destination(&self) -> String {
        let user = self
            .username
            .as_ref()
            .map(|u| format!("{u}@"))
            .unwrap_or_default();
        if self.host.contains(':') {
            format!("{user}[{}]", self.host)
        } else {
            format!("{user}{}", self.host)
        }
    }
    fn name(&self) -> Result<String, Refusal> {
        let name = Hosts::normalize(&format!("{}:{}", self.destination(), self.port))
            .map_err(|_| Refusal::Invalid)?;
        let parsed = Self::parse(&name)?;
        if parsed.host != self.host
            || parsed.username != self.username
            || parsed.port != self.port
            || self
                .jump_host
                .as_ref()
                .is_some_and(|j| j.starts_with("ssh://") || Self::parse(j).is_err())
            || self
                .identity_file
                .as_ref()
                .is_some_and(|p| p.starts_with('-') || p.contains(char::is_control))
        {
            return Err(Refusal::Invalid);
        }
        Ok(name)
    }
    pub fn save(&self, dir: &Path, caller: Caller) -> Result<(), Refusal> {
        caller.person()?;
        let name = self.name()?;
        super::super::hosts::private_update(dir, FILE, |data| {
            let mut rows: BTreeMap<String, serde_json::Value> =
                serde_json::from_slice(data.unwrap_or(b"{}")).map_err(|_| Refusal::Storage)?;
            rows.insert(
                name,
                serde_json::to_value(self).map_err(|_| Refusal::Storage)?,
            );
            Ok((
                (),
                Some(serde_json::to_vec(&rows).map_err(|_| Refusal::Storage)?),
            ))
        })
    }
    pub fn load(dir: &Path, name: &str) -> Result<Option<Self>, Refusal> {
        let path = dir.join(FILE);
        if path.is_symlink() {
            return Err(Refusal::Storage);
        }
        let data = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(Refusal::Storage),
        };
        let mut rows: BTreeMap<String, serde_json::Value> =
            serde_json::from_slice(&data).map_err(|_| Refusal::Storage)?;
        let Some(row) = rows.remove(name) else {
            return Ok(None);
        };
        let record: Self = serde_json::from_value(row).map_err(|_| Refusal::Storage)?;
        if record.name()? != name {
            return Err(Refusal::Invalid);
        }
        Ok(Some(record))
    }
    pub(super) fn target(&self) -> Target {
        Target {
            destination: self.destination(),
            port: Some(self.port),
            jump: self.jump_host.clone(),
            identity_file: self.identity_file.clone().filter(|s| !s.is_empty()),
            unclaimed_hostname: None,
        }
    }
}

#[test]
fn structured_endpoints() {
    for (input, host, port) in [
        ("example.org", "example.org", 22),
        ("192.0.2.1:2022", "192.0.2.1", 2022),
        ("[::1]", "::1", 22),
        ("dev@[::1]:2222", "::1", 2222),
    ] {
        let row = HostRecord::parse(input).unwrap();
        assert_eq!((row.host.as_str(), row.port), (host, port));
        assert_eq!(row.name().unwrap(), input);
    }
    for bad in [
        "-oProxyCommand=bad",
        "u@-oProxyCommand=bad",
        "-o@server",
        "a b",
        "a\nb",
        "host:+1",
        "host:0",
        "host:65536",
        "host:2e3",
        "host:2000.5",
        "u@@host",
        "::1",
    ] {
        assert!(HostRecord::parse(bad).is_err(), "{bad}");
    }
}
#[test]
fn full_record_roundtrip_and_plan() {
    use super::{Client, Mode, Platform};
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let name = "dev@[::1]:2222";
    let mut row = HostRecord::parse(&format!("ssh://{name}")).unwrap();
    row.jump_host = Some("user@gateway:2200".into());
    row.identity_file = Some("/home/user/my key".into());
    row.strict_host_key = true;
    assert_eq!(row.save(dir, Caller::Agent), Err(Refusal::Denied));
    row.save(dir, Caller::Person).unwrap();
    HostRecord::parse("other")
        .unwrap()
        .save(dir, Caller::Person)
        .unwrap();
    assert_eq!(HostRecord::load(dir, name).unwrap().as_ref(), Some(&row));
    let client = Client {
        state: dir.to_owned(),
        platform: Platform::Linux,
        reuse: None,
        targets: [(name.into(), HostRecord::parse(name).unwrap().target())].into(),
    };
    let plan = client
        .plan_with(
            &serde_json::json!({}),
            name,
            Caller::Person,
            Mode::Managed,
            String::new(),
        )
        .unwrap();
    for value in [
        "2222",
        "dev@::1",
        "user@gateway:2200",
        "/home/user/my key",
        "StrictHostKeyChecking=yes",
    ] {
        assert!(plan.args.iter().any(|a| a == value), "{value}");
    }
}
