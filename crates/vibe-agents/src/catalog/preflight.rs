#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A07-catalog-and-launch#preflight"
);
use super::probe::run;
use crate::{Tier1Agent as Agent, launch_seam::ProcessExecutor};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::{Condvar, Mutex},
    time::{Duration, Instant},
};
#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Verdict {
    Ready,
    Missing,
    CwdAccessDenied,
    TooOld,
    Unknown,
}
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct Check {
    pub agent: Agent,
    pub executable: Option<PathBuf>,
    pub status: Verdict,
    pub version: Option<String>,
    pub minimum_version: Option<String>,
    pub model_flag: bool,
}
impl Check {
    pub fn launchable(&self) -> bool {
        matches!(self.status, Verdict::Ready | Verdict::Unknown) && self.executable.is_some()
    }
}
#[derive(Default, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Search {
    pub dirs: Vec<PathBuf>,
    pub only: Option<Agent>,
    pub disabled: BTreeSet<Agent>,
    pub overrides: BTreeMap<Agent, String>,
    pub floors: BTreeMap<Agent, Vec<[u32; 3]>>,
}
pub(super) fn local(path: &Path) -> bool {
    let s = path
        .to_string_lossy()
        .to_ascii_lowercase()
        .replace('\\', "/");
    !s.starts_with("//")
        && !(std::env::var_os("WSL_DISTRO_NAME").is_some() && s.starts_with("/mnt/"))
}
fn executable(p: &Path, dir: bool) -> bool {
    if !local(p) {
        return false;
    }
    let Ok(m) = p.metadata() else { return false };
    if dir && !m.is_dir() || !dir && !m.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if m.permissions().mode() & 0o111 == 0 {
            return false;
        }
    }
    true
}
fn deadline(seconds: u64) -> Instant {
    Instant::now() + Duration::from_secs(seconds)
}
impl Search {
    pub fn local() -> Self {
        let mut dirs: Vec<_> = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
            .filter(|p| p.is_absolute() && local(p))
            .collect();
        if let Some(home) = std::env::home_dir() {
            for dir in [
                ".local/bin",
                ".cargo/bin",
                ".opencode/bin",
                ".hermes/bin",
                ".npm-global/bin",
                "AppData/Roaming/npm",
            ] {
                dirs.push(home.join(dir))
            }
        }
        if cfg!(unix) {
            dirs.extend(
                ["/usr/local/bin", "/opt/homebrew/bin", "/usr/bin", "/bin"].map(PathBuf::from),
            )
        }
        Self {
            dirs,
            ..Self::default()
        }
    }
    fn candidates(&self, name: &str) -> Vec<PathBuf> {
        let name = name
            .strip_prefix("& ")
            .unwrap_or(name)
            .trim_matches(['\'', '"']);
        let path = name
            .strip_prefix("~/")
            .and_then(|s| std::env::home_dir().map(|h| h.join(s)))
            .unwrap_or_else(|| PathBuf::from(name));
        let mut result = vec![];
        for dir in self
            .dirs
            .iter()
            .map(PathBuf::as_path)
            .chain(path.is_absolute().then_some(Path::new("")))
        {
            let path = dir.join(&path);
            for ext in if cfg!(windows) {
                &["", "com", "exe"][..]
            } else {
                &[""][..]
            } {
                let p = if ext.is_empty() {
                    path.clone()
                } else {
                    path.with_extension(ext)
                };
                if p.is_absolute()
                    && executable(&p, false)
                    && !result.contains(&p)
                    && !matches!(
                        p.file_stem()
                            .and_then(|s| s.to_str())
                            .map(str::to_ascii_lowercase)
                            .as_deref(),
                        Some("wsl" | "wslhost" | "wslconfig")
                    )
                {
                    result.push(p)
                }
            }
        }
        result
    }
    pub fn inventory(&self, exec: &dyn ProcessExecutor, cwd: &Path) -> Vec<Check> {
        Agent::ALL
            .into_iter()
            .filter(|a| self.only.is_none_or(|x| x == *a) && !self.disabled.contains(a))
            .map(|a| self.check(exec, cwd, a))
            .collect()
    }
    pub fn check(&self, exec: &dyn ProcessExecutor, cwd: &Path, agent: Agent) -> Check {
        let mut c = Check {
            agent,
            status: Verdict::CwdAccessDenied,
            version: None,
            minimum_version: None,
            executable: None,
            model_flag: false,
        };
        if !executable(cwd, true) {
            return c;
        }
        c.status = Verdict::Missing;
        let name = self
            .overrides
            .get(&agent)
            .map(String::as_str)
            .unwrap_or(agent.slug());
        let hermes = agent == Agent::Hermes;
        let end = deadline(5);
        for path in self.candidates(name) {
            let Some(r) = run(exec, &path, &["--version"], hermes, end, 4096) else {
                continue;
            };
            c.status = Verdict::Unknown;
            if let Some(v) = regex::Regex::new(r"\bv?([0-9]+\.[0-9]+\.[0-9]+)\b")
                .unwrap()
                .captures(&r.text)
                .and_then(|x| triplet(&x[1]))
            {
                c.version = Some(version(v));
                let floors = self.floors.get(&agent).map(Vec::as_slice).unwrap_or(
                    if agent == Agent::OpenCode {
                        &[[1, 18, 31], [2, 0, 14]]
                    } else {
                        &[]
                    },
                );
                let floor = floors
                    .iter()
                    .filter(|f| f[0] <= v[0])
                    .max()
                    .or_else(|| floors.iter().min());
                c.status = if let Some(f) = floor.filter(|f| v < **f) {
                    c.minimum_version = Some(version(*f));
                    Verdict::TooOld
                } else {
                    Verdict::Ready
                };
            }
            c.model_flag =
                run(exec, &path, &["--help"], hermes, deadline(5), 262144).is_some_and(|r| {
                    r.ok && regex::Regex::new(r"(?:^|[\s,\[])--model(?:$|[\s,=\]])")
                        .unwrap()
                        .is_match(&r.text)
                });
            c.executable = Some(path);
            break;
        }
        c
    }
    pub fn hosted(
        &self,
        exec: &dyn ProcessExecutor,
        gitlab: bool,
        prior: &Forge,
        now: u64,
    ) -> Forge {
        if prior.auth_retry_at.is_some_and(|t| t > now) {
            return prior.clone();
        }
        let end = deadline(5);
        let mut f = Forge::default();
        for path in self
            .candidates(if gitlab { "glab" } else { "gh" })
            .into_iter()
            .take(4)
        {
            if !run(exec, &path, &["--version"], false, end, 4096).is_some_and(|r| r.ok) {
                continue;
            }
            f.installed = true;
            f.authenticated = prior.authenticated;
            let Some(status) = run(exec, &path, &["auth", "status"], false, end, 16384) else {
                break;
            };
            let text = status.text.to_lowercase();
            if text.contains("rate limit") {
                f.auth_retry_at = Some(now.saturating_add(60000))
            } else if [
                "not logged in",
                "not logged into",
                "no token",
                "invalid token",
                "expired",
            ]
            .iter()
            .any(|s| text.contains(s))
            {
                f.authenticated = false
            } else if status.timeout || text.contains("timed out") || text.contains("etimedout") {
                let read = |args: &[&str]| {
                    run(exec, &path, args, false, deadline(2), 4096).filter(|r| !r.timeout)
                };
                let result = if gitlab {
                    read(&["config", "get", "token", "--host", "gitlab.com"]).and_then(|r| {
                        if !r.text.trim().is_empty() {
                            return Some(r);
                        }
                        let host = read(&["config", "get", "host"])?;
                        let host = host
                            .text
                            .trim()
                            .split("://")
                            .last()?
                            .split('/')
                            .next()?
                            .to_ascii_lowercase();
                        if host.is_empty()
                            || host == "gitlab.com"
                            || !host
                                .chars()
                                .all(|c| c.is_ascii_alphanumeric() || ".-".contains(c))
                        {
                            return Some(r);
                        }
                        read(&["config", "get", "token", "--host", &host])
                    })
                } else {
                    read(&["auth", "token"])
                };
                if let Some(r) = result {
                    f.authenticated = r.ok && !r.text.trim().is_empty()
                }
            } else {
                f.authenticated =
                    status.ok || text.contains("logged in") || text.contains("active account: true")
            }
            break;
        }
        f
    }
    pub fn git(&self, exec: &dyn ProcessExecutor) -> Option<PathBuf> {
        let end = deadline(5);
        self.candidates("git")
            .into_iter()
            .take(4)
            .find(|p| run(exec, p, &["--version"], false, end, 4096).is_some_and(|r| r.ok))
    }
}
fn triplet(s: &str) -> Option<[u32; 3]> {
    let mut n = s.split('.').map(|s| s.parse().ok());
    Some([n.next()??, n.next()??, n.next()??])
}
fn version([a, b, c]: [u32; 3]) -> String {
    format!("{a}.{b}.{c}")
}
#[derive(Clone, Default, Debug, Serialize)]
pub struct Forge {
    pub installed: bool,
    pub authenticated: bool,
    pub auth_retry_at: Option<u64>,
}
#[derive(Clone, Default, Debug, Serialize)]
pub struct Inventory {
    pub agents: Vec<Check>,
    pub git: Option<PathBuf>,
    pub gh: Forge,
    pub glab: Forge,
}
#[derive(Default)]
struct Slot {
    generation: u64,
    scanned: u64,
    running: bool,
    value: Option<(u64, Inventory)>,
}
#[derive(Default)]
pub struct Cache {
    state: Mutex<BTreeMap<(String, PathBuf, Search), Slot>>,
    wake: Condvar,
}
impl Cache {
    /// Host is local or the distribution in which this process is already running.
    pub fn refresh(
        &self,
        exec: &dyn ProcessExecutor,
        host: &str,
        cwd: &Path,
        search: &Search,
        now: u64,
        force: bool,
    ) -> Result<(Inventory, bool), &'static str> {
        if host != "local" && std::env::var("WSL_DISTRO_NAME").ok().as_deref() != Some(host) {
            return Err("unserved host");
        }
        let key = (host.to_owned(), cwd.to_owned(), search.clone());
        let mut state = self.state.lock().unwrap();
        while !force && state.get(&key).is_some_and(|s| s.running) {
            state = self.wake.wait(state).unwrap()
        }
        if state.len() >= 128 && !state.contains_key(&key) {
            if let Some(k) = state
                .iter()
                .find(|(_, s)| !s.running)
                .map(|(k, _)| k.clone())
            {
                state.remove(&k);
            } else {
                return Err("preflight busy");
            }
        }
        let slot = state.entry(key.clone()).or_default();
        let (stamp, mut result) = slot.value.clone().unwrap_or_default();
        let age = now.saturating_sub(stamp);
        if !force && slot.value.is_some() && now.saturating_sub(slot.scanned) < 15000 {
            return Ok((result, false));
        }
        slot.running = true;
        static SERIAL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        slot.generation = SERIAL.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let generation = slot.generation;
        let first = slot.value.is_none();
        drop(state);
        let agents = search.inventory(exec, cwd);
        let installed = |rows: &[Check]| {
            rows.iter()
                .filter(|c| c.executable.is_some())
                .map(|c| c.agent)
                .collect::<BTreeSet<_>>()
        };
        let changed = force || installed(&agents) != installed(&result.agents);
        result.agents = agents;
        let update = first || force || age >= 30000;
        if update {
            result.git = search.git(exec);
            if first
                || force
                || host != "local"
                || !result.gh.authenticated
                || !result.glab.authenticated
            {
                result.gh = search.hosted(exec, false, &result.gh, now);
                result.glab = search.hosted(exec, true, &result.glab, now)
            }
        }
        let mut state = self.state.lock().unwrap();
        let Some(slot) = state.get_mut(&key) else {
            return Ok((result, false));
        };
        if slot.generation != generation {
            return Ok((result, false));
        }
        slot.scanned = now;
        slot.value = Some((if update { now } else { stamp }, result.clone()));
        slot.running = false;
        self.wake.notify_all();
        Ok((result, changed))
    }
}
