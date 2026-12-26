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
        "installed" => Ok(json!(
            vibe_agents::Tier1Agent::ALL
                .into_iter()
                .filter(|a| hooks::detected(*a))
                .map(|a| a.slug())
                .collect::<Vec<_>>()
        )),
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
                    result[agent.slug()] = json!({"catalog":Catalog::new(&check,Default::default()),"source":"preflight"})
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
