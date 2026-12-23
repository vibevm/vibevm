#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A07-catalog-and-launch#preflight"
);
use crate::launch_seam::*;
use std::{
    io::Read,
    path::Path,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
pub(super) fn token() -> String {
    let mut b = [0; 32];
    getrandom::fill(&mut b).expect("OS randomness unavailable");
    b.iter().map(|x| format!("{x:02x}")).collect()
}
pub(super) struct ResultLine {
    pub ok: bool,
    pub text: String,
    pub timeout: bool,
}
pub(super) fn run(
    exec: &dyn ProcessExecutor,
    path: &Path,
    args: &[&str],
    hermes: bool,
    deadline: Instant,
    limit: usize,
) -> Option<ResultLine> {
    let dir = tempfile::tempdir().ok()?;
    let root = dir.path();
    let home = root.to_str()?;
    let mut env = std::collections::BTreeMap::new();
    for key in [
        "HOME",
        "USERPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
        "CLAUDE_CONFIG_DIR",
        "CODEX_HOME",
        "HERMES_HOME",
        "XDG_CONFIG_HOME",
        "XDG_CACHE_HOME",
        "XDG_DATA_HOME",
        "XDG_STATE_HOME",
        "TMPDIR",
        "TEMP",
        "TMP",
        "PI_CODING_AGENT_DIR",
        "OPENCODE_CONFIG_DIR",
    ] {
        let p = root.join(key);
        std::fs::create_dir(&p).ok()?;
        env.insert(key.into(), p.to_str()?.into());
    }
    for (k, v) in [
        ("GLAB_CHECK_UPDATE", "false"),
        ("GLAB_SEND_TELEMETRY", "false"),
        ("GH_PROMPT_DISABLED", "1"),
        ("GH_NO_UPDATE_NOTIFIER", "1"),
        ("GIT_TERMINAL_PROMPT", "0"),
        ("CI", "1"),
        ("PWD", home),
    ] {
        env.insert(k.into(), v.into());
    }
    env.insert(
        "QWEN_CODE_SYSTEM_SETTINGS_PATH".into(),
        format!("{home}/qwen.json"),
    );
    let mut argv = Vec::new();
    if hermes {
        argv.push("--ignore-user-config".into())
    }
    argv.extend(args.iter().map(|s| s.to_string()));
    if Instant::now() >= deadline {
        return None;
    }
    let mut child = exec
        .spawn(LaunchSpec {
            program: path.to_str()?.into(),
            args: argv,
            env,
            policy: EnvPolicy::AllowList(vec!["PATH".into(), "SystemRoot".into()]),
            cwd: root.into(),
            launch_token: token(),
            host_target: "local".into(),
            prompt: PromptChannel::None,
            stdio: StdioMode::Pipes,
        })
        .ok()?;
    drop(child.take_stdin());
    let (tx, rx) = mpsc::sync_channel(4);
    for mut stream in [child.take_stdout(), child.take_stderr()]
        .into_iter()
        .flatten()
    {
        let tx = tx.clone();
        thread::spawn(move || {
            let mut buf = [0; 2048];
            while let Ok(n) = stream.read(&mut buf) {
                if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                    break;
                }
            }
        });
    }
    drop(tx);
    let mut bytes = Vec::new();
    let mut timeout = false;
    let ok = loop {
        if Instant::now() >= deadline {
            timeout = true;
            break false;
        }
        match rx.recv_timeout(Duration::from_millis(5)) {
            Ok(chunk) => {
                bytes.extend(chunk);
                if bytes.len() > limit {
                    bytes.clear();
                    break false;
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => match child.try_wait() {
                Ok(Some(exit)) => break exit.code == Some(0),
                Err(_) => break false,
                _ => thread::sleep(Duration::from_millis(5)),
            },
            _ => (),
        }
    };
    if !ok {
        let _ = child.kill();
        let _ = child.wait();
    }
    Some(ResultLine {
        ok,
        text: String::from_utf8_lossy(&bytes).into_owned(),
        timeout,
    })
}
