#![deny(unsafe_code)]
//! Run-scoped CLI homes. Keep the directory alive until the process group stops.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A06-model-stand#isolation"
);
use super::*;
use std::{
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::SystemTime,
};
use tempfile::TempDir;
use vibe_agents::Tier1Agent;
pub struct Sandbox {
    home: TempDir,
    provider: Tier1Agent,
}
impl Sandbox {
    pub fn new(provider: Tier1Agent) -> io::Result<Self> {
        let home = tempfile::tempdir()?;
        for name in ["CODEX_HOME", "PI_CODING_AGENT_DIR"] {
            fs::create_dir(home.path().join(name))?
        }
        fs::write(home.path().join("stand.txt"), "before")?;
        Ok(Self { home, provider })
    }
    pub fn path(&self) -> &Path {
        self.home.path()
    }
    pub fn command(&self, exe: &Path) -> Command {
        let mut c = Command::new(exe);
        c.current_dir(self.path())
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("HOME", self.path())
            .env("USERPROFILE", self.path())
            .env("TMPDIR", self.path())
            .env("TEMP", self.path())
            .env("TMP", self.path())
            .env("LANG", "C.UTF-8")
            .env("TERM", "xterm-256color")
            .env("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1")
            .env("DISABLE_AUTOUPDATER", "1")
            .env("OPENCODE_DISABLE_MODELS_FETCH", "true")
            .env("OPENCODE_DISABLE_AUTOUPDATE", "true")
            .env("PI_SKIP_VERSION_CHECK", "1")
            .env("HERMES_DISABLE_LAZY_INSTALLS", "1")
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .env("HTTP_PROXY", "http://127.0.0.1:1")
            .env("HTTPS_PROXY", "http://127.0.0.1:1")
            .env("NO_PROXY", "localhost,127.0.0.1")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        for name in [
            "CLAUDE_CONFIG_DIR",
            "CODEX_HOME",
            "HERMES_HOME",
            "XDG_CONFIG_HOME",
            "XDG_STATE_HOME",
            "XDG_CACHE_HOME",
            "XDG_DATA_HOME",
            "QWEN_CODE_SYSTEM_SETTINGS_PATH",
            "PI_CODING_AGENT_DIR",
            "AGY_HOME",
            "OPENCODE_CONFIG_DIR",
            "APPDATA",
            "LOCALAPPDATA",
        ] {
            c.env(name, self.path().join(name));
        }
        if self.provider == Tier1Agent::Hermes {
            c.arg("--ignore-user-config");
        }
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            c.process_group(0);
        }
        c
    }
    pub fn local(&self, exe: &Path, stand: &Stand, scenario: &str) -> io::Result<Run<'_>> {
        let mut cmd = self.configure(
            exe,
            &format!("http://{}", stand.address),
            &format!("stand-{scenario}"),
            &format!("[[stand:{scenario}]] Reply briefly."),
        )?;
        cmd.env(self.key(), stand.token());
        self.spawn(cmd)
    }
    pub(crate) fn key(&self) -> &'static str {
        if self.provider == Tier1Agent::Claude {
            "ANTHROPIC_AUTH_TOKEN"
        } else {
            "OPENAI_API_KEY"
        }
    }
    /// Only the owner-selected launcher defines the destination. Never execute it.
    pub fn live(&self, exe: &Path, real_home: &Path, prompt: &str) -> io::Result<Run<'_>> {
        let url = origin(real_home)?;
        let mut cmd = self.configure(exe, &url, "gpt-6-luna", prompt)?;
        cmd.env("NO_PROXY", &url[8..]);
        let credential = fs::read_to_string(real_home.join(".vibe/codex.api.token"))?;
        if credential.trim().is_empty() {
            return Err(io::Error::other("empty credential"));
        }
        cmd.env(self.key(), credential.trim());
        self.spawn(cmd)
    }
    pub(crate) fn configure(
        &self,
        exe: &Path,
        url: &str,
        model: &str,
        prompt: &str,
    ) -> io::Result<Command> {
        use Tier1Agent::*;
        let mut c = self.command(exe);
        let api = format!("{url}/v1");
        c.env("OPENAI_BASE_URL", &api)
            .env("OPENAI_MODEL", model)
            .env("OPENAI_REASONING_EFFORT", "low");
        match self.provider {
            Claude => {
                c.env("ANTHROPIC_BASE_URL", url)
                    .env("ANTHROPIC_MODEL", model)
                    .env("ANTHROPIC_SMALL_FAST_MODEL", model)
                    .env("ANTHROPIC_DEFAULT_HAIKU_MODEL", model)
                    .env("CLAUDE_CODE_EFFORT_LEVEL", "low")
                    .args(["-p", prompt, "--output-format", "json"]);
            }
            Codex => {
                c.args(["-c","model_provider=\"stand\"","-c",&format!("model_providers.stand={{name=\"Stand\",base_url=\"{api}\",wire_api=\"responses\",env_key=\"OPENAI_API_KEY\"}}"),"-c","model_reasoning_effort=\"low\"","exec","--ephemeral","--skip-git-repo-check","--json","-m",model,prompt]);
            }
            OpenCode => {
                c.env("OPENCODE_CONFIG_CONTENT",json!({"enabled_providers":["stand"],"provider":{"stand":{"npm":"@ai-sdk/openai-compatible","name":"stand","env":["OPENAI_API_KEY"],"options":{"baseURL":api},"models":{(model):{"name":model,"options":{"reasoningEffort":"low"}}}}}}).to_string()).args(["run","--format","json","-m",&format!("stand/{model}"),prompt]);
            }
            Qwen => {
                c.args([
                    "--auth-type",
                    "openai",
                    "--openai-base-url",
                    &api,
                    "--model",
                    model,
                    "--approval-mode",
                    "default",
                    "--output-format",
                    "stream-json",
                    "-p",
                    prompt,
                ]);
            }
            Hermes => {
                c.args([
                    "chat",
                    "--ignore-user-config",
                    "--provider",
                    "custom",
                    "--base-url",
                    &api,
                    "-m",
                    model,
                    "--reasoning",
                    "low",
                    "--oneshot",
                    "-q",
                    prompt,
                ]);
            }
            Pi => {
                fs::write(self.path().join("PI_CODING_AGENT_DIR/models.json"),json!({"providers":{"stand":{"baseUrl":api,"api":"openai-completions","apiKey":"$OPENAI_API_KEY","models":[{"id":model,"name":model,"reasoning":true}]}}}).to_string())?;
                c.args([
                    "--provider",
                    "stand",
                    "--model",
                    model,
                    "--thinking",
                    "low",
                    "--no-session",
                    "--mode",
                    "json",
                    "-p",
                    prompt,
                ]);
            }
            Agy => {
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "native login only",
                ));
            }
        }
        Ok(c)
    }
    pub(crate) fn spawn(&self, mut c: Command) -> io::Result<Run<'_>> {
        Ok(Run {
            child: c.spawn()?,
            _sandbox: self,
        })
    }
}
pub struct Run<'a> {
    pub child: Child,
    _sandbox: &'a Sandbox,
}
impl Drop for Run<'_> {
    fn drop(&mut self) {
        #[cfg(unix)]
        {
            use nix::{
                sys::signal::{Signal, killpg},
                unistd::Pid,
            };
            let group = Pid::from_raw(self.child.id() as i32);
            if killpg(group, Signal::SIGTERM).is_ok() {
                std::thread::sleep(std::time::Duration::from_millis(100));
                let _ = killpg(group, Signal::SIGKILL);
            }
        }
        #[cfg(windows)]
        {
            let _ = Command::new("taskkill")
                .args(["/PID", &self.child.id().to_string(), "/T", "/F"])
                .status();
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
        #[cfg(target_os = "linux")]
        stop_detached(self._sandbox.path());
    }
}
#[derive(Debug, PartialEq, Eq)]
pub struct Stamp {
    pub modified: SystemTime,
    pub digest: [u8; 32],
}
pub type Snapshot = BTreeMap<PathBuf, Stamp>;

