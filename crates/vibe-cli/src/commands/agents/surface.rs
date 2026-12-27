#![deny(unsafe_code)]
use super::*;
use serde_json::{Value, json};
use std::io;

#[derive(Debug)]
pub struct Invocation {
    pub args: Vec<String>,
}
// Keep globals in the outer parser. Recheck each flag against the selected verb below.
impl clap::Args for Invocation {
    fn augment_args(mut cmd: clap::Command) -> clap::Command {
        let specs = registry(cmd.get_name());
        let mut seen = std::collections::BTreeSet::new();
        for &(_, flags, _) in specs {
            for f in flags.split_whitespace() {
                let name = f.trim_start_matches(['!', '?', '+']);
                if !seen.insert(name) {
                    continue;
                }
                let mut arg = clap::Arg::new(name).long(name);
                arg = match name {
                    "types" if cmd.get_name() == "orchestration" => arg.help("Comma-separated message types: status, dispatch, worker_done, merge_ready, escalation, handoff, decision_gate, question, heartbeat; also reply for threaded responses"),
                    "body-file" => arg.help("Read a UTF-8 body up to 64 KiB instead of --body"),
                    "attach" => arg.help("Attach a regular file (up to 8 files, 32 KiB each)"),
                    "task" => arg.alias("task-id"),
                    "dispatch" => arg.alias("dispatch-id"),
                    "request" => arg.alias("request-id"),
                    _ => arg,
                };
                cmd = cmd.arg(arg.action(if f.starts_with('?') {
                    clap::ArgAction::SetTrue
                } else {
                    clap::ArgAction::Append
                }));
            }
        }
        let verbs = specs.iter().map(|s| s.0).collect::<Vec<_>>().join(", ");
        cmd.arg(clap::Arg::new("words").num_args(0..))
            .arg(
                clap::Arg::new("target_host")
                    .long("host")
                    .action(clap::ArgAction::Append),
            )
            .after_help(format!("Commands: {verbs}"))
    }
    fn augment_args_for_update(cmd: clap::Command) -> clap::Command {
        Self::augment_args(cmd)
    }
}
impl clap::FromArgMatches for Invocation {
    fn from_arg_matches(m: &clap::ArgMatches) -> std::result::Result<Self, clap::Error> {
        let mut args = m
            .get_many::<String>("words")
            .into_iter()
            .flatten()
            .cloned()
            .collect::<Vec<_>>();
        for id in m.ids() {
            let key = id.as_str();
            if m.value_source(key) != Some(clap::parser::ValueSource::CommandLine) || key == "words"
            {
                continue;
            }
            if key == "target_host" {
                for value in m.get_many::<String>(key).into_iter().flatten() {
                    args.push(format!("--host={value}"))
                }
            } else if GROUPS.iter().flat_map(|g| registry(g)).any(|s| {
                s.1.split_whitespace()
                    .any(|f| f.trim_start_matches(['!', '+', '?']) == key)
            }) {
                if m.try_get_one::<bool>(key).ok().flatten() == Some(&true) {
                    args.push(format!("--{key}"))
                } else {
                    for value in m
                        .try_get_many::<String>(key)
                        .ok()
                        .flatten()
                        .into_iter()
                        .flatten()
                    {
                        args.push(format!("--{key}={value}"))
                    }
                }
            }
        }
        Ok(Self { args })
    }
    fn update_from_arg_matches(
        &mut self,
        m: &clap::ArgMatches,
    ) -> std::result::Result<(), clap::Error> {
        *self = Self::from_arg_matches(m)?;
        Ok(())
    }
}
// A leading ! requires a value, ? denotes a switch, + a repeatable value.
pub type Spec = (&'static str, &'static str, &'static str);
pub fn registry(group: &str) -> &'static [Spec] {
    match group {
        "orchestration" => orchestration_cmd::SPECS,
        "agent" => agent_cmd::SPECS,
        "chat" => chat_cmd::SPECS,
        "terminal" => terminal_cmd::SPECS,
        "terminal-daemon" => terminal_cmd::DAEMON,
        "link" => link_cmd::SPECS,
        "worktree" => worktree_cmd::SPECS,
        "project" => worktree_cmd::PROJECT,
        "repo" => worktree_cmd::REPO,
        "workspace" => worktree_cmd::WORKSPACE,
        _ => &[],
    }
}
const GROUPS: &[&str] = &[
    "agent",
    "chat",
    "link",
    "orchestration",
    "project",
    "repo",
    "terminal",
    "terminal-daemon",
    "workspace",
    "worktree",
];
pub fn schema(group: Option<&str>) -> Value {
    let mut commands = vec![];
    for &g in GROUPS.iter().filter(|g| group.is_none_or(|s| s == **g)) {
        for &(verb, flags, pos) in registry(g) {
            let name = format!("{g} {verb}");
            let mut path = vec![g];
            path.extend(verb.split_whitespace());
            let mut effective = vec!["--host".to_string(), "--json".into(), "--help".into()];
            let mut repeat = vec![];
            for f in flags.split_whitespace() {
                let flag = format!("--{}", f.trim_start_matches(['!', '?', '+']));
                if f.starts_with('+') {
                    repeat.push(flag.clone())
                }
                effective.push(flag)
            }
            commands.push(json!({"name":name,"path":path,"aliases":[],"argument_mode":"flags","summary":name.replace('-'," "),"usage":format!("vibe agents {name} {pos}"),"flags":effective,"positionals":pos.split_whitespace().collect::<Vec<_>>(),"variadic":false,"repeatable":repeat,"examples":[],"notes":[]}));
        }
    }
    commands.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    json!({"schema_version":1,"command_count":commands.len(),"commands":commands,"exit_codes":{"CONSENT_REQUIRED":8,"TRUST_REQUIRED":9},"task_statuses":orchestration_cmd::statuses()})
}
pub fn text<'a>(p: &'a Value, k: &str) -> Result<&'a str> {
    p[k].as_str()
        .filter(|s| !s.trim().is_empty())
        .with_context(|| format!("missing --{k}"))
}
pub fn session() -> Result<Option<String>> {
    for name in ["VIBE_SESSION_TOOL_TOKEN", "VIBE_LAUNCH_TOKEN"] {
        if let Some(token) = std::env::var_os(name) {
            return Ok(Some(
                token
                    .into_string()
                    .ok()
                    .filter(|s| !s.is_empty())
                    .context("unauthorized")?,
            ));
        }
    }
    Ok(None)
}
// The session file may supply routing, never authority. Do not mutate the
// process environment or forward inherited handles to a second runtime.
fn session_route(token: &str) -> Result<(PathBuf, Option<String>)> {
    let Some(path) = std::env::var_os("VIBE_SESSION_TOOL_FILE")
        .or_else(|| std::env::var_os("VIBE_SESSION_FILE"))
    else {
        return Ok((runtime::root()?, None));
    };
    let path = PathBuf::from(path);
    ensure!(path.is_absolute(), "invalid session file");
    let meta = path
        .symlink_metadata()
        .context("required session file unavailable")?;
    ensure!(
        meta.is_file() && meta.len() <= 65536,
        "invalid session file"
    );
    let file: Value = serde_json::from_slice(&std::fs::read(path)?)?;
    ensure!(
        file["token"] == token || file["env"]["VIBE_SESSION_TOOL_TOKEN"] == token,
        "session token mismatch"
    );
    let root = if let Some(dir) = file["state_dir"]
        .as_str()
        .or_else(|| file["env"]["VIBE_AGENTS_STATE_DIR"].as_str())
    {
        let dir = PathBuf::from(dir);
        ensure!(dir.is_absolute(), "invalid runtime path");
        dir.join("runtime")
    } else {
        runtime::root()?
    };
    Ok((root, file["session"].as_str().map(String::from)))
}
pub fn rpc(method: &str, p: Value) -> Result<Value> {
    if let Some(token) = session()? {
        let (root, expected) = session_route(&token)?;
        let call = |name: &str, params: Value| {
            vibe_agents::runtime::local::call(
                &root,
                None,
                "session.call",
                json!({"token":token,"method":name,"params":params}),
            )
        };
        let identity = call("identity", json!({}))?;
        let id = text(&identity, "session")?;
        ensure!(
            expected.as_deref().is_none_or(|s| s == id),
            "foreign session"
        );
        if method == "identity" {
            return Ok(identity);
        }
        for key in ["terminal_handle", "terminal", "from"] {
            ensure!(
                p.get(key).is_none_or(|v| v == id),
                "foreign terminal handle"
            );
        }
        Ok(call(method, p)?)
    } else {
        runtime::cli_request(method, p)
    }
}
pub fn request_id() -> String {
    format!(
        "{}-{}",
        std::process::id(),
        std::time::UNIX_EPOCH
            .elapsed()
            .unwrap_or_default()
            .as_nanos()
    )
}
fn configured_host() -> Result<String> {
    let path = vibe_core::settings::settings_dir()
        .context("missing settings directory")?
        .join("settings.toml");
    if path.try_exists()? {
        let v = std::fs::read_to_string(path)?.parse::<toml::Table>()?;
        if let Some(host) = v
            .get("agents")
            .and_then(|v| v.get("hosts"))
            .and_then(|v| v.get("default_host"))
        {
            return Ok(host.as_str().context("invalid default_host")?.to_owned());
        }
    }
    Ok("local".into())
}
fn parse(
    group: &str,
    mut args: Vec<String>,
    mut hosts: Vec<String>,
) -> Result<(String, Value, String)> {
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--host" {
            args.remove(i);
            ensure!(
                i < args.len() && !args[i].starts_with("--"),
                "missing --host value"
            );
            hosts.push(args.remove(i))
        } else if args[i].starts_with("--host=") {
            hosts.push(args.remove(i)[7..].to_string())
        } else {
            i += 1
        }
    }
    ensure!(
        hosts.windows(2).all(|pair| pair[0] == pair[1]),
        "conflicting --host values"
    );
    let verb = args.first().context("expected command")?.clone();
    let command = if verb == "hooks" {
        format!(
            "hooks {}",
            args.get(1).context("expected status, on or off")?
        )
    } else {
        verb
    };
    let &(_, flags, pos) = registry(group)
        .iter()
        .find(|(name, _, _)| *name == command)
        .with_context(|| {
            if command == "task-show" {
                "use task-list or run-show"
            } else {
                "unknown command; use --help"
            }
        })?;
    let mut p = json!({});
    let mut words = args.iter().skip(command.split_whitespace().count());
    let mut positional = pos.split_whitespace();
    while let Some(word) = words.next() {
        let (flag, inline) = if let Some(s) = word.strip_prefix("--") {
            s.split_once('=').map_or((s, None), |(k, v)| (k, Some(v)))
        } else {
            (
                positional
                    .next()
                    .context("unexpected positional argument")?,
                Some(word.as_str()),
            )
        };
        let flag = match flag {
            "type" if group == "orchestration" && command == "check" => "types",
            "task-id" => "task",
            "dispatch-id" => "dispatch",
            "request-id" => "request",
            _ => flag,
        };
        let spec = flags
            .split_whitespace()
            .find(|s| s.trim_start_matches(['?', '!', '+']) == flag)
            .with_context(|| format!("unknown flag --{flag}"))?;
        let key = flag.replace('-', "_");
        ensure!(
            p.get(&key).is_none() || spec.starts_with('+'),
            "duplicate --{flag}"
        );
        if spec.starts_with('?') {
            ensure!(inline.is_none(), "unexpected value for --{flag}");
            p[key] = json!(true);
            continue;
        }
        let v = inline
            .or_else(|| {
                words
                    .next()
                    .filter(|v| !v.starts_with("--"))
                    .map(String::as_str)
            })
            .filter(|v| !v.trim().is_empty())
            .with_context(|| format!("missing --{flag} value"))?;
        if spec.starts_with('+') {
            if p[&key].is_null() {
                p[&key] = json!([])
            }
            p[&key].as_array_mut().unwrap().push(json!(v));
            continue;
        }
        p[key] = match flag {
            "item" | "limit" | "timeout-ms" | "wait-submit" | "timeout" => json!(v.parse::<u64>()?),
            _ => json!(v),
        };
    }
    for f in flags.split_whitespace().filter_map(|s| s.strip_prefix('!')) {
        text(&p, &f.replace('-', "_"))?;
    }
    if group == "worktree" && !hosts.is_empty() {
        p["host_explicit"] = json!(true);
    }
    let host = match hosts.pop() {
        Some(h) => h,
        None if session()?.is_some()
            || group == "orchestration"
            || command.starts_with("hooks ") =>
        {
            "local".into()
        }
        None => configured_host()?,
    };
    ensure!(
        !host.is_empty()
            && host
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c)),
        "invalid host"
    );
    Ok((command, p, host))
}
pub fn execute(
    group: &str,
    args: Invocation,
    hosts: Vec<String>,
    json_mode: bool,
) -> Result<Value> {
    if args.args.is_empty() || args.args.iter().any(|a| a == "--help" || a == "-h") {
        return Ok(schema(Some(group)));
    }
    let mut target = "local".to_owned();
    let mut omitted = false;
    let result = (|| -> Result<Value> {
        let (cmd, p, host) = parse(group, args.args, hosts)?;
        target = host.clone();
        omitted = group == "worktree"
            && matches!(cmd.as_str(), "list" | "show" | "current")
            && p["host_explicit"] != true;
        if host != "local" && matches!(group, "project" | "repo") {
            if let Some(path) = p["path"].as_str() {
                ensure!(
                    worktree_cmd::remote_absolute(path),
                    "remote host requires an absolute --path"
                );
            }
        }
        if host != "local"
            && (group != "orchestration" || matches!(cmd.as_str(), "worker-start" | "send"))
        {
            ensure!(
                !matches!(p["worktree"].as_str(), Some("current" | "active")),
                "remote host requires an explicit workspace"
            );
            anyhow::bail!(
                "host unavailable; if asleep use vibe agents host vm resume --host={host}"
            )
        }
        if session()?.is_some() {
            // Orchestration validates first; rpc authenticates immediately before dispatch.
            if group != "orchestration" {
                rpc("identity", json!({}))?;
            }
            ensure!(
                matches!(group, "orchestration" | "terminal" | "chat" | "agent"),
                "forbidden"
            )
        }
        match group {
            "orchestration" => orchestration_cmd::run(&cmd, p),
            "agent" => agent_cmd::run(&cmd, p),
            "chat" => chat_cmd::run(&cmd, p),
            "terminal" | "terminal-daemon" => terminal_cmd::run(group, &cmd, p),
            "link" => link_cmd::run(&cmd, p),
            _ => worktree_cmd::run(group, &cmd, p),
        }
    })();
    match result {
        Ok(v) if v["consent_required"] == true => Err(crate::exit_code::ForeignConsentRequired {
            plan_hash: text(&v, "plan_hash")?.into(),
            apply_hint: text(&v, "apply_hint")?.into(),
            message: "Review the exact plan before applying".into(),
        }
        .into()),
        Ok(v) => {
            let mut envelope = json!({"ok":true,"host":"local","result":v});
            if omitted {
                envelope["scope"] = worktree_cmd::local_scope();
            }
            Ok(envelope)
        }
        Err(e)
            if json_mode
                && !e.is::<crate::exit_code::ForeignConsentRequired>()
                && !e.is::<crate::exit_code::ScriptTrustRequired>() =>
        {
            let mut envelope=e.chain().find_map(|c|c.downcast_ref::<io::Error>()?.get_ref()?.downcast_ref::<vibe_agents::runtime::local::HostFailure>().map(|h|h.0.clone())).unwrap_or_else(||json!({"ok":false,"error":{"code":"invalid_argument","message":e.to_string()}}));
            envelope["host"] = json!(target);
            Err(io::Error::other(vibe_agents::runtime::local::HostFailure(envelope)).into())
        }
        Err(e) => Err(e),
    }
}
