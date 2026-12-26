#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-106-vibevm-agentic#surfaces");
use serde_json::{Value, json};
use vibe_mcp::{McpTool, ServerContext, ToolAnnotations, ToolDescriptor, ToolError, ToolOutput};

enum Tool {
    Sets,
    Preflight,
    Ls,
    Status,
    Hooks,
    Mark,
}
pub(crate) fn tools() -> Vec<Box<dyn McpTool>> {
    vec![
        Box::new(Tool::Sets),
        Box::new(Tool::Preflight),
        Box::new(Tool::Ls),
        Box::new(Tool::Status),
        Box::new(Tool::Hooks),
        Box::new(Tool::Mark),
    ]
}
impl McpTool for Tool {
    fn descriptor(&self) -> ToolDescriptor {
        let (name, description) = match self {
            Self::Sets => (
                "vibe_agents_sets",
                "List named sets and host-qualified members",
            ),
            Self::Preflight => ("vibe_agents_preflight", "Read local readiness checks"),
            Self::Ls => ("vibe_agents_ls", "List local providers and launch options"),
            Self::Status => (
                "vibe_agents_status",
                "Read session status, attention labels, badges and inbox event IDs",
            ),
            Self::Hooks => (
                "vibe_agents_hooks_status",
                "Inspect managed hook registrations without editing configuration",
            ),
            Self::Mark => (
                "vibe_agents_mark",
                "Check a session by agent ID or mark an inbox event by event ID",
            ),
        };
        let input_schema = if matches!(self, Self::Mark) {
            json!({
                "type":"object","additionalProperties":false,"required":["action","id"],
                "properties":{"action":{"enum":["read","unread","check","clear","snooze"]},"id":{"type":"string","minLength":1},"minutes":{"type":"integer","minimum":1}}
            })
        } else {
            json!({"type":"object","properties":{},"additionalProperties":false})
        };
        ToolDescriptor {
            name: name.into(),
            description: description.into(),
            input_schema,
        }
    }
    fn annotations(&self) -> Option<ToolAnnotations> {
        Some(match self {
            Self::Mark => ToolAnnotations::mutating("Mark activity", false, false),
            _ => ToolAnnotations::read_only(self.descriptor().description),
        })
    }
    fn run(&self, args: &Value, _: &ServerContext) -> Result<ToolOutput, ToolError> {
        if !matches!(self, Self::Mark)
            && !(args.is_null() || args.as_object().is_some_and(|o| o.is_empty()))
        {
            return Err(ToolError::InvalidArguments("expected no parameters".into()));
        }
        let result = match self {
            Self::Sets => super::set_cmd::list(),
            Self::Ls => super::ls_cmd::run(),
            Self::Preflight => {
                super::preflight_cmd::run(super::preflight_cmd::Options { refresh: false })
            }
            Self::Status => super::status::read(),
            Self::Hooks => super::hooks::status(),
            Self::Mark => {
                super::marks::apply(serde_json::from_value(args.clone()).map_err(|_| {
                    ToolError::InvalidArguments(
                        "expected action, id and optional snooze minutes".into(),
                    )
                })?)
            }
        };
        result
            .map(ToolOutput::ok)
            .map_err(|e| ToolError::Internal(e.to_string()))
    }
}

