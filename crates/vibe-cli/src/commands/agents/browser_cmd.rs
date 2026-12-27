#![deny(unsafe_code)]
use super::surface;
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use std::io::IsTerminal;
use vibe_agents::browser::{
    Error,
    gate::{Agent, Caller, Class, redact},
    session::{self, LogFilter, Session, Settings},
    snapshot,
};

#[derive(Debug, clap::Subcommand)]
pub enum Command {
    Open {
        url: String,
    },
    Tabs,
    #[command(alias = "goto")]
    Navigate {
        url: String,
        #[arg(long)]
        tab: Option<u64>,
    },
    Back {
        #[arg(long)]
        tab: Option<u64>,
    },
    Forward {
        #[arg(long)]
        tab: Option<u64>,
    },
    Reload {
        #[arg(long)]
        tab: Option<u64>,
    },
    Stop {
        #[arg(long)]
        tab: Option<u64>,
    },
    Snapshot {
        #[arg(long)]
        tab: Option<u64>,
    },
    Console {
        #[arg(long, alias = "severity")]
        level: Option<String>,
        #[arg(long)]
        limit: Option<usize>,
        #[arg(long)]
        tab: Option<u64>,
    },
    Network {
        #[arg(long)]
        method: Option<String>,
        #[arg(long)]
        status: Option<u16>,
        #[arg(long, alias = "url-contains")]
        url: Option<String>,
        #[arg(long)]
        limit: Option<usize>,
        #[arg(long)]
        tab: Option<u64>,
        #[arg(long)]
        include_headers: bool,
    },
    Devtools {
        #[arg(long)]
        tab: Option<u64>,
    },
    Close {
        #[arg(long)]
        tab: Option<u64>,
    },
    Policy {
        #[arg(long, alias = "agents-enabled")]
        browser: Option<bool>,
        #[arg(long, alias = "computer-enabled")]
        computer: Option<bool>,
        #[arg(long, conflicts_with = "show_app")]
        hide_app: Option<String>,
        #[arg(long)]
        show_app: Option<String>,
        #[arg(long)]
        check_app: Option<String>,
    },
}
fn policy(cmd: &Command, settings: &mut Settings, viewer: bool) -> Result<Value, Error> {
    let Command::Policy {
        browser,
        computer,
        hide_app,
        show_app,
        check_app,
    } = cmd
    else {
        unreachable!()
    };
    if !viewer {
        return Err(Error::Denied);
    }
    let mut desktop = settings.desktop().map_err(|_| Error::Denied)?;
    if computer.is_some() || browser.is_some() || hide_app.is_some() || show_app.is_some() {
        if !std::io::stdin().is_terminal() || !std::io::stderr().is_terminal() {
            return Err(Error::Denied);
        }
        eprintln!(
            "Apply browser={browser:?}, computer={computer:?}, hide={hide_app:?}, show={show_app:?}? Type yes to confirm:"
        );
        let mut line = String::new();
        if std::io::stdin().read_line(&mut line).is_err() || line.trim() != "yes" {
            return Err(Error::Denied);
        }
        if let Some(app) = hide_app.as_ref().or(show_app.as_ref()) {
            desktop
                .configure_hidden(app, hide_app.is_some(), true)
                .map_err(|_| Error::Denied)?;
            settings.hidden_apps.insert(app.clone(), hide_app.is_some());
        }
        if let Some(on) = computer {
            desktop.interactive_enable(*on);
            settings.computer_enabled = *on;
        }
        if let Some(on) = browser {
            settings.agents_enabled = *on;
        }
    }
    Ok(
        json!({"agents_enabled":settings.agents_enabled,"computer_enabled":settings.computer_enabled,"hidden_apps":settings.hidden_apps,"blocked":check_app.as_ref().map(|app|desktop.blocked(app))}),
    )
}
fn execute(
    cmd: Command,
    tree: &str,
    agent: Option<&Agent>,
    settings: &mut Settings,
    s: &mut Session,
) -> Result<Value, Error> {
    use Command::*;
    let (kind, class, tab) = match &cmd {
        Policy { .. } => return policy(&cmd, settings, agent.is_none()),
        Tabs => ("tabs", Class::Observe, None),
        Open { .. } => ("open", Class::Interact, None),
        Navigate { tab, .. } => ("navigate", Class::Interact, *tab),
        Back { tab } => ("back", Class::Interact, *tab),
        Forward { tab } => ("forward", Class::Interact, *tab),
        Reload { tab } => ("reload", Class::Interact, *tab),
        Stop { tab } => ("stop", Class::Interact, *tab),
        Close { tab } => ("close", Class::Interact, *tab),
        Devtools { tab } => ("devtools", Class::Interact, *tab),
        Snapshot { tab } => ("snapshot", Class::Observe, *tab),
        Console { tab, .. } => ("console", Class::Observe, *tab),
        Network {
            tab,
            include_headers: true,
            ..
        } => ("network-headers", Class::Secrets, *tab),
        Network { tab, .. } => ("network", Class::Observe, *tab),
    };
    let admission = s.gate.admit(
        agent.map_or(Caller::Viewer, Caller::Automation),
        tree,
        class,
        kind,
        None,
    );
    if let Some(a) = agent {
        match admission {
            Err(Error::Ask) => {
                s.pending.get_or_insert((a.clone(), class, kind.into()));
            }
            Err(Error::Waiting) => s.controlling = Some(a.clone()),
            _ => (),
        }
    }
    admission?;
    if class != Class::Observe && agent.is_some() {
        s.controlling = agent.cloned();
    }
    let current = s.tabs.current();
    let root = std::path::Path::new(tree);
    match cmd {
        Tabs => {
            return Ok(
                json!({"current":current,"tabs":s.tabs.list().map(|(id,t)|json!({"id":id,"url":t.url(),"devtools":t.inspector,"load":t.load})).collect::<Vec<_>>()}),
            );
        }
        Open { url: input } => {
            let id = s.tabs.open_in(root, &input)?;
            if let Some(old) = current {
                s.tabs.switch(old)?;
            }
            s.pages.insert(id, Default::default());
            return Ok(json!({"id":id,"url":s.tabs.page(id)?.url(),"focused":false}));
        }
        _ => (),
    }
    let id = tab.or(current).ok_or(Error::TabNotFound)?;
    let t = s.tabs.page(id)?;
    match cmd {
        Navigate { .. } | Back { .. } | Forward { .. } | Reload { .. } | Stop { .. } => {
            match cmd {
                Navigate { url, .. } => t.navigate_in(root, &url)?,
                Back { .. } => t.back(root)?,
                Forward { .. } => t.forward(root)?,
                Reload { .. } => t.reload(root)?,
                Stop { .. } => t.stop(),
                _ => unreachable!(),
            }
            if kind != "stop" {
                s.pages.insert(id, Default::default());
            }
            Ok(json!({"id":id,"url":t.url(),"load":t.load}))
        }
        Snapshot { .. } => {
            let page = s.pages.entry(id).or_default();
            let mut result = snapshot::mask(
                json!({"nodes":page.nodes}),
                "",
                || Ok(()),
                |_, _| Err(Error::Retry),
            )?;
            result["url"] = json!(t.url());
            result["id"] = json!(id);
            Ok(result)
        }
        Console { level, limit, .. } => {
            let page = s.pages.entry(id).or_default();
            let entries = page.console.query(
                LogFilter {
                    level: level.as_deref(),
                    ..Default::default()
                },
                limit,
            );
            Ok(json!({"id":id,"entries":entries,"devtools":t.inspector}))
        }
        Network {
            method,
            status,
            url,
            limit,
            include_headers,
            ..
        } => {
            let page = s.pages.entry(id).or_default();
            let entries = page.network.query(
                LogFilter {
                    method: method.as_deref(),
                    status,
                    url: url.as_deref(),
                    ..Default::default()
                },
                limit,
            );
            let mut result = json!({"id":id,"entries":entries,"devtools":t.inspector});
            if !include_headers {
                omit_headers(&mut result);
            }
            Ok(result)
        }
        Devtools { .. } => {
            t.key("Shift+F12", true, false);
            Ok(json!({"id":id,"devtools":t.inspector}))
        }
        Close { .. } => {
            s.tabs.close(id)?;
            s.pages.remove(&id);
            Ok(json!({"closed":id}))
        }
        _ => unreachable!(),
    }
}
fn omit_headers(value: &mut Value) {
    match value {
        Value::Object(fields) => {
            fields.retain(|name, _| {
                !matches!(
                    name.to_ascii_lowercase().as_str(),
                    "headers"
                        | "requestheaders"
                        | "responseheaders"
                        | "headerstext"
                        | "requestheaderstext"
                        | "responseheaderstext"
                )
            });
            fields.values_mut().for_each(omit_headers);
        }
        Value::Array(rows) => rows.iter_mut().for_each(omit_headers),
        _ => {}
    }
}
fn invoke(cmd: Command, hosts: Vec<String>) -> Result<Value> {
    ensure!(hosts.iter().all(|h| h == "local"), "local only");
    let cwd = std::env::current_dir()?.canonicalize()?;
    let tree = cwd
        .to_str()
        .ok_or_else(|| anyhow::anyhow!("invalid directory"))?;
    let agent = if surface::session()?.is_some() {
        let identity = surface::rpc("identity", json!({}))?;
        let bound = surface::text(&identity, "worktree")?;
        Some(Agent {
            name: surface::text(&identity, "session")?.into(),
            tree: bound.into(),
            turn: identity["turn"].as_u64().unwrap_or_default(),
        })
    } else {
        None
    };
    let host = vibe_core::settings::settings_toml_path()
        .ok_or_else(|| anyhow::anyhow!("missing settings directory"))?;
    let chromium = if matches!(cmd, Command::Open { .. }) {
        session::chromium(&host).map_err(|_| anyhow::anyhow!("invalid Chromium executable"))?
    } else {
        None
    };
    let is_policy = matches!(cmd, Command::Policy { .. });
    let result = session::transaction_at(&super::state_dir()?, &host, tree, |settings, s| {
        execute(cmd, tree, agent.as_ref(), settings, s)
    })?;
    Ok(match result {
        Ok(mut result) => {
            if !is_policy {
                redact(&mut result);
            }
            let mut response = json!({"ok":true,"host":"local","result":result});
            if agent.is_none()
                && let Some(cmd) = chromium
            {
                response["chromium_binary_path"] = json!(cmd.get_program().to_string_lossy());
            }
            response
        }
        Err(e) => {
            let code = match e {
                Error::Disabled => "browser_disabled",
                Error::Ask => "approval_required",
                Error::TabNotFound => "browser_tab_not_found",
                Error::HistoryBoundary => "history_boundary",
                Error::InvalidAddress => "invalid_address",
                Error::Waiting => "waiting",
                Error::Withheld => "withheld",
                Error::Cancelled => "cancelled",
                _ => "forbidden",
            };
            json!({"ok":false,"host":"local","error":{"code":code}})
        }
    })
}
pub fn run(ctx: &crate::output::Context, cmd: Command, hosts: Vec<String>) -> Result<()> {
    let value = invoke(cmd, hosts).unwrap_or_else(
        |_| json!({"ok":false,"host":"local","error":{"code":"browser_unavailable"}}),
    );
    if ctx.is_json() {
        ctx.emit_json(&value)?;
    } else if !ctx.is_quiet() {
        println!("{}", serde_json::to_string_pretty(&value)?);
    }
    if value["ok"] == false {
        std::process::exit(1);
    }
    Ok(())
}
