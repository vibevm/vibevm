#![deny(unsafe_code)]
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    io::{self, IsTerminal},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use vibe_agents::{
    daemon::admission::Limit,
    runtime::{lifecycle::Confirmation, local},
};
#[derive(Debug, clap::Args)]
pub struct Daemon {
    #[arg(long)]
    socket: Option<PathBuf>,
    #[arg(long, group = "operation")]
    status: bool,
    #[arg(long, group = "operation")]
    stop: bool,
    #[arg(long, group = "operation")]
    handover: bool,
}
#[derive(Debug, clap::Args)]
pub struct Launch {
    provider_or_shell: String,
    #[arg(long)]
    cwd: Option<PathBuf>,
    #[arg(long)]
    name: Option<String>,
    #[arg(long)]
    automated: bool,
}
#[derive(Debug, clap::Args)]
pub struct Stop {
    #[arg(long, required_unless_present = "id", conflicts_with = "id")]
    all: bool,
    #[arg(long)]
    id: Option<String>,
    #[arg(long)]
    yes: bool,
}
#[derive(Debug, clap::Subcommand)]
pub enum Automation {
    Resume,
}
pub(crate) fn root() -> Result<PathBuf> {
    Ok(super::state_dir()?.join("runtime"))
}
pub fn request(method: &str, p: Value) -> Result<Value> {
    raw_reply(local::call(&root()?, None, method, p))
}
pub(crate) fn raw_reply(reply: io::Result<Value>) -> Result<Value> {
    Ok(reply?)
}
pub fn cli_request(method: &str, p: Value) -> Result<Value> {
    local::call(&root()?, None, method, p).map_err(local_error)
}
pub(super) fn health(socket: Option<&Path>) -> Result<Value> {
    let dir = root()?;
    match local::call(&dir, socket, "service.health", json!({})) {
        Ok(v) => Ok(v),
        Err(e) if e.get_ref().is_some_and(|e| e.is::<local::HostFailure>()) => Err(local_error(e)),
        Err(e) => Ok(
            json!({"running":false,"reason":e.to_string(),"count":0,"source":Limit::environment()?.source,"ceiling":Limit::environment()?.count,"recovery":local::recovery(&dir)}),
        ),
    }
}
pub fn daemon(o: Daemon) -> Result<Value> {
    let dir = root()?;
    let socket = o.socket.as_deref();
    if o.status {
        return health(socket);
    }
    if o.stop || o.handover {
        return local::call(
            &dir,
            socket,
            if o.stop {
                "service.shutdown"
            } else {
                "service.handover"
            },
            json!({}),
        )
        .map_err(local_error);
    }
    serve(&dir, socket)?;
    Ok(json!({"running":false}))
}

fn serve(dir: &Path, socket: Option<&Path>) -> Result<()> {
    let _mcp = {
        let state = dir.parent().context("missing agents state")?;
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.recursive(true).create(state)?;
        let root = vibe_safefs::Project::open(state)?.root_dir()?;
        #[cfg(not(windows))]
        root.verify_user_private()?;
        // Serialize publication, not service lifetime: a competing startup must
        // fail promptly rather than wait on the listener's lifetime lease.
        #[cfg(windows)]
        let _publication = root.lock("mcp-start.lock")?;
        #[cfg(not(windows))]
        let _publication = root.private_lock("mcp-start.lock")?;
        ensure!(
            vibe_mcp::bridge::local::Local::live_port(state).is_none(),
            "MCP listener already running"
        );
        super::mcp::listen(state)?
    };
    local::serve(dir, socket)?;
    Ok(())
}