use anyhow::{Result, ensure};
use std::{
    path::Path,
    time::{Duration, Instant},
};
use vibe_mcp::bridge::{self, Env, Reply, Upstream, local::Local};
#[derive(Debug, clap::Args)]
pub(crate) struct McpArgs {
    #[command(subcommand)]
    action: Action,
}
#[derive(Debug, clap::Subcommand)]
enum Action {
    /// Apply the host server register without restarting the listener.
    Sync,
    /// Preview a private file-only agent config, or apply its exact digest.
    SyncFile {
        #[arg(long)]
        agent: String,
        #[arg(long)]
        workspace: String,
        #[arg(long)]
        digest: Option<String>,
    },
    Connect(Selector),
    Exec(Selector),
    Env(Selector),
}
#[derive(Debug, clap::Args)]
struct Selector {
    #[arg(long)]
    id: String,
    #[arg(long)]
    agent: String,
    #[arg(long, conflicts_with = "outside_workspace")]
    workspace: Option<String>,
    #[arg(long)]
    outside_workspace: bool,
}
impl Selector {
    fn resolve(&self, state: &Path, command: bool) -> Result<Value> {
        let runtime = std::env::current_exe()?;
        if std::env::var_os("VIBE_RUNTIME_SOURCE").is_some_and(|p| Path::new(&p) != runtime) {
            return Ok(Value::Null);
        }
        let mut host = Local::open(state, "/mcp/connect")?;
        let frame = json!({"jsonrpc":"2.0","id":1,"method":"mcp/connect","params":{
            "id":self.id,"agent":self.agent,"workspace":self.workspace,"outside":self.outside_workspace,"cwd":std::env::current_dir()?,"command":command,
            "session":std::env::var("VIBE_AGENT_SESSION_ID").ok(),"bot":std::env::var("VIBE_BOT_TOKEN").ok()}});
        let Reply::Frame(mut v) = host.exchange(&frame, Instant::now() + Duration::from_secs(3))?
        else {
            anyhow::bail!("host unavailable")
        };
        ensure!(v["id"] == 1, "invalid host reply");
        Ok(v["result"].take())
    }
    fn command(&self, state: &Path) -> Result<(String, Vec<String>, Env)> {
        let mut v = self.resolve(state, true)?;
        ensure!(!v.is_null(), "server-off");
        let exe = v["program"]
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("invalid argument: not a command server"))?
            .to_owned();
        let args = serde_json::from_value(v["args"].take())
            .map_err(|_| anyhow::anyhow!("invalid command arguments"))?;
        let env = serde_json::from_value(v["env"].take())
            .map_err(|_| anyhow::anyhow!("invalid command environment"))?;
        Ok((exe, args, env))
    }
    fn connect(
        &self,
        state: &Path,
        input: impl std::io::BufRead,
        output: impl std::io::Write,
    ) -> Result<()> {
        let v = self.resolve(state, false)?;
        let agy = self.agent == "agy";
        if v.is_null() {
            return bridge::connect(input, output, None, agy);
        }
        let path = v["path"]
            .as_str()
            .filter(|p| p.starts_with("/servers/"))
            .ok_or_else(|| anyhow::anyhow!("invalid host route"))?;
        let mut client = Local::open(state, path)?;
        bridge::connect(input, output, Some(&mut client), agy)
    }
}
use vibe_mcp::catalog::{Ledger, settings::ServerSettings};

