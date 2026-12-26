#![deny(unsafe_code)]
use super::*;

pub(super) struct Endpoint {
    pub name: String,
    pub destination: String,
    pub host: String,
    pub port: u16,
    pub lookup: String,
}
impl Endpoint {
    pub fn parse(input: &str) -> Checked<Self> {
        let invalid = "invalid_host";
        let address = input.strip_prefix("ssh://").unwrap_or(input);
        let (user, server) = match address.split_once('@') {
            Some((u, s)) if valid_label(u) => (format!("{u}@"), s),
            Some(_) => return Err(invalid),
            None => (String::new(), address),
        };
        let (host, suffix) = if let Some(ip) = server.strip_prefix('[') {
            let (ip, rest) = ip.split_once(']').ok_or(invalid)?;
            (
                ip.parse::<std::net::Ipv6Addr>()
                    .map_err(|_| invalid)?
                    .to_string(),
                rest,
            )
        } else {
            let (host, rest) = server.split_at(server.find(':').unwrap_or(server.len()));
            if !valid_label(host) {
                return Err(invalid);
            }
            (host.to_owned(), rest)
        };
        let port = if suffix.is_empty() {
            22
        } else {
            suffix
                .strip_prefix(':')
                .filter(|v| v.bytes().all(|c| c.is_ascii_digit()))
                .and_then(|v| v.parse::<u16>().ok())
                .filter(|v| *v != 0)
                .ok_or(invalid)?
        };
        let destination = format!("{user}{host}");
        let lookup = if port == 22 {
            host.clone()
        } else {
            format!("[{host}]:{port}")
        };
        let mut name = if host.contains(':') {
            format!("{user}[{host}]")
        } else {
            destination.clone()
        };
        if port != 22 {
            name.push_str(&format!(":{port}"));
        }
        if name == "here" {
            return Err(invalid);
        }
        Ok(Self {
            name,
            destination,
            host,
            port,
            lookup,
        })
    }
    pub fn probe(&self) -> Command {
        let mut cmd = Command::new("ssh-keyscan");
        cmd.args([
            "-T",
            "4",
            "-t",
            "ed25519",
            "-p",
            &self.port.to_string(),
            &self.host,
        ]);
        cmd
    }
}
fn valid_label(name: &str) -> bool {
    name.len() <= 253
        && name
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-._".contains(&c))
}
impl Hosts {
    pub(crate) fn lookup_name(input: &str) -> Checked<String> {
        Ok(Endpoint::parse(input)?.lookup)
    }
    pub fn normalize(input: &str) -> Checked<String> {
        Ok(Endpoint::parse(input)?.name)
    }
    pub fn rename(&mut self, old: &str, input: &str) -> Checked<()> {
        self.change("rename", input, Some(old))
    }
}
#[test]
fn endpoint_identity_and_probe() {
    for bad in [
        "-o",
        "a:0",
        "a:65536",
        "a:+1",
        "a:2e3",
        "a:2000.5",
        "a:",
        "[abc]:22",
        "u@@h",
        "ssh://h/path",
        "::1",
    ] {
        assert!(Endpoint::parse(bad).is_err(), "{bad}");
    }
    for (input, host, port, key) in [
        ("example.test", "example.test", 22, "example.test"),
        (
            "ssh://user@other.test:2222",
            "other.test",
            2222,
            "[other.test]:2222",
        ),
        ("[::1]:65535", "::1", 65535, "[::1]:65535"),
    ] {
        let e = Endpoint::parse(input).unwrap();
        assert_eq!(e.lookup, key);
        let cmd = e.probe();
        let args = cmd
            .get_args()
            .map(|s| s.to_str().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(&args[4..], ["-p", &port.to_string(), host]);
    }
}
