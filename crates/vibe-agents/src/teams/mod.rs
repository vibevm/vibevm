#![deny(unsafe_code)]
use crate::{
    HostId,
    launch_seam::*,
    orchestration::{Error, Result, nonce},
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Write,
    path::Path,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use subtle::ConstantTimeEq;
#[derive(Default, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    #[default]
    Off,
    InProcess,
    NativePanes,
}
pub type Env = BTreeMap<String, String>;
pub fn environment(mode: Mode, mut env: Env, dir: &Path, binary: Option<&Path>) -> Result<Env> {
    for key in [
        "TMUX",
        "TMUX_PANE",
        "VIBE_TEAM_TOKEN",
        "VIBE_TEAM_ID",
        "VIBE_TEAM_LEADER",
        "VIBE_TEAM_SHIM",
        "VIBE_TEAM_SHIM_DIR",
        "CLAUDE_CODE_EXPERIMENTAL_AGENT_TEAMS",
    ] {
        env.remove(key);
    }
    if mode == Mode::Off {
        return Ok(env);
    }
    env.insert("CLAUDE_CODE_EXPERIMENTAL_AGENT_TEAMS".into(), "1".into());
    if mode == Mode::InProcess || cfg!(windows) {
        return Ok(env);
    }
    let path = |p: &Path| {
        p.is_absolute()
            .then(|| p.to_str().map(String::from))
            .flatten()
            .ok_or(Error::Invalid("invalid_path"))
    };
    let id = nonce()?;
    let shim = path(dir)?;
    let key = if env.contains_key("Path") {
        "Path"
    } else {
        "PATH"
    };
    let paths = std::env::join_paths(
        std::iter::once(dir.to_owned()).chain(
            std::env::split_paths(env.get(key).map(String::as_str).unwrap_or(""))
                .filter(|p| !p.as_os_str().is_empty()),
        ),
    )
    .map_err(|_| Error::Invalid("path"))?;
    env.insert(
        key.into(),
        paths.to_str().ok_or(Error::Invalid("path"))?.into(),
    );
    for (k, v) in [
        ("TMUX", format!("{shim}/{id},0,0")),
        ("TMUX_PANE", "%1".into()),
        ("TERM", "screen-256color".into()),
        ("COLORTERM", "truecolor".into()),
        ("VIBE_TEAM_TOKEN", nonce()?),
        ("VIBE_TEAM_ID", id),
        ("VIBE_TEAM_LEADER", "%1".into()),
        ("VIBE_TEAM_SHIM_DIR", shim),
    ] {
        env.insert(k.into(), v);
    }
    if let Some(bin) = binary {
        env.insert("VIBE_TEAM_SHIM".into(), path(bin)?);
    }
    Ok(env)
}
#[derive(Default)]
struct Panes {
    next: usize,
    inputs: BTreeMap<String, Input>,
    output: BTreeMap<String, std::sync::Arc<Mutex<Vec<u8>>>>,
    live: BTreeMap<String, Box<dyn ProcessHandle>>,
    blocked: BTreeSet<String>,
}
pub struct Team {
    env: Env,
    cwd: std::path::PathBuf,
    executor: Box<dyn ProcessExecutor>,
    panes: Mutex<Panes>,
    members: Mutex<BTreeSet<String>>,
    closed: AtomicBool,
}
fn ok(text: &str) -> Value {
    json!({"exit_code":0,"stdout":text,"stderr":""})
}
fn fail() -> Value {
    json!({"exit_code":1,"stdout":"","stderr":"tmux: refused command\n"})
}
impl Team {
    pub fn new(
        env: Env,
        cwd: std::path::PathBuf,
        executor: Box<dyn ProcessExecutor>,
    ) -> Result<Self> {
        if env.get("VIBE_TEAM_TOKEN").is_none_or(|t| t.len() != 43)
            || !env.contains_key("VIBE_TEAM_ID")
        {
            return Err(Error::Invalid("team"));
        }
        Ok(Self {
            env,
            cwd,
            executor,
            panes: Mutex::new(Panes {
                next: 2,
                ..Default::default()
            }),
            members: Mutex::new(BTreeSet::from(["%1".into()])),
            closed: AtomicBool::new(false),
        })
    }
    pub fn close(&self) -> bool {
        self.closed.store(true, Ordering::Release);
        let Ok(mut panes) = self.panes.lock() else {
            return false;
        };
        panes
            .live
            .retain(|_, h| h.terminate().is_err() || !matches!(h.alive(), Ok(false)));
        panes.live.is_empty()
    }
    pub fn command(
        &self,
        id: &str,
        token: &str,
        caller: &str,
        argv: &[String],
        cancel: &AtomicBool,
    ) -> Value {
        let auth = || {
            !self.closed.load(Ordering::Acquire)
                && !cancel.load(Ordering::Acquire)
                && self.members.lock().is_ok_and(|set| set.contains(caller))
        };
        if self.env["VIBE_TEAM_ID"] != id
            || !bool::from(
                self.env["VIBE_TEAM_TOKEN"]
                    .as_bytes()
                    .ct_eq(token.as_bytes()),
            )
            || !auth()
        {
            return fail();
        }
        let Some((cmd, args)) = argv.split_first() else {
            return fail();
        };
        match cmd.as_str() {
            "-V" | "-v" => return ok("tmux 3.4\n"),
            "show-options" => {
                let flags = args
                    .iter()
                    .filter(|s| s.starts_with('-'))
                    .cloned()
                    .collect::<String>();
                let key = args.last().map(String::as_str).unwrap_or("");
                let value = match key {
                    "extended-keys" => "on",
                    "focus-events" => "off",
                    "default-shell" => self
                        .env
                        .get("SHELL")
                        .map(String::as_str)
                        .unwrap_or("/bin/sh"),
                    _ if flags.contains('q') => return ok(""),
                    _ => return fail(),
                };
                return ok(&if flags.contains('v') {
                    format!("{value}\n")
                } else {
                    format!("{key} {value}\n")
                });
            }
            "display-message" => return ok(&format!("{caller}\n")),
            "resize-pane" | "set-option" | "has-session" | "list-clients" => return ok(""),
            _ => {}
        }
        let Ok(mut panes) = self.panes.lock() else {
            return fail();
        };
        if !auth() {
            return fail();
        }
        let mut unavailable = BTreeSet::new();
        panes.live.retain(|key, h| match h.alive() {
            Ok(false) => {
                if let Ok(mut members) = self.members.lock() {
                    members.remove(key);
                }
                false
            }
            Err(_) => {
                unavailable.insert(key.clone());
                true
            }
            _ => true,
        });
        let mut target = caller;
        let mut rest = args;
        while let Some((flag, tail)) = rest.split_first() {
            match flag.as_str() {
                "--" => {
                    rest = tail;
                    break;
                }
                "-t" | "-F" | "-c" => {
                    let Some((value, left)) = tail.split_first() else {
                        return fail();
                    };
                    if flag == "-t" {
                        target = value
                    }
                    rest = left
                }
                "-d" | "-h" | "-v" | "-P" | "-k" | "-l" => rest = tail,
                _ => break,
            }
        }
        if !auth()
            || target != "%1" && !panes.live.contains_key(target)
            || panes.blocked.contains(target)
            || unavailable.contains(target)
        {
            return fail();
        }
        match cmd.as_str() {
            "list-panes" => ok(&format!(
                "%1\n{}",
                panes
                    .live
                    .keys()
                    .map(|k| format!("{k}\n"))
                    .collect::<String>()
            )),
            "last-pane" | "select-layout" | "select-pane" => ok(""),
            "split-window" | "respawn-pane" | "kill-pane" => {
                let split = cmd == "split-window";
                if cmd != "kill-pane" && rest.first().is_none_or(String::is_empty) {
                    return fail();
                }
                if !split {
                    let Some(h) = panes.live.get_mut(target) else {
                        return fail();
                    };
                    if h.terminate().is_err() || !matches!(h.alive(), Ok(false)) {
                        panes.blocked.insert(target.into());
                        return fail();
                    }
                    panes.live.remove(target);
                    self.members.lock().unwrap().remove(target);
                    if cmd == "kill-pane" {
                        return ok("");
                    }
                }
                let key = if split {
                    let key = format!("%{}", panes.next);
                    panes.next += 1;
                    key
                } else {
                    target.into()
                };
                let mut env = self.env.clone();
                env.insert("TMUX_PANE".into(), key.clone());
                let Ok(token) = nonce() else { return fail() };
                self.members.lock().unwrap().insert(key.clone());
                let spec = LaunchSpec {
                    program: rest[0].clone(),
                    args: rest[1..].to_vec(),
                    env,
                    policy: EnvPolicy::Clear,
                    cwd: self.cwd.clone(),
                    launch_token: token,
                    host_target: HostId("local".into()),
                    prompt: PromptChannel::None,
                    stdio: StdioMode::Pipes,
                };
                let Ok(mut h) = self.executor.spawn(spec) else {
                    self.members.lock().unwrap().remove(&key);
                    return fail();
                };
                // Membership alone is stale if a process exited during spawn.
                if split
                    && (!auth()
                        || [target, caller].into_iter().any(|pane| {
                            pane != "%1"
                                && !panes
                                    .live
                                    .get_mut(pane)
                                    .is_some_and(|source| matches!(source.alive(), Ok(true)))
                        }))
                {
                    self.members.lock().unwrap().remove(&key);
                    if h.terminate().is_err() || !matches!(h.alive(), Ok(false)) {
                        panes.blocked.insert(key.clone());
                        panes.live.insert(key, h);
                    }
                    return fail();
                }
                if let Some(input) = h.take_stdin() {
                    panes.inputs.insert(key.clone(), input);
                }
                let buf = std::sync::Arc::new(Mutex::new(Vec::new()));
                panes.output.insert(key.clone(), buf.clone());
                for mut stream in [h.take_stdout(), h.take_stderr()].into_iter().flatten() {
                    let buf = buf.clone();
                    std::thread::spawn(move || {
                        let mut b = [0; 4096];
                        while let Ok(n) = stream.read(&mut b) {
                            if n == 0 {
                                break;
                            }
                            let mut out = buf.lock().unwrap();
                            out.extend_from_slice(&b[..n]);
                            let excess = out.len().saturating_sub(65536);
                            out.drain(..excess);
                        }
                    });
                }
                panes.live.insert(key.clone(), h);
                let mut receipt = ok(&format!("{key}\n"));
                receipt["placement"] = json!({"leader":"%1","quiet":true,"new":true});
                receipt
            }
            "send-keys" => {
                let Some(input) = panes.inputs.get_mut(target) else {
                    return fail();
                };
                for text in rest {
                    let bytes = if text == "Enter" {
                        b"\r".as_slice()
                    } else {
                        text.as_bytes()
                    };
                    if input.write_all(bytes).is_err() {
                        return fail();
                    }
                }
                ok("")
            }
            "capture-pane" => match panes.output.get(target) {
                Some(buf) => ok(&String::from_utf8_lossy(&buf.lock().unwrap())),
                None => fail(),
            },
            _ => fail(),
        }
    }
}