fn sync_host_settings(state: &Path) -> Result<Option<ServerSettings>> {
    let Some(path) = vibe_core::settings::settings_toml_path().filter(|p| p.is_absolute()) else {
        return Ok(None);
    };
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let root: toml::Table =
        toml::from_str(&text).map_err(|_| anyhow::anyhow!("invalid host settings"))?;
    let Some(mcp) = root
        .get("agents")
        .and_then(|a| a.get("mcp"))
        .filter(|m| m.get("server_name_and_transport").is_some())
    else {
        return Ok(None);
    };
    let settings: ServerSettings = mcp
        .clone()
        .try_into()
        .map_err(|_| anyhow::anyhow!("invalid MCP settings"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(state)?;
    }
    settings.upsert(state)?;
    Ok(Some(settings))
}

fn sync_file(state: &Path, agent: &str, workspace: &str, digest: Option<String>) -> Result<()> {
    let settings =
        sync_host_settings(state)?.ok_or_else(|| anyhow::anyhow!("no configured server"))?;
    let catalog = vibe_mcp::catalog::Catalog::access(state, None)?;
    let mut launch = catalog.launch(workspace, agent)?;
    let desired = serde_json::from_value(launch["mcpServers"].take())?;
    let project = vibe_safefs::Project::open(state)?;
    let root = project.root_dir()?;
    let dir = root
        .private_child(&format!("file-{agent}"), true)?
        .ok_or_else(|| anyhow::anyhow!("missing agent directory"))?;
    let _lock = dir.private_lock("sync.lock")?;
    let mut config: Value = match dir.read_private_metadata("servers.json", 1024 * 1024)? {
        Some(bytes) => serde_json::from_slice(&bytes)?,
        None => json!({"mcpServers":{}}),
    };
    let current = config
        .as_object_mut()
        .ok_or_else(|| anyhow::anyhow!("invalid agent config"))?
        .entry("mcpServers")
        .or_insert_with(|| json!({}));
    if let Some(hash) = digest {
        settings.sync_for(agent, dir.path(), current, desired, &hash)?;
        project.write_atomic_in_with_mode(
            &dir,
            "servers.json",
            &serde_json::to_vec(&config)?,
            Some(0o600),
        )?;
    } else {
        let (hash, next, _) = Ledger::load(dir.path())?.plan(current, desired)?;
        println!("{}", json!({"digest":hash,"mcpServers":next}));
    }
    Ok(())
}

pub(crate) fn run_cli(args: McpArgs) -> Result<()> {
    match args.action {
        Action::Sync => sync_host_settings(&super::state_dir()?).map(|_| ()),
        Action::SyncFile {
            agent,
            workspace,
            digest,
        } => sync_file(&super::state_dir()?, &agent, &workspace, digest),
        Action::Connect(s) => s.connect(
            &super::state_dir()?,
            std::io::stdin().lock(),
            std::io::stdout().lock(),
        ),
        Action::Env(s) => {
            bridge::write_env(std::io::stdout(), || Ok(s.command(&super::state_dir()?)?.2))
        }
        Action::Exec(s) => {
            let (program, args, env) = s.command(&super::state_dir()?)?;
            let structured =
                std::env::var_os("VIBE_STRUCTURED_SESSION").is_some_and(|v| !v.is_empty());
            let inherited = std::env::vars_os()
                .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
                .collect();
            let mut cmd = std::process::Command::new(program);
            cmd.args(args).env_clear().envs(bridge::sanitized(
                inherited,
                env,
                structured,
                cfg!(windows),
            ));
            #[cfg(unix)]
            {
                use std::os::unix::process::CommandExt;
                Err(cmd.exec().into())
            }
            #[cfg(not(unix))]
            {
                std::process::exit(cmd.status()?.code().unwrap_or(1))
            }
        }
    }
}
#[cfg(unix)]
pub(super) use host::listen;

#[cfg(unix)]
mod host {
    use super::*;
    use std::{io::Read, path::PathBuf, sync::Arc};
    use vibe_mcp::{
        catalog::{
            Entry, Transport,
            host::{self, Runtime},
        },
        listener::{Listener, Request, Response},
    };
    use vibe_registry::spot::accounts::{seal_with_account_key, unseal_with_account_key};
    use vibe_secrets::vault::{Cipher, Failure, Vault};

    pub(super) struct Codec;
    impl Cipher for Codec {
        fn seal_base64(&self, key: &[u8; 32], aad: &str, value: &[u8]) -> Result<String, Failure> {
            seal_with_account_key(key, aad.as_bytes(), value).map_err(|_| Failure::Unavailable)
        }
        fn open_base64(
            &self,
            key: &[u8; 32],
            aad: &str,
            payload: &str,
        ) -> Result<Vec<u8>, Failure> {
            unseal_with_account_key(key, aad.as_bytes(), payload).map_err(|_| Failure::Corrupt)
        }
    }
    struct Host {
        state: PathBuf,
    }
    pub(crate) fn listen(state: &Path) -> Result<Listener> {
        sync_host_settings(state)?;
        host::listen(
            state,
            Arc::new(Host {
                state: state.into(),
            }),
        )
    }
    impl Runtime for Host {
        fn workspace(&self, p: &Value) -> Result<Option<String>> {
            let cwd = Path::new(
                p["cwd"]
                    .as_str()
                    .ok_or_else(|| anyhow::anyhow!("missing cwd"))?,
            );
            ensure!(cwd.is_absolute() && cwd.is_dir() && p["outside"].is_boolean());
            let cwd = cwd.canonicalize()?;
            // No local bot authority is available. Never treat a claimed bot as an owner.
            ensure!(p["bot"].is_null());
            let mut roots = std::collections::BTreeSet::new();
            let mut session_ok = p["session"].is_null();
            let runtime = self.state.join("runtime");
            if runtime.join("runtime.json").try_exists()? {
                let rows =
                    vibe_agents::runtime::local::call(&runtime, None, "pty.roster", json!({}))?;
                for row in rows
                    .as_array()
                    .ok_or_else(|| anyhow::anyhow!("invalid roster"))?
                {
                    let Some(root) = row["cwd"]
                        .as_str()
                        .and_then(|v| Path::new(v).canonicalize().ok())
                    else {
                        continue;
                    };
                    if !cwd.starts_with(&root) {
                        continue;
                    }
                    if row["id"] == p["session"]
                        && row["provider"] == p["agent"]
                        && row["sleeping"] != true
                    {
                        session_ok = true;
                    }
                    roots.insert(root);
                }
            }
            ensure!(session_ok && roots.len() <= 1);
            let inferred = roots
                .first()
                .and_then(|v| v.file_name())
                .and_then(|s| s.to_str());
            if p["outside"] == true {
                ensure!(roots.is_empty() && p["workspace"].is_null());
                return Ok(None);
            }
            if let Some(id) = p["workspace"].as_str() {
                ensure!(inferred.is_none_or(|v| v == id));
                return Ok(Some(id.into()));
            }
            Ok(inferred.map(String::from))
        }
        fn credential(&self, reference: &str) -> Result<String> {
            let bytes = Vault::new(&self.state, None, &Codec)
                .get(reference)
                .ok()
                .flatten()
                .ok_or_else(|| anyhow::anyhow!("credential unavailable"))?;
            String::from_utf8(bytes).map_err(|_| anyhow::anyhow!("invalid credential"))
        }
        fn proxy(&self, entry: &Entry, r: Request) -> Response {
            self.http(entry, r).unwrap_or(Response {
                status: 502,
                session: None,
                body: Value::Null,
            })
        }
    }
    impl Host {
        fn http(&self, entry: &Entry, r: Request) -> Result<Response> {
            let Transport::Http { url } = &entry.transport else {
                anyhow::bail!("not HTTP")
            };
            let url = reqwest::Url::parse(url)?;
            ensure!(
                url.scheme() == "https" && url.username().is_empty() && url.password().is_none()
            );
            let client = reqwest::blocking::Client::builder()
                .no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(if r.delete { 1 } else { 55 }))
                .build()?;
            let mut request = if r.delete {
                if r.session.is_none() {
                    return Ok(Response {
                        status: 200,
                        session: None,
                        body: Value::Null,
                    });
                }
                client.delete(url)
            } else {
                client.post(url).json(&r.body)
            };
            request = request.header("Accept", "application/json, text/event-stream");
            if let Some(id) = r.session {
                request = request.header("Mcp-Session-Id", id)
            }
            for (key, reference) in &entry.credential_refs {
                ensure!(!matches!(
                    key.to_ascii_lowercase().as_str(),
                    "host"
                        | "content-length"
                        | "transfer-encoding"
                        | "connection"
                        | "mcp-session-id"
                ));
                let mut value =
                    reqwest::header::HeaderValue::from_str(&self.credential(reference)?)?;
                value.set_sensitive(true);
                request = request.header(key, value);
            }
            ensure!(!r.abort.revoked());
            let reply = request.send()?;
            let status = reply.status().as_u16();
            let session = reply
                .headers()
                .get("mcp-session-id")
                .map(|v| v.to_str().map(String::from))
                .transpose()?;
            let body = if status == 200 && !r.delete && r.body.get("id").is_some() {
                let mut bytes = Vec::new();
                reply.take(64 * 1024 * 1024 + 1).read_to_end(&mut bytes)?;
                ensure!(bytes.len() <= 64 * 1024 * 1024);
                let frame: Value = serde_json::from_slice(&bytes)?;
                ensure!(frame["id"] == r.body["id"]);
                frame
            } else {
                Value::Null
            };
            Ok(Response {
                status,
                session,
                body,
            })
        }
    }
}

