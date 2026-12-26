#![deny(unsafe_code)]
//! The host supplies the complete child profile; paths never come from ambient variables.
use crate::orchestration::{Error, Result, hash, now};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
mod policy;
pub(crate) use policy::allows_changes;
const INVALID: Error = Error::Invalid("unsafe_trust_target");
pub fn wsl(path: &str, homes: &BTreeMap<String, String>, distro: &str) -> Option<String> {
    homes.get(distro)?;
    let path = path.replace('\\', "/");
    if path.split('/').any(|s| s == "..") {
        return None;
    }
    for prefix in ["//wsl$/", "//wsl.localhost/"] {
        if let Some(rest) = path.strip_prefix(prefix) {
            let (name, tail) = rest.split_once('/')?;
            return name
                .eq_ignore_ascii_case(distro)
                .then(|| format!("/{tail}"));
        }
    }
    let (drive, tail) = path.split_once(":/")?;
    (drive.len() == 1 && drive.as_bytes()[0].is_ascii_alphabetic())
        .then(|| format!("/mnt/{}/{tail}", drive.to_lowercase()))
}
fn read(path: &Path) -> Result<Option<Vec<u8>>> {
    match path.symlink_metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Ok(m) if m.is_file() && m.len() < 16 * 1024 * 1024 => Ok(Some(fs::read(path)?)),
        _ => Err(INVALID),
    }
}
fn document(raw: &Option<Vec<u8>>) -> Result<Value> {
    match raw {
        None => Ok(json!({})),
        Some(b) => {
            let v: Value = serde_json::from_slice(b.strip_prefix(b"\xef\xbb\xbf").unwrap_or(b))?;
            if !v.is_object() {
                return Err(INVALID);
            }
            Ok(v)
        }
    }
}
fn publish(path: &Path, v: &Value, before: &Option<Vec<u8>>) -> Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().ok_or(INVALID)?)?;
    tmp.write_all(&serde_json::to_vec_pretty(v)?)?;
    tmp.as_file().sync_all()?;
    if read(path)? != *before {
        return Err(Error::Invalid("plan_changed"));
    }
    tmp.persist(path).map_err(|e| e.error)?;
    Ok(())
}
fn safe(path: &Path) -> Result<PathBuf> {
    if !path.is_absolute()
        || path.canonicalize()? != path
        || path.parent().is_none()
        || path.to_str().is_none()
    {
        return Err(INVALID);
    }
    #[cfg(target_os = "linux")]
    if path
        .to_string_lossy()
        .chars()
        .any(|c| matches!(c, '\u{300}'..='\u{36f}'))
    {
        return Err(INVALID);
    }
    Ok(path.to_owned())
}
fn pointer(path: &Path) -> Result<String> {
    let s = String::from_utf8(read(path)?.ok_or(INVALID)?).map_err(|_| INVALID)?;
    if s.lines().count() != 1 {
        return Err(INVALID);
    }
    Ok(s.trim_end().into())
}
fn roots(root: &Path, home: &Path) -> Result<Vec<PathBuf>> {
    let mut paths = vec![safe(root)?];
    if root == home {
        return Err(INVALID);
    }
    let git = root.join(".git");
    match git.symlink_metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(paths),
        Ok(m) if m.is_dir() => return Ok(paths),
        Ok(m) if m.is_file() => {}
        _ => return Err(INVALID),
    }
    let dir = safe(Path::new(
        pointer(&git)?.strip_prefix("gitdir: ").ok_or(INVALID)?,
    ))?;
    let worktrees = dir.parent().ok_or(INVALID)?;
    let common = worktrees.parent().ok_or(INVALID)?;
    if worktrees.file_name().is_none_or(|s| s != "worktrees")
        || pointer(&dir.join("commondir"))? != "../.."
        || Path::new(&pointer(&dir.join("gitdir"))?) != git
        || !common.join("objects").is_dir()
        || !common.join("HEAD").is_file()
    {
        return Err(INVALID);
    }
    let main = if common.ends_with(".git") {
        common.parent().ok_or(INVALID)?
    } else {
        common
    };
    if main == home {
        return Err(INVALID);
    }
    paths.push(safe(main)?);
    Ok(paths)
}
pub struct Profile {
    pub home: PathBuf,
    pub claude_dir: Option<PathBuf>,
    pub ledger: PathBuf,
}
impl Profile {
    pub fn from_child(env: &BTreeMap<String, String>, ledger: PathBuf) -> Result<Self> {
        Ok(Self {
            home: env
                .get("HOME")
                .or_else(|| env.get("USERPROFILE"))
                .ok_or(INVALID)?
                .into(),
            claude_dir: env.get("CLAUDE_CONFIG_DIR").map(Into::into),
            ledger,
        })
    }
    fn file(&self) -> Result<PathBuf> {
        Ok(safe(self.claude_dir.as_ref().unwrap_or(&self.home))?.join(".claude.json"))
    }
    pub fn entries(&self) -> Vec<Value> {
        read(&self.ledger)
            .and_then(|b| document(&b))
            .ok()
            .filter(|v| v["version"] == 1)
            .and_then(|v| v["entries"].as_array().cloned())
            .unwrap_or_default()
    }
    pub fn claude(&self, workspace: &Path, undo: bool, apply: Option<&str>) -> Result<Value> {
        let start = Instant::now();
        let file = self.file()?;
        let before = read(&file)?;
        let mut config = document(&before)?;
        let old = read(&self.ledger)?;
        let mut entries = self.entries();
        let mut changes = vec![];
        let mut mismatch = vec![];
        if undo {
            entries.retain(|entry| {
                if entry["file"] != json!(file)
                    || entry["workspace"] != json!(workspace)
                    || entry["agent"] != "claude"
                    || entry["value"] != true
                {
                    return true;
                }
                let Some(key) = entry["key"].as_str() else {
                    return true;
                };
                let Some(project) = config["projects"][key].as_object_mut() else {
                    mismatch.push(key.to_owned());
                    return true;
                };
                if project.get("hasTrustDialogAccepted") != Some(&Value::Bool(true)) {
                    mismatch.push(key.to_owned());
                    return true;
                }
                project.remove("hasTrustDialogAccepted");
                changes.push(json!({"key":key,"remove":"hasTrustDialogAccepted"}));
                false
            });
        } else {
            if config.get("projects").is_some() && !config["projects"].is_object() {
                return Err(INVALID);
            }
            for path in roots(workspace, &safe(&self.home)?)? {
                let key = path.to_str().ok_or(INVALID)?;
                if config["projects"].get(key).is_some() && !config["projects"][key].is_object() {
                    return Err(INVALID);
                }
                if config["projects"][key]
                    .get("hasTrustDialogAccepted")
                    .is_some()
                {
                    continue;
                }
                config["projects"][key]["hasTrustDialogAccepted"] = json!(true);
                changes.push(json!({"key":key,"hasTrustDialogAccepted":true}));
                entries.push(json!({"workspace":workspace,"file":file,"key":key,"value":true,"agent":"claude","date_ms":now()}));
            }
        }
        let mut plan = json!({"purpose":"folder trust","agent":"claude","workspace":workspace,"file":file,"diff":changes,"mismatch":mismatch,"before":before.as_ref().map(hash),"ledger_before":old.as_ref().map(hash)});
        if changes.is_empty() {
            return Ok(plan);
        }
        let digest = hash(plan.to_string());
        plan["plan_hash"] = json!(digest);
        plan["apply_hint"] = json!(format!("--apply {digest}"));
        if apply != Some(&digest) {
            plan["consent_required"] = json!(true);
            plan["exit_code"] = json!(8);
            return Ok(plan);
        }
        if start.elapsed() > Duration::from_millis(1500) {
            return Err(Error::Invalid("trust_timeout"));
        }
        if !undo
            && roots(workspace, &self.home)?.iter().any(|path| {
                config["projects"][path.to_string_lossy().as_ref()]["hasTrustDialogAccepted"]
                    != true
            })
        {
            return Err(INVALID);
        }
        if read(&self.ledger)? != old || self.file()? != file || self.ledger == file {
            return Err(INVALID);
        }
        publish(&file, &config, &before)?;
        publish(&self.ledger, &json!({"version":1,"entries":entries}), &old)?;
        plan["applied"] = json!(true);
        Ok(plan)
    }
}
#[derive(Default)]
pub struct Prepared {
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub forward: Option<String>,
    pub snapshot: Option<tempfile::NamedTempFile>,
}
pub struct Request<'a> {
    pub agent: &'a str,
    pub workspace: &'a Path,
    pub fresh: bool,
    pub global: bool,
    pub repo: Option<bool>,
    pub ssh: bool,
    pub qwen_rules: Option<&'a Path>,
    pub codex_candidate: bool,
}
impl Request<'_> {
    pub fn prepare(&self, args: &[String]) -> Result<Prepared> {
        let mut out = Prepared::default();
        if !self.fresh || !self.global || self.repo == Some(false) {
            return Ok(out);
        }
        let path = self.workspace.to_str().ok_or(INVALID)?;
        if self.ssh {
            out.forward = Some(path.into());
            return Ok(out);
        }
        match self.agent {
            "pi" if !args
                .iter()
                .any(|s| matches!(s.as_str(), "--approve" | "-a" | "--no-approve" | "-na")) =>
            {
                out.args.push("--approve".into())
            }
            "codex" if self.codex_candidate => {
                safe(self.workspace)?;
                out.args = vec![
                    "-c".into(),
                    format!(
                        "projects={{{}={{trust_level=\"trusted\"}}}}",
                        toml::Value::String(path.into())
                    ),
                ]
            }
            "qwen" if self.qwen_rules.is_some() => {
                safe(self.workspace)?;
                let mut rules = document(&read(self.qwen_rules.ok_or(INVALID)?)?)?;
                if rules
                    .as_object()
                    .ok_or(INVALID)?
                    .keys()
                    .any(|root| self.workspace.starts_with(root))
                {
                    return Ok(out);
                }
                rules[path] = json!("TRUST_FOLDER");
                let mut tmp = tempfile::NamedTempFile::new()?;
                tmp.write_all(&serde_json::to_vec(&rules)?)?;
                out.env.insert(
                    "QWEN_CODE_TRUSTED_FOLDERS_PATH".into(),
                    tmp.path().to_str().ok_or(INVALID)?.into(),
                );
                out.snapshot = Some(tmp)
            }
            _ => {}
        }
        Ok(out)
    }
}

/// Only host policy may opt a fresh launch into pre-trust. Never write a
/// persistent provider configuration on this path, even after timeout.
pub(crate) fn worker(agent: &str, workspace: &Path) -> Prepared {
    if !matches!(agent, "pi" | "qwen") {
        return Prepared::default();
    }
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    let agent = agent.to_owned();
    let workspace = workspace.to_owned();
    let _ = std::thread::Builder::new().spawn(move || {
        if policy::policy(&workspace) != policy::Policy::PreTrust {
            let _ = tx.send(Ok(Prepared::default()));
            return;
        }
        let rules = std::env::home_dir().map(|p| p.join(".qwen/trustedFolders.json"));
        let request = Request {
            agent: &agent,
            workspace: &workspace,
            fresh: true,
            global: true,
            repo: None,
            ssh: false,
            qwen_rules: rules.as_deref(),
            codex_candidate: false,
        };
        let _ = tx.send(request.prepare(&[]));
    });
    match rx.recv_timeout(Duration::from_millis(1500)) {
        Ok(Ok(prepared)) => prepared,
        _ => {
            eprintln!("workspace trust unavailable; continuing without pre-trust");
            Prepared::default()
        }
    }
}
