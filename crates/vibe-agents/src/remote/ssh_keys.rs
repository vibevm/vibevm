#![deny(unsafe_code)]
//! The state root must be a pre-created private application directory.
use super::{
    Caller, Refusal,
    hosts::{Attempt, Catalog},
};
use base64::{
    Engine,
    engine::general_purpose::{STANDARD, STANDARD_NO_PAD},
};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    path::PathBuf,
};
use tempfile::NamedTempFile;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Key {
    algorithm: String,
    data: String,
}
impl Key {
    pub fn parse(algorithm: &str, data: &str) -> Result<Self, Refusal> {
        if algorithm.is_empty()
            || !algorithm
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-@._".contains(&c))
            || data.len() > 65536
        {
            return Err(Refusal::Invalid);
        }
        let bytes = STANDARD.decode(data).map_err(|_| Refusal::Invalid)?;
        if bytes.len() <= 4 + algorithm.len()
            || bytes[..4] != (algorithm.len() as u32).to_be_bytes()
            || &bytes[4..4 + algorithm.len()] != algorithm.as_bytes()
        {
            return Err(Refusal::Invalid);
        }
        Ok(Self {
            algorithm: algorithm.into(),
            data: data.into(),
        })
    }
    pub fn fingerprint(&self) -> String {
        format!(
            "SHA256:{}",
            STANDARD_NO_PAD.encode(Sha256::digest(STANDARD.decode(&self.data).unwrap()))
        )
    }
}
pub fn changed(host: &str, ru: bool) -> String {
    if ru {
        format!("Ключ хоста {host} изменился · Подробности")
    } else {
        format!("Host key for {host} changed · Details")
    }
}
#[derive(Debug, PartialEq, Eq)]
pub enum Trust {
    Trusted,
    Confirm,
    VerifyCertificate,
}
fn matches_host(patterns: &str, host: &str) -> Result<bool, Refusal> {
    let mut positive = false;
    for pattern in patterns.split(',') {
        let raw = pattern.strip_prefix('!').unwrap_or(pattern);
        if raw.starts_with('|') {
            return Err(Refusal::Unverified);
        }
        let re = regex::escape(raw).replace("\\*", ".*").replace("\\?", ".");
        if regex::Regex::new(&format!("(?i)^{re}$"))
            .map_err(|_| Refusal::Invalid)?
            .is_match(host)
        {
            if raw != pattern {
                return Ok(false);
            }
            positive = true
        }
    }
    Ok(positive)
}
/// For hashed files use `lookup` first. A CA marker is never itself a host key:
/// only the system client can verify the signature, validity and principals.
pub fn inspect(host: &str, key: &Key, records: &str, strict: bool) -> Result<Trust, Refusal> {
    let (mut found, mut same, mut exact, mut ca) = (false, false, false, false);
    for line in records.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut fields = line.split_whitespace();
        let first = fields.next().ok_or(Refusal::Invalid)?;
        let (marker, patterns) = if first.starts_with('@') {
            (first, fields.next().ok_or(Refusal::Invalid)?)
        } else {
            ("", first)
        };
        if !matches_host(patterns, host)? {
            continue;
        }
        let algorithm = fields.next().ok_or(Refusal::Invalid)?;
        let data = fields.next().ok_or(Refusal::Invalid)?;
        match marker {
            "@revoked" => return Err(Refusal::Revoked),
            "@cert-authority" => ca = true,
            "" => {
                found = true;
                if algorithm == key.algorithm {
                    same = true;
                    exact |= data == key.data
                }
            }
            _ => return Err(Refusal::Unverified),
        }
    }
    if exact {
        Ok(Trust::Trusted)
    } else if same {
        Err(Refusal::ChangedKey)
    } else if ca && key.algorithm.ends_with("-cert-v01@openssh.com") {
        Ok(Trust::VerifyCertificate)
    } else if found || ca {
        Err(Refusal::UnknownKeyType)
    } else if strict {
        Err(Refusal::Strict)
    } else {
        Ok(Trust::Confirm)
    }
}
/// Read-only system lookup, including salted OpenSSH host hashes. Normalize
/// only matched output; never write a user file or interpret an I/O error as absence.
pub fn lookup(
    executor: &dyn crate::launch_seam::ProcessExecutor,
    path: &std::path::Path,
    host: &str,
) -> Result<String, Refusal> {
    use crate::launch_seam::*;
    use std::io::Read;
    if !path.is_absolute() || !valid_host(host) || !path.is_file() {
        return Err(Refusal::Invalid);
    }
    let spec = LaunchSpec {
        program: "ssh-keygen".into(),
        args: vec![
            "-F".into(),
            host.into(),
            "-f".into(),
            path.to_str().ok_or(Refusal::Invalid)?.into(),
        ],
        env: Default::default(),
        policy: EnvPolicy::AllowList(vec!["PATH".into(), "SYSTEMROOT".into()]),
        cwd: path.parent().ok_or(Refusal::Invalid)?.into(),
        launch_token: STANDARD_NO_PAD.encode(super::random()?),
        host_target: crate::HostId("local".into()),
        prompt: PromptChannel::None,
        stdio: StdioMode::Pipes,
    };
    let mut proc = executor.spawn(spec).map_err(|_| Refusal::Storage)?;
    let mut out = String::new();
    let mut err = Vec::new();
    let stderr = proc.take_stderr().ok_or(Refusal::Storage)?;
    let reader = std::thread::spawn(move || stderr.take(65536).read_to_end(&mut err));
    let n = proc
        .take_stdout()
        .ok_or(Refusal::Storage)?
        .take(1048576)
        .read_to_string(&mut out);
    if !matches!(n, Ok(0..=1048575)) {
        let _ = proc.kill();
        return Err(Refusal::Storage);
    }
    if !matches!(reader.join(), Ok(Ok(0))) {
        let _ = proc.kill();
        return Err(Refusal::Storage);
    }
    match proc.wait().map_err(|_| Refusal::Storage)?.code {
        Some(0) => {}
        Some(1) if out.is_empty() => return Ok(out),
        _ => return Err(Refusal::Storage),
    }
    let mut result = String::new();
    for line in out.lines().filter(|l| !l.starts_with('#')) {
        let mut f = line.split_whitespace();
        let first = f.next().ok_or(Refusal::Invalid)?;
        if first.starts_with('@') {
            result.push_str(first);
            result.push(' ');
            f.next().ok_or(Refusal::Invalid)?;
        }
        result.push_str(host);
        result.push(' ');
        result.push_str(&f.collect::<Vec<_>>().join(" "));
        result.push('\n');
    }
    Ok(result)
}
fn valid_host(h: &str) -> bool {
    !h.is_empty()
        && !h.starts_with('-')
        && h.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-:[]%".contains(&c))
}
pub struct KeyStore {
    root: PathBuf,
}
impl KeyStore {
    pub fn new(state: PathBuf) -> Result<Self, Refusal> {
        if !state.is_absolute()
            || !state.is_dir()
            || state.is_symlink()
            || state
                .canonicalize()
                .map_err(|_| Refusal::Storage)?
                .ancestors()
                .any(|p| {
                    p.file_name()
                        .is_some_and(|s| s.eq_ignore_ascii_case(".ssh"))
                })
        {
            return Err(Refusal::Invalid);
        }
        Ok(Self { root: state })
    }
    fn edit(
        &self,
        host: &str,
        change: impl FnOnce(&str) -> Result<String, Refusal>,
    ) -> Result<(), Refusal> {
        if !valid_host(host) {
            return Err(Refusal::Invalid);
        }
        let transaction = || -> io::Result<Result<(), Refusal>> {
            let path = self.root.join("known_hosts");
            let lock = self.root.join("known_hosts.lock");
            if lock.is_symlink() || path.is_symlink() {
                return Ok(Err(Refusal::Storage));
            }
            let guard = OpenOptions::new()
                .create(true)
                .truncate(false)
                .read(true)
                .write(true)
                .open(lock)?;
            guard.lock()?;
            let text = match fs::read_to_string(&path) {
                Ok(t) => t,
                Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
                Err(e) => return Err(e),
            };
            for line in text.lines() {
                let mut f = line.split_whitespace();
                if !valid_host(f.next().unwrap_or_default())
                    || Key::parse(f.next().unwrap_or_default(), f.next().unwrap_or_default())
                        .is_err()
                    || f.next().is_some()
                {
                    return Ok(Err(Refusal::Storage));
                }
            }
            let next = match change(&text) {
                Ok(v) => v,
                Err(e) => return Ok(Err(e)),
            };
            let mut tmp = NamedTempFile::new_in(&self.root)?;
            tmp.write_all(next.as_bytes())?;
            tmp.as_file().sync_all()?;
            tmp.persist(path)?;
            Ok(Ok(()))
        };
        transaction().map_err(|_| Refusal::Storage)?
    }
    pub fn accept(
        &self,
        catalog: &Catalog,
        attempt: &Attempt,
        caller: Caller,
        key: &Key,
        external: &str,
        strict: bool,
    ) -> Result<(), Refusal> {
        caller.person()?;
        catalog.check(attempt)?;
        let lookup = crate::state_api::w9_w10::Hosts::lookup_name(attempt.host())
            .map_err(|_| Refusal::Invalid)?;
        let host = lookup.as_str();
        self.edit(host, |text| {
            match inspect(host, key, &format!("{external}\n{text}"), strict)? {
                Trust::Trusted => return Ok(text.into()),
                Trust::VerifyCertificate => return Err(Refusal::Unverified),
                Trust::Confirm => {}
            }
            Ok(format!(
                "{}{host} {} {}\n",
                if text.is_empty() {
                    String::new()
                } else {
                    format!("{}\n", text.trim_end())
                },
                key.algorithm,
                key.data
            ))
        })
    }
    pub fn forget(&self, caller: Caller, host: &str) -> Result<(), Refusal> {
        caller.person()?;
        self.edit(host, |text| {
            Ok(text
                .split_inclusive('\n')
                .filter(|l| {
                    !l.split_whitespace()
                        .next()
                        .is_some_and(|h| h.eq_ignore_ascii_case(host))
                })
                .collect())
        })
    }
}