#[cfg(all(test, unix))]
#[test]
fn bridge_cli() {
    use clap::Parser;
    use std::{io::Read, os::unix::fs::PermissionsExt};
    use vibe_mcp::catalog::{Catalog, Edit, Entry, Transport};
    #[derive(Parser)]
    struct Cli {
        #[command(flatten)]
        args: McpArgs,
    }
    let parse = |verb| {
        Cli::try_parse_from(["vibe", verb, "--id", "demo", "--agent", "agy"])
            .unwrap()
            .args
            .action
    };
    let tmp = tempfile::tempdir().unwrap();
    let state = tmp.path();
    std::fs::set_permissions(state, std::fs::Permissions::from_mode(0o700)).unwrap();
    let vault = vibe_secrets::vault::Vault::new(state, None, &host::Codec);
    vault.put("fixture-key", b"fixture-value").unwrap();
    let entry = Entry {
        enabled: true,
        transport: Transport::Command {
            program: "/bin/sh".into(),
            args: vec![
                "-c".into(),
                r#"while read -r line; do
case "$line" in
*initialize*notifications*|*notifications/initialized*) ;;
*initialize*) printf "%s\n" "{\"id\":1,\"result\":{\"capabilities\":{}}}" ;;
*tools/list*) printf "%s\n" "{\"id\":2,\"result\":{\"tools\":[{\"name\":\"demo\"}]}}" ;;
esac
done"#
                    .into(),
            ],
            shared: false,
        },
        credential_refs: [("KEY".into(), "fixture-key".into())].into(),
        workspace: Some("work".into()),
        included: None,
        excluded: Default::default(),
        disabled_agents: ["blocked".into()].into(),
    };
    Catalog::access(state, Some((0, Edit::Set("demo".into(), entry)))).unwrap();
    let _server = listen(state).unwrap();
    let Action::Connect(mut selector) = parse("connect") else {
        panic!()
    };
    let frames = br#"{"id":1,"method":"initialize"}
{"method":"notifications/initialized"}
{"id":2,"method":"tools/list"}
"#;
    let list = |s: &Selector| {
        let mut out = vec![];
        s.connect(state, &frames[..], &mut out).unwrap();
        let values: Vec<Value> = serde_json::Deserializer::from_slice(&out)
            .into_iter()
            .map(Result::unwrap)
            .collect();
        assert_eq!(values.len(), 2);
        values[1]["result"]["tools"].clone()
    };
    selector.outside_workspace = true;
    assert_eq!(list(&selector), json!([]));
    selector.outside_workspace = false;
    selector.workspace = Some("work".into());
    assert_eq!(list(&selector), json!([{"name":"demo"}]));
    selector.agent = "blocked".into();
    assert_eq!(list(&selector), json!([]));
    let Action::Exec(mut exec) = parse("exec") else {
        panic!()
    };
    let Action::Env(mut env) = parse("env") else {
        panic!()
    };
    exec.workspace = Some("work".into());
    env.workspace = Some("work".into());
    let (program, args, vars) = exec.command(state).unwrap();
    assert_eq!(program, "/bin/sh");
    assert_eq!(args[0], "-c");
    assert_eq!(vars["KEY"], "fixture-value");
    let (mut reader, writer) = std::os::unix::net::UnixStream::pair().unwrap();
    let writer = std::fs::File::from(std::os::fd::OwnedFd::from(writer));
    bridge::write_env(writer, || Ok(env.command(state)?.2)).unwrap();
    let mut bytes = Vec::new();
    reader.read_to_end(&mut bytes).unwrap();
    assert_eq!(serde_json::from_slice::<Env>(&bytes).unwrap(), vars);
    for path in ["catalog.json", "mcp/listener.json"] {
        assert!(
            !std::fs::read_to_string(state.join(path))
                .unwrap()
                .contains("fixture-value")
        );
    }
    Catalog::access(
        state,
        Some((
            1,
            Edit::Exclude {
                id: "demo".into(),
                workspace: "work".into(),
                excluded: true,
            },
        )),
    )
    .unwrap();
    for s in [&exec, &env] {
        assert_eq!(s.command(state).unwrap_err().to_string(), "server-off");
    }
    assert_eq!(list(&exec), json!([]));
}