// A gateway may start a new session. Match only descendants carrying both
// private run paths, rechecking ownership before escalation.
#[cfg(target_os = "linux")]
fn stop_detached(home: &Path) {
    use nix::{
        sys::signal::{Signal, kill},
        unistd::Pid,
    };
    let wanted = [
        format!("HOME={}", home.display()),
        format!("HERMES_HOME={}", home.join("HERMES_HOME").display()),
    ];
    let Ok(entries) = fs::read_dir("/proc") else {
        return;
    };
    let mut jobs = vec![];
    for e in entries.flatten() {
        let Ok(pid) = e.file_name().to_string_lossy().parse::<i32>() else {
            continue;
        };
        let env = e.path().join("environ");
        let matches = || {
            fs::read(&env).is_ok_and(|data| {
                wanted
                    .iter()
                    .all(|w| data.split(|b| *b == 0).any(|s| s == w.as_bytes()))
            })
        };
        if matches() && kill(Pid::from_raw(pid), Signal::SIGTERM).is_ok() {
            jobs.push((pid, env))
        }
    }
    for _ in 0..30 {
        if jobs.iter().all(|(_, p)| !p.exists()) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(100))
    }
    for (pid, p) in jobs {
        if fs::read(p).is_ok_and(|data| {
            wanted
                .iter()
                .all(|w| data.split(|b| *b == 0).any(|s| s == w.as_bytes()))
        }) {
            let _ = kill(Pid::from_raw(pid), Signal::SIGKILL);
        }
    }
}
pub fn snapshot(home: &Path) -> io::Result<Snapshot> {
    fn walk(root: &Path, p: &Path, out: &mut Snapshot) -> io::Result<()> {
        let meta = fs::symlink_metadata(p)?;
        let mut h = Sha256::new();
        if meta.is_symlink() {
            h.update(b"link");
            h.update(fs::read_link(p)?.as_os_str().as_encoded_bytes())
        } else if meta.is_dir() {
            h.update(b"dir");
            for child in fs::read_dir(p)? {
                walk(root, &child?.path(), out)?
            }
        } else if meta.is_file() {
            io::copy(&mut fs::File::open(p)?, &mut h)?;
        }
        out.insert(
            p.strip_prefix(root).unwrap().to_owned(),
            Stamp {
                modified: meta.modified()?,
                digest: h.finalize().into(),
            },
        );
        Ok(())
    }
    let mut out = Snapshot::new();
    for name in crate::coexistence::HOMES {
        let p = home.join(name);
        match fs::symlink_metadata(&p) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
            Ok(_) => walk(home, &p, &mut out)?,
        }
    }
    Ok(out)
}

pub(crate) fn origin(real_home: &Path) -> io::Result<String> {
    let script = fs::read_to_string(real_home.join("opt/bin/claude-codex.sh"))?;
    let re = regex::Regex::new(
        r#"(?m)^export ANTHROPIC_BASE_URL=['"](https://[a-zA-Z0-9.:-]+)['"]\s*$"#,
    )
    .unwrap();
    let captures = re
        .captures(&script)
        .ok_or_else(|| io::Error::other("missing proxy origin"))?;
    Ok(captures[1].into())
}
