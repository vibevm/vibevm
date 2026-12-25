#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A04-hooks#native");
use super::{server::Endpoint, *};
use std::{
    collections::BTreeMap,
    io::Read,
    net::{Ipv4Addr, TcpStream},
    sync::mpsc,
    time::{Duration, Instant},
};
pub type Environment = BTreeMap<String, String>;
pub fn guard(path: &str, p: Tier1Agent) -> Option<String> {
    if path.is_empty()
        || path.starts_with(['\\', '/'])
        || path.contains(['"', '<', '>', '|'])
        || path.chars().any(char::is_control)
        || path.contains(' ') && path.contains('%')
    {
        return None;
    }
    let mut cmd = String::new();
    if path.contains(' ') {
        cmd = format!("\"{path}\"")
    } else {
        for c in path.chars() {
            if "()&^,;=".contains(c) {
                cmd.push('^')
            }
            cmd.push(c);
            if c == '%' {
                cmd.push('^')
            }
        }
    }
    Some(format!(
        "{cmd} agents hook-emit {} || (echo {{}}& exit 0)",
        p.slug()
    ))
}
pub struct Ancestor {
    pub pid: u32,
    pub created: u64,
    pub image: String,
    pub args: Vec<String>,
}
/// Nearest parent first. Supply only limited-information queries for the parent chain.
pub fn identity(
    provider: Tier1Agent,
    mut child: u64,
    chain: impl IntoIterator<Item = Ancestor>,
) -> Option<Identity> {
    for a in chain.into_iter().take(5) {
        if a.created > child || a.pid == 0 {
            return None;
        }
        child = a.created;
        let image = a.image.rsplit(['\\', '/']).next()?.to_ascii_lowercase();
        match image.as_str() {
            "cmd.exe" | "bash.exe" | "sh.exe" | "dash.exe" | "zsh.exe" | "pwsh.exe"
            | "powershell.exe" => continue,
            "claude.exe" if provider == Tier1Agent::Claude => (),
            "agy.exe" if provider == Tier1Agent::Agy => (),
            "node.exe" | "bun.exe"
                if provider == Tier1Agent::Claude
                    && a.args.first().is_some_and(|s| {
                        !s.starts_with('-')
                            && s.replace('\\', "/")
                                .ends_with("/@anthropic-ai/claude-code/cli.js")
                    }) =>
            {
                ()
            }
            _ => return None,
        }
        return Some(Identity {
            pid: a.pid,
            platform: "win32".into(),
            start_time: a.created.to_string(),
        });
    }
    None
}
fn read_value(mut stdin: impl Read + Send + 'static) -> Option<serde_json::Value> {
    let (tx, rx) = mpsc::sync_channel(1);
    std::thread::Builder::new()
        .spawn(move || {
            loop {
                let mut buf = [0; 8192];
                let Ok(n) = stdin.read(&mut buf) else { return };
                if tx.send(buf[..n].to_vec()).is_err() || n == 0 {
                    return;
                }
            }
        })
        .ok()?;
    let start = Instant::now();
    let mut buf = vec![];
    let (mut depth, mut quoted, mut escape) = (0usize, false, false);
    loop {
        let timeout = Duration::from_secs(if buf.is_empty() { 2 } else { 1 })
            .min(Duration::from_secs(3).checked_sub(start.elapsed())?);
        let chunk = rx.recv_timeout(timeout).ok()?;
        if chunk.is_empty() {
            return wire::json(&buf);
        }
        if buf.len() + chunk.len() > LIMIT {
            return None;
        }
        for b in chunk {
            buf.push(b);
            if escape {
                escape = false;
                continue;
            }
            if quoted && b == b'\\' {
                escape = true;
                continue;
            }
            if b == b'"' {
                quoted = !quoted;
                continue;
            }
            if quoted {
                continue;
            }
            match b {
                b'{' | b'[' => depth += 1,
                b'}' | b']' => {
                    depth = depth.checked_sub(1)?;
                    if depth == 0 {
                        return wire::json(&buf);
                    }
                }
                _ => (),
            }
        }
    }
}
#[cfg(any(windows, test))]
pub(super) fn form_body(e: &Envelope, env: &Environment) -> Option<Vec<u8>> {
    const HEX: &[u8] = b"0123456789ABCDEF";
    let mut bytes = Vec::new();
    let mut add = |key: &str, value: &str| -> Option<()> {
        if !bytes.is_empty() {
            bytes.push(b'&')
        }
        bytes.extend(key.bytes());
        bytes.push(b'=');
        for b in value.bytes() {
            match b {
                b' ' => bytes.push(b'+'),
                b'*' | b'-' | b'_' | b'.' | b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' => {
                    bytes.push(b)
                }
                _ => bytes.extend([b'%', HEX[usize::from(b / 16)], HEX[usize::from(b % 16)]]),
            }
            if bytes.len() > LIMIT {
                return None;
            }
        }
        Some(())
    };
    add("slot_key", &e.pane_key)?;
    add("tabId", &e.tab_id)?;
    add("run_token", &e.launch_token)?;
    for (field, key) in [
        ("worktreeId", "VIBE_WORKTREE_ID"),
        ("env", "VIBE_ENV"),
        ("version", "VIBE_VERSION"),
        ("hook_event_name", "VIBE_HOOK_EVENT"),
    ] {
        if let Some(value) = env.get(key) {
            add(field, value)?
        }
    }
    add("payload", &e.payload.to_string())?;
    if let Some(process) = &e.agent_process {
        add("process_info", &serde_json::to_string(process).ok()?)?
    }
    Some(bytes)
}
fn post(port: u16, token: &str, body: &[u8], e: &Envelope) -> io::Result<()> {
    let mut s = TcpStream::connect_timeout(
        &(Ipv4Addr::LOCALHOST, port).into(),
        Duration::from_millis(500),
    )?;
    let end = Instant::now() + Duration::from_millis(1500);
    let (route, content) = if e.notify {
        (String::from("v1/notify"), "application/json")
    } else if cfg!(windows) {
        (
            format!("hook/{}", e.provider.slug()),
            "application/x-www-form-urlencoded",
        )
    } else {
        (String::from("v1/hook"), "application/json")
    };
    let header = format!(
        "POST /{route} HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Vibe-Agents-Token: {token}\r\nContent-Type: {content}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    for mut part in [header.as_bytes(), body] {
        while !part.is_empty() {
            s.set_write_timeout(Some(end.saturating_duration_since(Instant::now())))?;
            let n = s.write(part)?;
            if n == 0 {
                return Err(invalid());
            }
            part = &part[n..];
        }
    }
    let mut response = vec![];
    while response.len() < 4096 {
        let mut b = [0; 512];
        s.set_read_timeout(Some(end.saturating_duration_since(Instant::now())))?;
        let n = s.read(&mut b)?;
        if n == 0 {
            break;
        }
        response.extend_from_slice(&b[..n])
    }
    if response.starts_with(b"HTTP/1.1 204 ") {
        Ok(())
    } else {
        Err(invalid())
    }
}
fn emit(
    stdin: impl Read + Send + 'static,
    env: &Environment,
    agent_process: Option<Identity>,
) -> Option<()> {
    let get = |key: &str| env.get(key).map_or("", String::as_str);
    let provider = Tier1Agent::from_app(get("VIBE_HOOK_PROVIDER"))?;
    let claude = provider == Tier1Agent::Claude;
    if claude
        && (get("CLAUDE_CODE_ENTRYPOINT") == "claude-vscode"
            || ["CLAUDE_JOB_DIR", "GROK_HOOK_EVENT", "DEVIN_PROJECT_DIR"]
                .iter()
                .any(|k| !get(k).is_empty()))
    {
        return None;
    }
    let field = |key: &str, alias: &str| {
        if get(key).is_empty() && claude {
            get(alias)
        } else {
            get(key)
        }
    };
    let pane = field("VIBE_PANE_KEY", "VIBE_AGENT_PANE");
    let launch = field("VIBE_LAUNCH_TOKEN", "VIBE_AGENT_LAUNCH");
    if pane.is_empty() || launch.is_empty() {
        return None;
    }
    let path = Path::new(get("VIBE_AGENT_HOOK_ENDPOINT"));
    let mut port = get("VIBE_AGENT_HOOK_PORT").to_owned();
    let mut token = get("VIBE_AGENT_HOOK_TOKEN").to_owned();
    if !path.as_os_str().is_empty()
        && regular(path).is_ok()
        && let Ok(f) = fs::File::open(path)
    {
        let mut buf = String::new();
        if f.take(65537).read_to_string(&mut buf).is_ok() && buf.len() <= 65536 {
            if let Ok(ep) = serde_json::from_str::<Endpoint>(&buf) {
                port = ep.port.to_string();
                token = ep.token
            } else {
                for l in buf.lines() {
                    if let Some((key, val)) = l.trim_start_matches("set ").split_once('=') {
                        match key {
                            "VIBE_AGENT_HOOK_PORT" => port = val.into(),
                            "VIBE_AGENT_HOOK_TOKEN" => token = val.into(),
                            _ => (),
                        }
                    }
                }
            }
        }
    }
    let port = port.parse::<u16>().ok()?;
    if port == 0 || token.is_empty() || token.len() > 512 || token.chars().any(char::is_control) {
        return None;
    }
    let mut payload = read_value(stdin)?;
    if !payload.is_object() {
        return None;
    }
    if !get("VIBE_HOOK_EVENT").is_empty() {
        payload["hook_event_name"] = get("VIBE_HOOK_EVENT").into()
    }
    let notify = provider == Tier1Agent::Codex && payload["type"] == "agent-turn-complete";
    let e = Envelope {
        provider,
        pane_key: pane.into(),
        launch_token: launch.into(),
        tab_id: get("VIBE_TAB_ID").into(),
        payload,
        agent_process,
        notify,
        is_replay: false,
    };
    if !e.valid() {
        return None;
    }
    let bytes = serde_json::to_vec(&e).ok()?;
    if bytes.len() > LIMIT {
        return None;
    }
    #[cfg(windows)]
    let bytes = if notify { bytes } else { form_body(&e, env)? };
    if let Err(post_err) = post(port, &token, &bytes, &e) {
        if path.is_absolute()
            && regular(path).is_ok()
            && let Some(parent) = path.parent()
        {
            let spool_dir = parent.join("spool");
            if let Err(err) = spool::append(&spool_dir, e) {
                eprintln!(
                    "vibe-agents: hook spool append failed ({}): {err}",
                    spool_dir.display()
                );
                return None;
            }
        } else {
            eprintln!("vibe-agents: hook delivery failed without valid spool endpoint: {post_err}");
            return None;
        }
    }
    Some(())
}
pub fn run_hook_emit(
    stdin: impl Read + Send + 'static,
    stdout: impl Write,
    env: &Environment,
) -> i32 {
    run_with_identity(stdin, stdout, env, || None)
}
pub fn run_with_identity(
    stdin: impl Read + Send + 'static,
    mut stdout: impl Write,
    env: &Environment,
    probe: impl FnOnce() -> Option<Identity>,
) -> i32 {
    let _ = stdout.write_all(b"{}\r\n");
    let _ = stdout.flush();
    let _ = emit(stdin, env, probe());
    0
}
