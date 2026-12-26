#![deny(unsafe_code)]
use super::{surface::*, *};
use serde_json::{Value, json};
pub const SPECS: &[Spec] = &[
    ("installed", "", ""),
    ("models", "agent worktree", "agent"),
    ("list", "state worktree", ""),
    ("show", "!id", "id"),
    ("read", "!id limit cursor", "id"),
    ("launch", "!agent name cwd worktree ?focus", "agent"),
    (
        "send",
        "!id !text ?interrupt retry-request wait-submit",
        "id",
    ),
    ("wait", "!id timeout request", "id"),
    ("hooks status", "agents", ""),
    ("hooks on", "agents apply ?dry-run", ""),
    ("hooks off", "agents apply ?dry-run", ""),
];
pub fn run(cmd: &str, p: Value) -> Result<Value> {
    match cmd {
        "installed" => {
            let inventory = vibe_agents::catalog::preflight::Search::local().inventory(
                &vibe_agents::launch_seam::LocalProcessExecutor,
                &std::env::current_dir()?,
            );
            Ok(json!(inventory.into_iter().map(|c|json!({"agent":c.agent.slug(),"installed":c.executable.is_some(),"launchable":c.launchable(),"status":c.status,"version":c.version})).collect::<Vec<_>>()))
        }
        "models" => {
            use vibe_agents::{
                Tier1Agent,
                catalog::{options::Catalog, preflight::Search},
                launch_seam::LocalProcessExecutor,
            };
            let root = if let Some(s) = p["worktree"].as_str() {
                worktree_cmd::resolve(s)?
            } else {
                std::env::current_dir()?
            };
            let selected = p["agent"]
                .as_str()
                .map(|s| Tier1Agent::from_app(s).context("unknown agent"))
                .transpose()?;
            let search = Search::local();
            let mut result = json!({});
            for agent in Tier1Agent::ALL {
                if selected.is_some_and(|s| s != agent) {
                    continue;
                }
                let check = search.check(&LocalProcessExecutor, &root, agent);
                if check.launchable() {
                    let mut catalog = Catalog::new(&check, Default::default());
                    let mut source = "registry";
                    if catalog.model_input && agent.slug() == "opencode" {
                        match live_models(
                            check.executable.as_deref().context("missing executable")?,
                            &root,
                        ) {
                            Ok(models) => {
                                catalog.models = models;
                                source = "provider"
                            }
                            Err(e) => catalog.unavailable = Some(e.to_string()),
                        }
                    }
                    if catalog.models.is_empty() && catalog.unavailable.is_none() {
                        catalog.unavailable = Some("provider does not expose a model list".into())
                    }
                    result[agent.slug()] = json!({"catalog":catalog,"source":source,"models":catalog.models,"installed":true})
                } else if selected.is_some() {
                    result[agent.slug()] = json!({"unavailable":format!("{:?}",check.status)})
                }
            }
            Ok(result)
        }
        "hooks status" | "hooks on" | "hooks off" => {
            ensure!(session()?.is_none(), "forbidden");
            hooks::nested(cmd, &p)
        }
        "launch" => {
            ensure!(
                vibe_agents::Tier1Agent::from_app(text(&p, "agent")?).is_some(),
                "unknown agent"
            );
            terminal_cmd::launch(&p, text(&p, "agent")?, None)
        }
        "list" => terminal_cmd::list(&p, true),
        _ => terminal_cmd::run("agent", cmd, p),
    }
}

fn live_models(
    exe: &std::path::Path,
    root: &std::path::Path,
) -> Result<Vec<vibe_agents::catalog::options::Model>> {
    use std::{
        io::Read,
        process::{Command, Stdio},
        time::{Duration, Instant},
    };
    let mut child = Command::new(exe)
        .arg("models")
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let stdout = child.stdout.take().context("missing model output")?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut s = String::new();
        let _ = tx.send(stdout.take(262144).read_to_string(&mut s).map(|_| s));
    });
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(status) = child.try_wait()? {
            ensure!(status.success(), "provider model listing failed");
            break;
        }
        if Instant::now() >= end {
            let _ = child.kill();
            let _ = child.wait();
            anyhow::bail!("model listing wait expired")
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    let listing = rx.recv_timeout(end.saturating_duration_since(Instant::now()))??;
    let models: Vec<_> = listing
        .lines()
        .map(str::trim)
        .filter(|s| s.contains('/') && !s.chars().any(|c| c.is_control() || c.is_whitespace()))
        .map(|id| vibe_agents::catalog::options::Model {
            id: id.into(),
            ..Default::default()
        })
        .collect();
    ensure!(!models.is_empty(), "no provider models returned");
    Ok(models)
}