impl Drop for Team {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

#[cfg(all(test, unix))]
#[test]
fn split_rechecks_the_source_after_spawn() {
    struct ExitOnSplit(std::sync::atomic::AtomicUsize);
    impl ProcessExecutor for ExitOnSplit {
        fn spawn(
            &self,
            spec: LaunchSpec,
        ) -> std::result::Result<Box<dyn ProcessHandle>, LaunchError> {
            let n = self.0.fetch_add(1, Ordering::SeqCst);
            if n == 1 {
                // The first child waits for this marker before exiting.
                std::fs::write(spec.cwd.join("exit"), b"x").unwrap();
                for _ in 0..200 {
                    if spec.cwd.join("done").exists() {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            LocalProcessExecutor.spawn(spec)
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let env = environment(Mode::NativePanes, Env::new(), dir.path(), None).unwrap();
    let team = Team::new(
        env.clone(),
        dir.path().to_owned(),
        Box::new(ExitOnSplit(Default::default())),
    )
    .unwrap();
    let split = |target: &str, cmd: &str| {
        team.command(
            &env["VIBE_TEAM_ID"],
            &env["VIBE_TEAM_TOKEN"],
            "%1",
            &["split-window", "-t", target, "--", "/bin/sh", "-c", cmd].map(String::from),
            &AtomicBool::new(false),
        )
    };
    assert_eq!(
        split(
            "%1",
            "while [ ! -f exit ]; do /bin/sleep 0.01; done; : > done"
        )["exit_code"],
        0
    );
    assert_eq!(split("%2", "exit 0")["exit_code"], 1);
    assert!(!team.members.lock().unwrap().contains("%3"));
}