#[cfg(all(test, unix))]
#[test]
fn daemon_owns_mcp_listener() {
    use std::{os::unix::fs::PermissionsExt, thread};
    use vibe_mcp::bridge::local::Local;
    let tmp = tempfile::tempdir().unwrap();
    let state = tmp.path().join("state");
    let dir = state.join("runtime");
    thread::scope(|scope| {
        let daemon = scope.spawn(|| serve(&dir, None));
        let until = Instant::now() + Duration::from_secs(10);
        while !dir.join("runtime.json").exists() && !daemon.is_finished() && Instant::now() < until
        {
            thread::sleep(Duration::from_millis(20));
        }
        let port = Local::live_port(&state);
        let metadata = state.join("mcp/listener.json").metadata();
        let shutdown = local::call(&dir, None, "service.shutdown", json!({}));
        daemon.join().unwrap().unwrap();
        shutdown.unwrap();
        assert!(port.is_some());
        assert_eq!(metadata.unwrap().permissions().mode() & 0o777, 0o600);
        assert!(Local::live_port(&state).is_none());
        assert!(!state.join("mcp/listener.json").exists());
    });
}
pub(crate) fn ensure_running() -> Result<()> {
    let dir = root()?;
    match local::call(&dir, None, "service.health", json!({})) {
        Ok(_) => return Ok(()),
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::ConnectionRefused | io::ErrorKind::NotFound
            ) =>
        {
            ()
        }
        Err(e) => return Err(e.into()),
    }
    let mut cmd = Command::new(std::env::current_exe()?);
    cmd.args(["agents", "daemon"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x00000008);
    }
    let mut child = cmd.spawn()?;
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if local::call(&dir, None, "service.health", json!({})).is_ok() {
            return Ok(());
        }
        if Instant::now() >= deadline {
            anyhow::bail!("Daemon unavailable: {}", local::recovery(&dir))
        }
        let _ = child.try_wait()?;
        std::thread::sleep(Duration::from_millis(40))
    }
}
pub fn launch(o: Launch) -> Result<Value> {
    let cwd = o.cwd.unwrap_or(std::env::current_dir()?).canonicalize()?;
    ensure!(cwd.is_dir(), "not a directory");
    ensure_running()?;
    let v = cli_request(
        "pty.open",
        json!({"cwd":cwd,"provider":o.provider_or_shell,"name":o.name,"automated":o.automated}),
    )?;
    ensure!(v["refused"] != true, "{}", v["message"]);
    Ok(v)
}
pub fn stop(o: Stop) -> Result<Value> {
    let rows = cli_request("pty.roster", json!({}))?;
    let ids: Vec<_> = rows
        .as_array()
        .context("missing roster")?
        .iter()
        .filter_map(|row| row["id"].as_str())
        .filter(|id| o.all || Some(*id) == o.id.as_deref())
        .collect();
    let lang = current_lang();
    ensure!(o.all || !ids.is_empty(), "{}", refusal("pty_missing", lang));
    if !o.yes && !ids.is_empty() {
        ensure!(
            io::stdin().is_terminal(),
            "Stopping {} local sessions requires --yes",
            ids.len()
        );
        eprintln!(
            "{} [y/N]",
            Confirmation::quit(ids.len(), lang == UiLang::En).text
        );
        let mut line = String::new();
        io::stdin().read_line(&mut line)?;
        if !matches!(line.trim(), "y" | "Y" | "да") {
            return Ok(json!({"cancelled":true}));
        }
    }
    cli_request(
        "pty.terminate",
        json!({"ids":ids,"confirmed":true,"en":lang==UiLang::En}),
    )
}
pub fn doctor() -> Result<Value> {
    let global = vibe_core::settings::settings_dir().context("missing settings directory")?;
    let cwd = std::env::current_dir()?;
    let project = cwd
        .ancestors()
        .find(|p| p.join(".git").exists() || p.join("vibe.toml").exists())
        .unwrap_or(&cwd)
        .join(".vibe");
    let state = super::state_dir()?;
    let mut layers = vec![];
    for (key, path) in [
        ("user", global.join("settings.toml")),
        ("repository", project.join("settings.toml")),
        ("local", project.join("settings.local.toml")),
    ] {
        let queue = state.join(format!("{key}.pending.toml"));
        // Opening a real queue can reconcile edits. Diagnostics must never do so.
        let scratch = tempfile::tempdir()?;
        let mut status = match vibe_settings::portable::LayerFile::open(
            path.clone(),
            scratch.path().canonicalize()?.join("empty.toml"),
        ) {
            Ok(l) => json!(l.status()),
            Err(e) => json!({"path":path,"readError":e.to_string()}),
        };
        if let Ok(meta) = queue.symlink_metadata() {
            if meta.is_file()
                && meta.len() <= 1_048_576
                && let Ok(text) = std::fs::read_to_string(queue)
                && let Ok(table) = toml::from_str::<toml::Table>(&text)
            {
                status["pendingKeys"] = json!(table.keys().collect::<Vec<_>>());
                status["pendingCount"] = json!(table.len());
            } else {
                status["queueError"] = json!("unreadable pending settings");
            }
        }
        status["layer"] = json!(key);
        layers.push(status)
    }
    let mut result = health(None)?;
    if result["source"] == "default-invalid" {
        let mut limit = Limit::resolve(Some(""))?;
        limit.count = result["ceiling"].as_u64().unwrap_or(256) as usize;
        result["configurationWarning"] = json!(limit.notice(current_lang() == UiLang::Ru));
    }
    result["layers"] = Value::Array(layers);
    Ok(result)
}

