#![deny(unsafe_code)]
use super::{LaunchError, LaunchSpec};
use crate::sessions::history::agents_at;
use std::path::Path;

#[derive(Default, Debug, PartialEq)]
pub struct TerminalPlan {
    pub scope: Vec<String>,
    pub job_process_limit: Option<u32>,
    pub conpty_library: Option<String>,
}
fn bytes(raw: &str) -> Option<u64> {
    let shift = match raw.as_bytes().last()? {
        b'K' => 10,
        b'M' => 20,
        b'G' => 30,
        b'T' => 40,
        _ => 0,
    };
    raw[..raw.len() - usize::from(shift != 0)]
        .parse::<u64>()
        .ok()?
        .checked_mul(1 << shift)
}
impl TerminalPlan {
    pub fn read(path: &Path, os: &str) -> Result<Self, LaunchError> {
        let mut plan = Self::default();
        let Some(a) = agents_at(path) else {
            return Ok(plan);
        };
        let cli = |k: &str| a.get("cli")?.get(k);
        if matches!(os, "linux" | "windows")
            && let Some(n) = cli("terminal_max_processes")
        {
            let n = n
                .as_integer()
                .and_then(|n| u32::try_from(n).ok())
                .filter(|n| *n == 0 || *n >= 64)
                .ok_or(LaunchError::Invalid)?;
            if n != 0 && os == "linux" {
                plan.scope.push(format!("--property=TasksMax={n}"))
            } else if n != 0 {
                plan.job_process_limit = Some(n)
            }
        }
        if os == "linux"
            && let Some(v) = cli("terminal_memory_limits")
        {
            let v = v.as_str().ok_or(LaunchError::Invalid)?;
            let (ram, swap) = v.split_once(':').unwrap_or((v, "0"));
            let ram = bytes(ram)
                .filter(|n| *n >= 256 << 20)
                .ok_or(LaunchError::Invalid)?;
            let swap = bytes(swap).ok_or(LaunchError::Invalid)?;
            plan.scope.extend([
                format!("--property=MemoryMax={ram}"),
                format!("--property=MemorySwapMax={swap}"),
            ]);
        }
        if os == "windows"
            && let Some(v) = a
                .get("terminal")
                .and_then(|t| t.get("windows_conpty_library"))
        {
            let path = v.as_str().ok_or(LaunchError::Invalid)?;
            if !matches!(
                path.as_bytes(),
                [b'a'..=b'z' | b'A'..=b'Z', b':', b'\\' | b'/', ..]
            ) || path.contains('\0')
                || !path.to_ascii_lowercase().ends_with(".dll")
                || path.split(['/', '\\']).any(|s| s == "..")
            {
                return Err(LaunchError::Invalid);
            }
            plan.conpty_library = Some(path.into());
        }
        Ok(plan)
    }
    pub fn apply(self, s: &mut LaunchSpec) {
        self.apply_with(s, scope_runner);
    }
    pub(super) fn apply_with(
        self,
        s: &mut LaunchSpec,
        probe: impl FnOnce(bool, bool) -> Option<&'static str>,
    ) {
        if !self.scope.is_empty()
            && let Some(runner) = probe(
                self.scope
                    .iter()
                    .any(|a| a.starts_with("--property=TasksMax=")),
                self.scope
                    .iter()
                    .any(|a| a.starts_with("--property=MemoryMax=")),
            )
        {
            let original = std::mem::replace(&mut s.program, runner.into());
            s.args.splice(
                0..0,
                SCOPE_ARGS
                    .map(String::from)
                    .into_iter()
                    .chain(self.scope)
                    .chain(["--".into(), original]),
            );
        }
        if let Some(path) = self.conpty_library {
            s.env.insert("VIBE_WINDOWS_CONPTY_LIBRARY".into(), path);
        }
        if let Some(n) = self.job_process_limit {
            s.env
                .insert("VIBE_TERMINAL_MAX_PROCESSES".into(), n.to_string());
        }
    }
}

impl TerminalPlan {
    pub(crate) fn host() -> std::io::Result<Self> {
        let Some(dir) = crate::sessions::history::host_dir() else {
            return Ok(Self::default());
        };
        Self::read(&dir.join("settings.toml"), std::env::consts::OS)
            .map_err(|_| std::io::ErrorKind::InvalidData.into())
    }
}

const SCOPE_ARGS: [&str; 4] = ["--user", "--scope", "--quiet", "--expand-environment=no"];

// Probe once on first use per controller combination. A successful D-Bus
// request alone does not establish that the kernel delegated these limits.
fn scope_runner(tasks: bool, memory: bool) -> Option<&'static str> {
    use std::{
        process::{Command, Stdio},
        sync::OnceLock,
        time::{Duration, Instant},
    };
    static CACHE: [OnceLock<Option<String>>; 4] = [const { OnceLock::new() }; 4];
    CACHE[tasks as usize + 2 * memory as usize].get_or_init(|| {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let runner = ["/usr/bin", "/bin"].map(std::path::PathBuf::from).into_iter()
            .chain(std::env::split_paths(&path).filter(|p| p.is_absolute()))
            .map(|dir| dir.join("systemd-run"))
            .find(|p| p.is_file())?.into_os_string().into_string().ok()?;
        let mut cmd = Command::new(&runner);
        cmd.args(SCOPE_ARGS);
        if tasks { cmd.arg("--property=TasksMax=83"); }
        if memory { cmd.args(["--property=MemoryMax=536870912", "--property=MemorySwapMax=0"]); }
        // Static script; no launch arguments or user-provided text are interpolated.
        let mut child = cmd.args(["--", "/bin/sh", "-c", r#"
            read -r line < /proc/self/cgroup || exit 1
            case "$line" in 0::/*) ;; *) exit 1;; esac
            cd "/sys/fs/cgroup${line#0::}" || exit 1
            check() { read -r actual < "$1" && [ "$actual" = "$2" ]; }
            if [ "$1" = true ]; then check pids.max 83 || exit 1; fi
            if [ "$2" = true ]; then check memory.max 536870912 && check memory.swap.max 0 || exit 1; fi
        "#, "probe", &tasks.to_string(), &memory.to_string()])
            .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok()?;
        let start = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(status)) => return status.success().then_some(runner),
                Ok(None) if start.elapsed() < Duration::from_secs(2) => std::thread::sleep(Duration::from_millis(10)),
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
            }
        }
    }).as_deref()
}
