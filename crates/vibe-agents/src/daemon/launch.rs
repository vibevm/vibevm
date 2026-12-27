#![deny(unsafe_code)]
use super::Session;
use crate::launch_seam::*;
use std::{collections::BTreeMap, io, path::Path};

#[cfg(unix)]
pub type PlatformPty = super::unix::Pty;
#[cfg(windows)]
pub type PlatformPty = super::windows::Pty;

const SCRUBBED_ENV: [&str; 9] = [
    "VIBE_TERMINAL_HOST_BIN",
    "VIBE_APP_RESOURCES_PATH",
    "NO_COLOR",
    "APPIMAGE",
    "APPDIR",
    "ARGV0",
    "OWD",
    "APPIMAGE_LIBRARY_PATH",
    "__COMPAT_LAYER",
];

pub(crate) fn planned_environment(
    custom: &BTreeMap<String, String>,
    launch_token: &str,
) -> Result<BTreeMap<String, String>, LaunchError> {
    if launch_token.is_empty()
        || launch_token.contains('\0')
        || custom
            .iter()
            .any(|(k, v)| k.is_empty() || k.contains(['=', '\0']) || v.contains('\0'))
    {
        return Err(LaunchError::Invalid);
    }
    let mut env = BTreeMap::from([
        ("TERM".into(), "xterm-256color".into()),
        ("COLORTERM".into(), "truecolor".into()),
    ]);
    for (k, v) in custom {
        if !SCRUBBED_ENV.iter().any(|s| k.eq_ignore_ascii_case(s))
            && !k.eq_ignore_ascii_case("VIBE_AGENT_PANE")
            && !k.eq_ignore_ascii_case("VIBE_AGENT_LAUNCH_TOKEN")
            && !k.eq_ignore_ascii_case("VIBE_AGENT_LAUNCH")
        {
            env.insert(k.clone(), v.clone());
        }
    }
    env.insert("TERM_PROGRAM".into(), "vibe".into());
    env.insert(
        "TERM_PROGRAM_VERSION".into(),
        env!("CARGO_PKG_VERSION").into(),
    );
    env.insert("FORCE_HYPERLINK".into(), "1".into());
    env.insert("VIBE_AGENT_LAUNCH_TOKEN".into(), launch_token.into());
    env.insert("VIBE_AGENT_LAUNCH".into(), launch_token.into());
    if let Some(key) = custom.get("VIBE_PANE_KEY").filter(|k| !k.is_empty()) {
        env.insert("VIBE_AGENT_PANE".into(), key.clone());
    }
    Ok(env)
}