#[derive(Debug, clap::Args)]
#[command(group(clap::ArgGroup::new("choice").required(true).args(["repair","backup","read_only"])))]
pub struct Recover {
    /// Repair only sections listed in the recovery plan.
    #[arg(long)]
    repair: bool,
    /// Restore a retained backup by digest or timestamp.
    #[arg(long)]
    backup: Option<String>,
    /// Inspect without changing the profile.
    #[arg(long)]
    read_only: bool,
    #[arg(long, default_value = "local", hide_default_value = true)]
    profile_id: String,
}
pub fn recover(o: Recover) -> Result<Value> {
    use vibe_agents::state_api::{
        Action,
        store::{Error, Profile},
    };
    let dir = root()?;
    ensure!(
        dir.join("agents-state.db").exists() || dir.join("agents-state.authority").exists(),
        "No profile to recover"
    );
    let plan = match Profile::open(&dir, &o.profile_id) {
        Err(Error::Recovery(p)) => p,
        Err(e) => return Err(e.into()),
        Ok(_) => anyhow::bail!("Profile does not need recovery"),
    };
    let action = if o.read_only {
        Action::ReadOnly
    } else if o.repair {
        Action::Repair
    } else {
        let key = o.backup.context("Missing backup")?;
        let b = plan
            .backups
            .iter()
            .find(|b| b.hash == key || b.timestamp.to_string() == key)
            .context("Unknown backup")?;
        Action::Rollback(b.timestamp)
    };
    Ok(recovery_result(plan.confirmed(action)?))
}
fn recovery_result(outcome: vibe_agents::state_api::RecoveryOutcome) -> Value {
    let snapshot = outcome.snapshot;
    let quarantine = outcome.quarantine.map(|path| path.display().to_string());

    json!({"readOnly":quarantine.is_none(),"quarantine":quarantine,"revision":snapshot.revision,"sections":snapshot.sections.keys().collect::<Vec<_>>(),"damaged":snapshot.damaged})
}
#[test]
fn recovery_output_includes_quarantine() {
    let value = recovery_result(vibe_agents::state_api::RecoveryOutcome {
        snapshot: Default::default(),
        quarantine: Some("profile-state-corrupt-test".into()),
    });
    assert_eq!(value["quarantine"], "profile-state-corrupt-test");
    assert!(
        serde_json::to_string_pretty(&value)
            .unwrap()
            .contains("profile-state-corrupt-test")
    );
}
use super::super::tg_i18n::{UiLang, current_lang};
pub(crate) fn refusal(code: &str, lang: UiLang) -> &'static str {
    match code {
        "cyclic_attach" => lang.tr(
            "Cannot attach to an enclosing terminal.",
            "Нельзя подключиться к родительскому терминалу.",
        ),
        "pty_missing" => lang.tr("Terminal not found.", "Терминал не найден."),
        "stop_live_sessions_first" => lang.tr(
            "Stop active sessions first.",
            "Сначала остановите активные сеансы.",
        ),
        _ => lang.tr(
            "Cannot contact the daemon.",
            "Не удалось связаться с демоном.",
        ),
    }
}
fn local_error(e: io::Error) -> anyhow::Error {
    if let Some(host) = e
        .get_ref()
        .and_then(|e| e.downcast_ref::<local::HostFailure>())
    {
        let code = host.0["error"]["code"].as_str().unwrap_or_default();
        let message = refusal(code, current_lang());
        return anyhow::Error::new(e).context(message);
    }
    match e.to_string().as_str() {
        code @ ("cyclic_attach" | "pty_missing" | "stop_live_sessions_first") => {
            anyhow::anyhow!(refusal(code, current_lang()))
        }
        _ => e.into(),
    }
}
#[test]
fn localized_refusals() {
    for code in ["pty_missing", "stop_live_sessions_first"] {
        assert!(refusal(code, UiLang::En).is_ascii());
        assert!(!refusal(code, UiLang::Ru).is_ascii());
        assert_ne!(refusal(code, UiLang::En), code);
    }
}

pub(crate) fn launch_dialog(root: &Path, args: Vec<String>) -> Result<Value> {
    use clap::{Args, FromArgMatches};
    let matches = super::new_cmd::Options::augment_args(clap::Command::new("new"))
        .try_get_matches_from(args.into_iter().skip(1))?;
    super::new_cmd::start(
        super::new_cmd::Options::from_arg_matches(&matches)?,
        false,
        Some(root),
    )
}

