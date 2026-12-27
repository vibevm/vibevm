#![deny(unsafe_code)]
use super::{surface::*, *};
use serde_json::{Value, json};
pub const SPECS: &[Spec] = &[
    ("rename", "!id !name", "id name"),
    ("create", "!provider workspace handle", "provider"),
    ("after-reset", "!id !fence !op !timestamp-ms", "id"),
    (
        "maintenance",
        "!id !fence !op !timestamp-ms !tokens idle-minutes summary",
        "id",
    ),
];
pub fn run(cmd: &str, mut p: Value) -> Result<Value> {
    let method = match cmd {
        "rename" => return rename(p),
        "create" => {
            let root =
                std::path::PathBuf::from(p["workspace"].as_str().unwrap_or(".")).canonicalize()?;
            ensure!(root.is_dir(), "expected a workspace directory");
            p["workspace"] = json!(root);
            "chat.create"
        }
        "after-reset" => "chat.after_reset",
        "maintenance" => "chat.maintenance",
        _ => anyhow::bail!("unknown chat command"),
    };
    for key in ["fence", "timestamp_ms", "tokens", "idle_minutes"] {
        if let Some(value) = p[key].as_str() {
            p[key] = json!(value.parse::<u64>()?);
        }
    }
    rpc(method, p)
}
pub fn rename(p: Value) -> Result<Value> {
    let name = text(&p, "name")?;
    ensure!(
        name.len() <= 256 && !name.chars().any(char::is_control),
        "invalid name"
    );
    let id = link_cmd::reference(text(&p, "id")?, "id")?;
    rpc("vibe.pty.label", json!({"id":id,"name":name}))
}
