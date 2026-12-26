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
pub(crate) fn run_cli(args: McpArgs) -> Result<()> {
    match args.action {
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
#[cfg(all(test, unix))]
#[test]
fn bridge_cli() {
    use clap::Parser;
    use std::{os::unix::fs::PermissionsExt, sync::Arc};
    use vibe_mcp::listener::{Listener, Response};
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
    let _server = Listener::bind(
        state,
        Arc::new(|r| {
            let result = if r.path == "/mcp/connect" {
                if r.body["params"]["command"] == true {
                    json!({"program":"demo","args":[],"env":{"KEY":"fixture"}})
                } else {
                    json!({"path":"/servers/demo"})
                }
            } else {
                json!({"tools":[]})
            };
            Response {
                status: 200,
                session: None,
                body: json!({"id":r.body["id"],"result":result}),
            }
        }),
    )
    .unwrap();
    let Action::Connect(s) = parse("connect") else {
        panic!()
    };
    let mut out = Vec::new();
    let input = serde_json::to_vec(&json!({"id":2,"method":"tools/list"})).unwrap();
    s.connect(state, input.as_slice(), &mut out).unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&out).unwrap()["result"]["tools"],
        json!([])
    );
    for action in [parse("exec"), parse("env")] {
        let (Action::Exec(s) | Action::Env(s)) = action else {
            panic!()
        };
        assert_eq!(s.command(state).unwrap().2["KEY"], "fixture");
    }
}