pub(crate) fn hooks(provider: vibe_agents::Tier1Agent, save: Option<bool>) -> Result<Option<bool>> {
    let host = vibe_core::settings::settings_toml_path().context("Missing settings directory")?;
    hook_consent(&super::state_dir()?, &host, provider.slug(), save)
}
fn hook_consent(
    dir: &Path,
    path: &Path,
    provider: &str,
    save: Option<bool>,
) -> Result<Option<bool>> {
    use vibe_settings::{
        agents::{Writer, save_setting},
        loader::{Layer, load_layer},
    };
    let old = dir.join("hooks-consent.json");
    let migrating = old.try_exists()?;
    let _guard = if migrating || save.is_some() {
        std::fs::create_dir_all(dir)?;
        let file = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(dir.join("hooks-consent.lock"))?;
        file.lock()?;
        Some(file)
    } else {
        None
    };
    let root = load_layer(path)?;
    let mut choices = match root.get("agents").and_then(|a| a.get("hook_consent")) {
        Some(v) => v.as_table().context("Invalid hook consent")?.clone(),
        None => toml::Table::new(),
    };
    let decision = |yes| toml::Value::from(if yes { "granted" } else { "declined" });
    let migrate = migrating && old.try_exists()?;
    if migrate {
        let legacy: std::collections::BTreeMap<String, bool> =
            serde_json::from_slice(&std::fs::read(&old)?)?;
        for (key, value) in legacy {
            choices.entry(key).or_insert(decision(value));
        }
    }
    if let Some(value) = save {
        choices.insert(provider.into(), decision(value));
    }
    let answer = match choices.get(provider).and_then(toml::Value::as_str) {
        Some("granted") => Some(true),
        Some("declined") => Some(false),
        _ => None,
    };
    if migrate || save.is_some() {
        save_setting(
            path,
            Layer::L1,
            Writer::InteractiveTui,
            "agents.hook_consent",
            choices.into(),
        )?;
        if migrate {
            std::fs::remove_file(old)?;
        }
    }
    Ok(answer)
}
#[test]
fn hooks_migrate_once_and_keep_host_decisions() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let path = dir.join("settings.toml");
    let old = dir.join("hooks-consent.json");
    std::fs::write(&old, r#"{"codex":true,"other":false}"#).unwrap();
    std::fs::write(&path, "agents.hook_consent.codex=\"declined\"").unwrap();
    assert_eq!(
        hook_consent(dir, &path, "codex", None).unwrap(),
        Some(false)
    );
    assert!(!old.exists());
    assert_eq!(
        hook_consent(dir, &path, "other", None).unwrap(),
        Some(false)
    );
    hook_consent(dir, &path, "codex", Some(true)).unwrap();
    assert_eq!(hook_consent(dir, &path, "codex", None).unwrap(), Some(true));
    assert!(!old.exists());
}
#[test]
// effect-witness: SET-AGENTS-HOOK-CONSENT
fn hooks_host_consent_controls_admission() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let path = dir.join("settings.toml");
    assert_eq!(hook_consent(dir, &path, "codex", None).unwrap(), None);
    for (wire, allowed) in [("granted", true), ("declined", false)] {
        std::fs::write(&path, format!("agents.hook_consent.codex={wire:?}")).unwrap();
        assert_eq!(
            hook_consent(dir, &path, "codex", None).unwrap(),
            Some(allowed)
        );
    }
}
pub(crate) fn installed(provider: vibe_agents::Tier1Agent) -> Result<bool> {
    let home = dirs::home_dir().context("Missing home directory")?;
    let mut plan =
        vibe_agents::hooks::installer::plan_install(&home, &super::state_dir()?, &[provider]);
    Ok(plan
        .inspect()
        .results
        .iter()
        .any(|r| r.provider == provider && r.managed_hooks_present))
}

fn plugins_allowed(host: &std::path::Path) -> Result<bool> {
    let doc: toml::Table = match std::fs::read_to_string(host) {
        Ok(data) => toml::from_str(&data)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(true),
        Err(e) => return Err(e.into()),
    };
    for scope in [doc.get("agents"), doc.get("vibe")].into_iter().flatten() {
        if let Some(value) = scope.get("plugins").and_then(|p| p.get("enabled"))
            && value.as_bool() != Some(true)
        {
            return Ok(false);
        }
    }
    Ok(true)
}
#[test]
fn plugin_master_switch() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("settings.toml");
    assert!(plugins_allowed(&p).unwrap());
    std::fs::write(&p, "agents.plugins.enabled=false").unwrap();
    assert!(!plugins_allowed(&p).unwrap());
}
pub(super) fn claude_plugins(
    args: &mut Vec<String>,
    hooks: bool,
) -> Result<Option<vibe_agents::chat::view_bridge::Launch>> {
    let host = vibe_core::settings::settings_toml_path().context("Missing settings directory")?;
    let root = host.parent().context("Missing settings directory")?;
    vibe_agents::orchestration::skills::attach(&host, &root.join("builtin-skills"), args)?;
    let allowed = plugins_allowed(&host)?;
    if hooks
        && let Some(view) =
            vibe_agents::chat::view_bridge::configured(&host, &super::state_dir()?, true, allowed)
        && view.plugin.is_dir()
        && !view.plugin.is_symlink()
    {
        view.plugin.to_str().context("Invalid plugin path")?;
        view.attach(args);
        return Ok(Some(view));
    }
    Ok(None)
}
