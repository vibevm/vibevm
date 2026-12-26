#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A04-hooks#install");
use super::{server::Endpoint, win_hook::Environment, *};
use Tier1Agent::*;
use serde_json::{Value, json};
use std::{
    path::PathBuf,
    sync::Mutex,
    time::{Duration, Instant},
};
fn command(p: Tier1Agent) -> String {
    if cfg!(windows) {
        win_hook::guard("vibe", p).expect("fixed program")
    } else {
        format!("vibe agents hook-emit {}", p.slug())
    }
}
fn settings(p: Tier1Agent) -> Value {
    let mut v = json!({"hooks":{}});
    let names = match p {
        Claude => {
            "SessionStart UserPromptSubmit PreToolUse PermissionRequest PostToolUse PostToolUseFailure Stop StopFailure SubagentStart SubagentStop SessionEnd Notification Elicitation ElicitationResult PostCompact"
        }
        Codex => {
            "SessionStart UserPromptSubmit PreToolUse PermissionRequest PostToolUse Stop SubagentStart SubagentStop"
        }
        Agy => "PreInvocation PostInvocation PreToolUse PostToolUse Stop",
        Hermes => {
            "on_session_start on_session_end on_session_reset pre_llm_call post_llm_call pre_tool_call post_tool_call pre_approval_request post_approval_response"
        }
        _ => "SessionStart UserPromptSubmit PreToolUse PermissionRequest PostToolUse Stop",
    };
    for name in names.split_whitespace() {
        v["hooks"][name] = json!([{"matcher":"","hooks":[{"type":"command","command":command(p)}]}])
    }
    v
}
fn extension(p: Tier1Agent) -> String {
    let body = if p == Pi {
        r#"export default function(v) {
 for (const name of ['session_start','before_agent_start','agent_start','tool_call','tool_execution_start','tool_execution_end','message_end','agent_end','model_select','subagents_update']) {
  v.on(name, async (event, ctx) => {try {send({...event,hook_event_name:name,tool_name:event.toolName,session_id:ctx.sessionManager.getSessionId(),session_file:ctx.sessionManager.getSessionFile()})} catch {}})
 }
}"#
    } else {
        r#"const names = {
 'session.created':'SessionStart', 'session.execution.started':'SessionBusy',
 'permission.asked':'PermissionRequest', 'session.text.ended':'MessagePart',
 'session.execution.succeeded':'SessionIdle', 'session.execution.failed':'SessionIdle',
 'session.execution.interrupted':'SessionIdle'
};
async function watch(events) {
 const replies = new Map();
 for await (const {type,data} of events) {
  const name = names[type], id = data?.sessionID;
  if (!name || !id) continue;
  const payload = {sessionID:id, hook_event_name:name};
  if (name === 'SessionBusy') replies.delete(id);
  if (name === 'MessagePart') {
   if (!data.assistantMessageID || typeof data.text !== 'string') continue;
   replies.set(id, data.text.slice(-32768));
  }
  if (name === 'MessagePart' || name === 'SessionIdle') {
   payload.last_assistant_message = replies.get(id);
   if (name === 'SessionIdle') replies.delete(id);
  }
  if (type === 'session.execution.failed') payload.root_turn_error_name = data.error?.name || 'Error';
  if (type === 'session.execution.interrupted') payload.root_turn_error_name = 'MessageAbortedError';
  await send(payload);
 }
}
export default {id:'vibe-status', setup(ctx) {
 if (process.env.VIBE_AGENT_HOOK_ENDPOINT) watch(ctx.event.subscribe({types:Object.keys(names)})).catch(()=>{});
}};"#
    };
    format!(
        r#"// vibe-managed-status-v1
import {{spawn}} from 'node:child_process';
function send(payload) {{
 if(!process.env.VIBE_AGENT_HOOK_ENDPOINT) return;
 return new Promise(resolve => {{
  const proc=spawn(process.env.VIBE_AGENT_HOOK_BIN || 'vibe',['agents','hook-emit','{}'],
                   {{stdio:['pipe','ignore','ignore'],timeout:5000}});
  proc.on('error',resolve); proc.on('close',resolve);
  proc.stdin.on('error',()=>{{}}); proc.stdin.end(JSON.stringify(payload));
 }}).catch(()=>{{}});
}}
{body}
"#,
        p.slug()
    )
}
#[derive(Serialize)]
pub struct Target {
    pub provider: Tier1Agent,
    pub path: PathBuf,
    pub entries: Value,
    pub selected: bool,
    pub detected: bool,
}
#[derive(Serialize)]
pub struct ConsentPlan {
    home: PathBuf,
    state: PathBuf,
    targets: Vec<Target>,
    revision: u64,
}
pub fn plan_install(home: &Path, state: &Path, detected: &[Tier1Agent]) -> ConsentPlan {
    let preferences = crate::catalog::settings::global();
    let targets = Tier1Agent::ALL
        .into_iter()
        .map(|provider| {
            let path = match provider {
                Claude => home.join(".claude/settings.json"),
                Codex => home.join(".codex/hooks.json"),
                Qwen => state.join("qwen-settings.json"),
                Agy => home.join(".agy/hooks.json"),
                Hermes => home.join(".hermes/hooks.json"),
                Pi => home.join(".pi/agent/extensions/vibe-status.ts"),
                OpenCode => home.join(".config/opencode/plugins/vibe-status.js"),
            };
            let entries = match provider {
                Pi | OpenCode => Value::String(extension(provider)),
                _ => settings(provider),
            };
            let detected = detected.contains(&provider);
            Target {
                provider,
                path,
                entries,
                selected: detected
                    && preferences["hook_prompt_policy"] != "never"
                    && preferences["hook_consent"][provider.slug()] != "declined",
                detected,
            }
        })
        .collect();
    ConsentPlan {
        home: home.into(),
        state: state.into(),
        targets,
        revision: 0,
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Inspect,
    Install,
    Refresh,
    Remove,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub provider: Tier1Agent,
    pub state: &'static str,
    pub config_path: PathBuf,
    pub managed_hooks_present: bool,
    pub detail: String,
    pub skip_reason: Option<&'static str>,
    pub failure_kind: Option<&'static str>,
}
#[derive(Serialize)]
pub struct Batch {
    #[serde(skip)]
    retry_install: bool,
    pub results: Vec<Status>,
    pub notice: String,
    pub paths: String,
    revision: u64,
}
static QUEUE: Mutex<()> = Mutex::new(());
fn lock(home: &Path) -> io::Result<fs::File> {
    let path = home.join(".vibe-hooks.lock");
    regular(&path)?;
    let mut f = fs::File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)?;
    let start = Instant::now();
    loop {
        match f.try_lock() {
            Ok(()) => break,
            Err(fs::TryLockError::WouldBlock) if start.elapsed() < Duration::from_secs(10) => {
                std::thread::sleep(Duration::from_millis(20))
            }
            Err(e) => return Err(e.into()),
        }
    }
    f.set_len(0)?;
    write!(
        f,
        "{}:{}",
        std::env::var("HOSTNAME").unwrap_or_default(),
        std::process::id()
    )?;
    Ok(f)
}
fn read(path: &Path) -> io::Result<Option<String>> {
    regular(path)?;
    if !path.try_exists()? {
        return Ok(None);
    }
    if path.metadata()?.len() > 8 * 1024 * 1024 {
        return Err(invalid());
    }
    fs::read_to_string(path).map(Some)
}
fn writable(path: &Path) -> io::Result<()> {
    for p in path.ancestors() {
        if let Ok(m) = p.metadata() {
            if m.permissions().readonly() {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            if m.is_dir() {
                break;
            }
        }
    }
    Ok(())
}
fn change(t: &Target, a: Action, edits: &mut Vec<Edit>) -> io::Result<&'static str> {
    let path = &t.path;
    let existing = read(path)?;
    let remove = a == Action::Remove;
    let inspect = a == Action::Inspect;
    if existing.is_none() && (remove || inspect || a == Action::Refresh) {
        return Ok("not_installed");
    }
    let raw = existing.as_deref().unwrap_or("");
    let mut bak = path.as_os_str().to_owned();
    bak.push(".bak");
    let backup = PathBuf::from(bak);
    let blank = !raw.is_empty() && raw.bytes().all(|b| b == 0);
    let recovered = if blank {
        Some(
            read(&backup)?
                .filter(|s| !s.trim_matches('\0').trim().is_empty())
                .ok_or_else(invalid)?,
        )
    } else {
        None
    };
    let source = recovered.as_deref().unwrap_or(raw);
    let next = if let Some(script) = t.entries.as_str() {
        if existing.is_some() && source != script {
            return if inspect || remove {
                Ok("not_installed")
            } else {
                Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    "unmanaged extension",
                ))
            };
        }
        if remove {
            edits.push(Edit {
                path: path.clone(),
                before: existing,
                after: None,
            });
            return Ok("not_installed");
        }
        script.to_owned()
    } else {
        let source = if source.trim().is_empty() {
            "{}"
        } else {
            source
        };
        let stripped = config::edit(source, &t.entries, true)?;
        if inspect || a == Action::Refresh && stripped == source {
            return Ok(if stripped == source {
                "not_installed"
            } else if config::edit(source, &t.entries, false)? == source {
                "installed"
            } else {
                "partial"
            });
        }
        if remove {
            if stripped == source && !blank {
                return Ok("not_installed");
            }
            stripped
        } else {
            config::edit(source, &t.entries, false)?
        }
    };
    if !inspect && next != raw {
        if !blank && !raw.trim().is_empty() {
            edits.push(Edit {
                before: read(&backup)?,
                path: backup,
                after: Some(raw.into()),
            });
        }
        edits.push(Edit {
            path: path.clone(),
            before: existing,
            after: Some(next),
        });
    }
    Ok(if remove { "not_installed" } else { "installed" })
}
#[derive(Serialize)]
struct Edit {
    path: PathBuf,
    before: Option<String>,
    after: Option<String>,
}
#[derive(Serialize)]
pub struct PlannedEdits {
    pub plan_hash: String,
    pub edits: Vec<Value>,
    #[serde(skip)]
    writes: Vec<Edit>,
}
fn apply_edits(edits: &[Edit]) -> io::Result<()> {
    for edit in edits {
        if read(&edit.path)? != edit.before {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        writable(&edit.path)?;
    }
    for edit in edits {
        if let Some(after) = &edit.after {
            fs::create_dir_all(edit.path.parent().ok_or_else(invalid)?)?;
            atomic(&edit.path, after.as_bytes())?;
        } else {
            fs::remove_file(&edit.path)?;
        }
    }
    Ok(())
}
impl ConsentPlan {
    pub fn preview(&self, action: Action) -> io::Result<PlannedEdits> {
        use sha2::{Digest, Sha256};
        let mut edits = Vec::new();
        let mut inputs = Vec::new();
        for target in self.targets.iter().filter(|t| t.selected) {
            inputs.push((&target.path, read(&target.path)?));
            change(target, action, &mut edits)?;
        }
        let operation = match action {
            Action::Install => "install",
            Action::Remove => "remove",
            Action::Refresh => "refresh",
            Action::Inspect => "inspect",
        };
        let bytes = serde_json::to_vec(&(operation, &self.targets, &inputs, &edits))?;
        Ok(PlannedEdits {
            plan_hash: format!("sha256:{:x}", Sha256::digest(bytes)),
            // Hash exact contents, but never print unrelated settings or secrets.
            edits: edits
                .iter()
                .map(|edit| {
                    let kind = match (&edit.before, &edit.after) {
                        (_, None) => "delete",
                        (None, _) => "create",
                        _ => "replace",
                    };
                    serde_json::json!({"path": edit.path, "operation": kind,
                    "before_bytes": edit.before.as_ref().map(String::len),
                    "after_bytes": edit.after.as_ref().map(String::len)})
                })
                .collect(),
            writes: edits,
        })
    }
    /// Recompute under the installer lock; never apply a stale approval.
    pub fn apply(&self, action: Action, hash: &str) -> io::Result<bool> {
        let _queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
        let _guard = lock(&self.home)?;
        let plan = self.preview(action)?;
        if plan.plan_hash != hash {
            return Ok(false);
        }
        apply_edits(&plan.writes)?;
        Ok(true)
    }

    pub fn targets(&self) -> &[Target] {
        &self.targets
    }
    pub fn select(&mut self, p: Tier1Agent, on: bool) {
        self.dismiss();
        for t in &mut self.targets {
            if t.provider == p {
                t.selected = on && t.detected
            }
        }
    }
    pub fn dismiss(&mut self) {
        self.revision += 1
    }
    pub fn inspect(&mut self) -> Batch {
        self.run(Action::Inspect, None)
    }
    pub fn install(&mut self, consented: bool) -> Batch {
        self.run(Action::Install, (!consented).then_some(&[]))
    }
    pub fn refresh(&mut self) -> Batch {
        self.run(Action::Refresh, None)
    }
    pub fn remove(&mut self) -> Batch {
        self.run(Action::Remove, None)
    }
    pub fn retry(&mut self, b: &Batch) -> Option<Batch> {
        if !b.retry_install || self.revision != b.revision {
            return None;
        }
        let failed: Vec<_> = b
            .results
            .iter()
            .filter(|s| s.state == "error")
            .map(|s| s.provider)
            .collect();
        if failed.is_empty() {
            return None;
        }
        Some(self.run(Action::Install, Some(&failed)))
    }
    fn run(&mut self, a: Action, only: Option<&[Tier1Agent]>) -> Batch {
        self.dismiss();
        let _queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
        let guard =
            if a != Action::Inspect && only != Some(&[]) && self.targets.iter().any(|t| t.selected)
            {
                Some(lock(&self.home))
            } else {
                None
            };
        let mut results = vec![];
        for t in &self.targets {
            let mut status = Status {
                provider: t.provider,
                state: "skipped",
                config_path: t.path.clone(),
                managed_hooks_present: false,
                detail: String::new(),
                skip_reason: None,
                failure_kind: None,
            };
            if !t.detected {
                status.skip_reason = Some("vibe_cli_absent")
            } else if !t.selected {
                status.skip_reason = Some("provider_disabled")
            } else if only.is_some_and(|o| !o.contains(&t.provider)) {
                status.skip_reason = Some("consent_missing")
            } else {
                let res = match &guard {
                    Some(Err(e)) => Err(io::Error::from(e.kind())),
                    _ => {
                        let mut edits = Vec::new();
                        change(t, a, &mut edits).and_then(|state| {
                            apply_edits(&edits)?;
                            Ok(state)
                        })
                    }
                };
                match res {
                    Ok(s) => {
                        status.state = s;
                        status.managed_hooks_present = matches!(s, "installed" | "partial")
                    }
                    Err(err) => {
                        status.state = "error";
                        let (kind, detail) = match err.kind() {
                            io::ErrorKind::InvalidData => {
                                ("parse", "Check syntax, symlinks and backup")
                            }
                            io::ErrorKind::PermissionDenied => {
                                ("write", "Check file and directory permissions")
                            }
                            io::ErrorKind::StorageFull => ("write", "Free disk space"),
                            io::ErrorKind::WouldBlock => ("race", "Retry after concurrent edits"),
                            io::ErrorKind::NotFound => ("read", "Check configuration path"),
                            _ => ("write", "Check configuration and retry"),
                        };
                        status.failure_kind = Some(kind);
                        status.detail = format!("{}: {detail}: {err}", t.path.display());
                    }
                }
            }
            results.push(status)
        }
        let failures: Vec<_> = results.iter().filter(|s| s.state == "error").collect();
        let paths = failures
            .iter()
            .map(|s| s.config_path.display().to_string())
            .collect::<Vec<_>>()
            .join("\n");
        let notice = match failures.len() {
            0 if a == Action::Install && results.iter().any(|s| s.state == "installed") => {
                "Live status hooks configured".into()
            }
            0 => String::new(),
            1 | 2 => failures
                .iter()
                .map(|s| s.provider.display_name())
                .collect::<Vec<_>>()
                .join(", "),
            n => format!("{n} agents"),
        };
        Batch {
            results,
            notice,
            paths,
            revision: self.revision,
            retry_install: a == Action::Install,
        }
    }
}
#[derive(Default)]
pub struct Overlay {
    pub args: Vec<String>,
    pub env: Environment,
}
/// Call only for a consented launch. Do not combine persistent and inline registrations.
pub fn launch_hook_overlay(p: Tier1Agent, ep: &Endpoint, launch_token: &str) -> Overlay {
    let mut o = Overlay::default();
    for (k, v) in [
        ("VIBE_HOOK_PROVIDER", p.slug().to_owned()),
        ("VIBE_AGENT_HOOK_ENDPOINT", ep.path.display().to_string()),
        ("VIBE_AGENT_HOOK_PORT", ep.port.to_string()),
        ("VIBE_AGENT_HOOK_TOKEN", ep.token.clone()),
        ("VIBE_LAUNCH_TOKEN", launch_token.into()),
    ] {
        o.env.insert(k.into(), v);
    }
    match p {
        Claude => o.args = vec!["--settings".into(), settings(p).to_string()],
        Codex => {
            let mut args = vec![
                "-c".into(),
                "features.hooks=true".into(),
                "-c".into(),
                "notify=[\"vibe\",\"agents\",\"hook-emit\",\"codex\"]".into(),
            ];
            let hooks = settings(p);
            let fields = hooks["hooks"]
                .as_object()
                .unwrap()
                .keys()
                .map(|k| {
                    format!(
                        "{k}=[{{hooks=[{{type=\"command\",command={}}}]}}]",
                        json!(command(p))
                    )
                })
                .collect::<Vec<_>>()
                .join(",");
            args.extend(["-c".into(), format!("hooks={{{fields}}}")]);
            o.args = args
        }
        Qwen => {
            if let Some(dir) = ep.path.parent() {
                o.env.insert(
                    "QWEN_CODE_SYSTEM_SETTINGS_PATH".into(),
                    dir.join("qwen-settings.json").display().to_string(),
                );
            }
        }
        _ => (),
    };
    o
}