pub fn encode_windows_utf16_env_block(
    base: &[(String, String)],
    custom: &BTreeMap<String, String>,
) -> io::Result<Vec<u16>> {
    if custom
        .iter()
        .any(|(k, v)| k.is_empty() || k.contains(['=', '\0']) || v.contains('\0'))
    {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let scrubbed = |name: &str| {
        name.to_ascii_uppercase().starts_with("VIBE_")
            || SCRUBBED_ENV.iter().any(|s| name.eq_ignore_ascii_case(s))
    };
    let mut entries: Vec<(String, String)> = base
        .iter()
        .filter(|(k, v)| {
            !k.is_empty()
                && !k.contains(['=', '\0'])
                && !v.contains('\0')
                && !scrubbed(k)
                && !custom.keys().any(|name| k.eq_ignore_ascii_case(name))
        })
        .cloned()
        .chain(custom.iter().map(|(k, v)| (k.clone(), v.clone())))
        .collect();
    entries.sort_by_cached_key(|(k, _)| k.to_uppercase().encode_utf16().collect::<Vec<u16>>());
    let mut block = Vec::new();
    for (k, v) in entries {
        block.extend(k.encode_utf16());
        block.push(u16::from(b'='));
        block.extend(v.encode_utf16());
        block.push(0);
    }
    if block.is_empty() {
        block.push(0);
    }
    block.push(0);
    Ok(block)
}

#[cfg(any(windows, test))]
pub(crate) fn quote_windows_arg(arg: &str) -> io::Result<String> {
    if arg.contains('\0') {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    if !arg.is_empty() && !arg.chars().any(|c| c.is_whitespace() || c == '"') {
        return Ok(arg.to_owned());
    }
    let mut out = String::from("\"");
    let mut slashes = 0usize;
    for ch in arg.chars() {
        if ch == '\\' {
            slashes += 1;
        } else if ch == '"' {
            for _ in 0..(slashes * 2 + 1) {
                out.push('\\');
            }
            out.push('"');
            slashes = 0;
        } else {
            for _ in 0..slashes {
                out.push('\\');
            }
            slashes = 0;
            out.push(ch);
        }
    }
    for _ in 0..(slashes * 2) {
        out.push('\\');
    }
    out.push('"');
    Ok(out)
}

#[cfg(any(windows, test))]
pub(crate) fn quote_windows_command_line(exe: &Path, args: &[String]) -> io::Result<String> {
    let exe_str = exe.to_str().ok_or(io::ErrorKind::InvalidInput)?;
    let mut parts = Vec::with_capacity(args.len() + 1);
    parts.push(quote_windows_arg(exe_str)?);
    for arg in args {
        parts.push(quote_windows_arg(arg)?);
    }
    Ok(parts.join(" "))
}

/// PTY variant of the local launch seam. The host owns the output drain.
pub struct TerminalExecutor {
    pub scrollback: usize,
}
#[cfg(any(windows, test))]
fn policy_environment(
    policy: EnvPolicy,
    custom: BTreeMap<String, String>,
    mut lookup: impl FnMut(&str) -> Option<String>,
) -> BTreeMap<String, String> {
    let mut env = BTreeMap::new();
    if let EnvPolicy::AllowList(keys) = policy {
        for key in keys {
            if !key.to_ascii_uppercase().starts_with("VIBE_")
                && !SCRUBBED_ENV.iter().any(|s| key.eq_ignore_ascii_case(s))
                && !custom
                    .keys()
                    .chain(env.keys())
                    .any(|s| key.eq_ignore_ascii_case(s))
                && let Some(value) = lookup(&key)
            {
                env.insert(key, value);
            }
        }
    }
    env.extend(custom);
    env
}
impl TerminalExecutor {
    pub fn open(&self, s: LaunchSpec) -> Result<PlatformPty, LaunchError> {
        let StdioMode::Pty { rows, cols, .. } = s.stdio else {
            return Err(LaunchError::Unsupported);
        };
        if s.host_target.0 != "local" || matches!(s.prompt, PromptChannel::Stdin(_)) {
            return Err(LaunchError::Unsupported);
        }
        let exe = Path::new(&s.program);
        if !exe.is_absolute() {
            return Err(LaunchError::Invalid);
        }
        let env = planned_environment(&s.env, &s.launch_token)?;
        let mut args = s.args;
        if let PromptChannel::Argument { flag, text } = s.prompt {
            args.extend(flag);
            args.push(text);
        }
        #[cfg(unix)]
        {
            let allow = if let EnvPolicy::AllowList(keys) = s.policy {
                Some(keys)
            } else {
                None
            };
            let mut cmd = super::spawn::PtyCommandSpec {
                program: s.program,
                args,
                env,
                allow,
                cwd: s.cwd,
            }
            .command();
            for key in SCRUBBED_ENV {
                cmd.env_remove(key);
            }
            Ok(PlatformPty::configured(
                cmd,
                cols,
                rows,
                self.scrollback,
                None,
                crate::osc7501::terminal_config(),
            )?)
        }
        #[cfg(windows)]
        {
            let env = policy_environment(s.policy, env, |key| std::env::var(key).ok());
            let line = quote_windows_command_line(exe, &args)?;
            Ok(PlatformPty::configured_environment(
                exe,
                &line,
                cols,
                rows,
                self.scrollback,
                Some(&s.cwd),
                crate::osc7501::terminal_config(),
                Some(&env),
                false,
            )?)
        }
    }
}
struct Handle {
    pty: PlatformPty,
    token: String,
}
impl ProcessExecutor for TerminalExecutor {
    fn spawn(&self, s: LaunchSpec) -> Result<Box<dyn ProcessHandle>, LaunchError> {
        let token = s.launch_token.clone();
        Ok(Box::new(Handle {
            pty: self.open(s)?,
            token,
        }))
    }
}
#[cfg(unix)]
fn exit(s: std::process::ExitStatus) -> ProcessExit {
    use std::os::unix::process::ExitStatusExt;
    ProcessExit {
        code: s.code(),
        signal: s.signal(),
    }
}
#[cfg(windows)]
fn exit(code: u32) -> ProcessExit {
    ProcessExit {
        code: Some(code as i32),
        signal: None,
    }
}
impl ProcessHandle for Handle {
    fn pid(&self) -> Option<u32> {
        Some(self.pty.pid())
    }
    fn launch_token(&self) -> &str {
        &self.token
    }
    fn try_wait(&mut self) -> io::Result<Option<ProcessExit>> {
        if self.pty.exited()? {
            self.wait().map(Some)
        } else {
            Ok(None)
        }
    }
    fn wait(&mut self) -> io::Result<ProcessExit> {
        self.pty.wait().map(exit)
    }
    fn terminate(&mut self) -> io::Result<()> {
        self.pty.stop().map(|_| ())
    }
    fn kill(&mut self) -> io::Result<()> {
        self.terminate()
    }
    fn take_stdin(&mut self) -> Option<Input> {
        None
    }
    fn take_stdout(&mut self) -> Option<Output> {
        None
    }
    fn take_stderr(&mut self) -> Option<Output> {
        None
    }
    fn resize(&mut self, rows: u16, cols: u16) -> Result<(), LaunchError> {
        Ok(self.pty.resize(cols, rows)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_policy_keeps_launch_identity_and_only_allowed_inheritance() {
        let custom = BTreeMap::from([("vibe_agent_launch_token".into(), "stale".into())]);
        let env = planned_environment(&custom, "fresh-token").unwrap();
        assert!(!env.contains_key("vibe_agent_launch_token"));
        let clear = policy_environment(EnvPolicy::Clear, env.clone(), |_| {
            panic!("clear policy inherited")
        });
        assert_eq!(clear["VIBE_AGENT_LAUNCH_TOKEN"], "fresh-token");
        assert!(!clear.contains_key("HOME"));
        let allowed = policy_environment(
            EnvPolicy::AllowList(vec![
                "HOME".into(),
                "VIBE_AGENT_LAUNCH_TOKEN".into(),
                "NO_COLOR".into(),
            ]),
            env,
            |_| Some("ambient".into()),
        );
        assert_eq!(allowed["HOME"], "ambient");
        assert_eq!(allowed["VIBE_AGENT_LAUNCH_TOKEN"], "fresh-token");
        assert!(!allowed.contains_key("NO_COLOR"));
    }

    #[test]
    fn terminal_executor_rejects_empty_token_before_spawning() {
        let spec = LaunchSpec {
            program: if cfg!(windows) {
                "C:\\missing.exe"
            } else {
                "/missing"
            }
            .into(),
            args: vec![],
            env: BTreeMap::new(),
            policy: EnvPolicy::Clear,
            cwd: std::env::temp_dir(),
            launch_token: String::new(),
            host_target: "local".into(),
            prompt: PromptChannel::None,
            stdio: StdioMode::Pty {
                rows: 24,
                cols: 80,
                encoding: "utf-8".into(),
            },
        };
        assert!(matches!(
            TerminalExecutor { scrollback: 100 }.open(spec),
            Err(LaunchError::Invalid)
        ));
    }

    fn decode_env_block(block: &[u16]) -> Vec<String> {
        assert!(block.len() >= 2 && block.ends_with(&[0, 0]));
        if block == [0, 0] {
            return Vec::new();
        }
        block[..block.len() - 1]
            .split(|u| *u == 0)
            .filter(|s| !s.is_empty())
            .map(|s| String::from_utf16(s).unwrap())
            .collect()
    }

    #[test]
    fn planned_environment_injects_tokens_hooks_and_scrubs_host_vars() {
        let custom = BTreeMap::from([
            ("VIBE_PANE_KEY".into(), "local:pane-1".into()),
            ("VIBE_LAUNCH_TOKEN".into(), "tok-123".into()),
            ("VIBE_HOOK_PROVIDER".into(), "claude".into()),
            ("VIBE_AGENT_HOOK_PORT".into(), "45123".into()),
            ("VIBE_AGENT_HOOK_TOKEN".into(), "secret".into()),
            ("VIBE_MUX_PANE".into(), "local:pane-1".into()),
            ("NO_COLOR".into(), "1".into()),
            ("VIBE_AGENT_PANE".into(), "stale".into()),
        ]);
        let env = planned_environment(&custom, "tok-123").unwrap();
        assert_eq!(env["VIBE_AGENT_LAUNCH_TOKEN"], "tok-123");
        assert_eq!(env["VIBE_AGENT_LAUNCH"], "tok-123");
        assert_eq!(env["VIBE_LAUNCH_TOKEN"], "tok-123");
        assert_eq!(env["VIBE_PANE_KEY"], "local:pane-1");
        assert_eq!(env["VIBE_AGENT_PANE"], "local:pane-1");
        assert_eq!(env["VIBE_AGENT_HOOK_PORT"], "45123");
        assert_eq!(env["VIBE_AGENT_HOOK_TOKEN"], "secret");
        assert_eq!(env["VIBE_MUX_PANE"], "local:pane-1");
        assert!(!env.contains_key("NO_COLOR"));

        let shell_env = planned_environment(&BTreeMap::new(), "shell-tok").unwrap();
        assert_eq!(shell_env["VIBE_AGENT_LAUNCH_TOKEN"], "shell-tok");
        assert!(!shell_env.contains_key("VIBE_AGENT_PANE"));
    }

    #[test]
    fn windows_utf16_env_block_sorts_overrides_and_double_terminates() {
        assert_eq!(
            encode_windows_utf16_env_block(&[], &BTreeMap::new()).unwrap(),
            vec![0, 0]
        );
        let base = vec![
            ("SystemRoot".into(), r"C:\Windows".into()),
            ("Path".into(), r"C:\Old".into()),
            ("VIBE_AGENT_LAUNCH_TOKEN".into(), "leaked-owner".into()),
            ("NO_COLOR".into(), "1".into()),
            ("APPDATA".into(), r"C:\Users\Тест\AppData\Roaming".into()),
        ];
        let custom = planned_environment(
            &BTreeMap::from([
                ("PATH".into(), r"C:\Tools;C:\Windows\System32".into()),
                ("VIBE_PANE_KEY".into(), "local:win".into()),
                ("VIBE_LAUNCH_TOKEN".into(), "fresh-tok".into()),
                ("VIBE_AGENT_HOOK_PORT".into(), "9100".into()),
            ]),
            "fresh-tok",
        )
        .unwrap();
        let block = encode_windows_utf16_env_block(&base, &custom).unwrap();
        let rows = decode_env_block(&block);
        let keys: Vec<String> = rows
            .iter()
            .map(|r| r.split_once('=').unwrap().0.to_uppercase())
            .collect();
        let mut sorted = keys.clone();
        sorted.sort_by_cached_key(|k| k.encode_utf16().collect::<Vec<u16>>());
        assert_eq!(
            keys, sorted,
            "UTF-16 block keys must be sorted case-insensitively"
        );
        assert!(rows.contains(&r"APPDATA=C:\Users\Тест\AppData\Roaming".to_owned()));
        assert!(rows.contains(&r"PATH=C:\Tools;C:\Windows\System32".to_owned()));
        assert!(!rows.iter().any(|r| r.starts_with("Path=")));
        assert!(!rows.iter().any(|r| r.starts_with("NO_COLOR=")));
        assert!(rows.contains(&"VIBE_AGENT_LAUNCH_TOKEN=fresh-tok".to_owned()));
        assert!(rows.contains(&"VIBE_AGENT_LAUNCH=fresh-tok".to_owned()));
        assert!(rows.contains(&"VIBE_LAUNCH_TOKEN=fresh-tok".to_owned()));
        assert!(rows.contains(&"VIBE_PANE_KEY=local:win".to_owned()));
        assert!(rows.contains(&"VIBE_AGENT_PANE=local:win".to_owned()));
        assert!(rows.contains(&"VIBE_AGENT_HOOK_PORT=9100".to_owned()));
    }

    #[test]
    fn windows_command_line_quoting_preserves_json_hook_settings() {
        let line = quote_windows_command_line(
            Path::new(r"C:\Program Files\Claude\claude.exe"),
            &[
                "--settings".into(),
                r#"{"hooks":{"Stop":[{"command":"vibe agents hook-emit claude"}]}}"#.into(),
                r"C:\work dir\trailing\".into(),
            ],
        )
        .unwrap();
        assert_eq!(
            line,
            r#""C:\Program Files\Claude\claude.exe" --settings "{\"hooks\":{\"Stop\":[{\"command\":\"vibe agents hook-emit claude\"}]}}" "C:\work dir\trailing\\""#
        );
        assert!(quote_windows_arg("bad\0arg").is_err());
    }
}
