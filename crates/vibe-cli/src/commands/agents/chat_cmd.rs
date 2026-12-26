#![deny(unsafe_code)]
use super::{surface::*, *};
use serde_json::{Value, json};
pub const SPECS: &[Spec] = &[("rename", "!id !name", "id name")];
pub fn rename(p: Value) -> Result<Value> {
    let name = text(&p, "name")?;
    ensure!(
        name.len() <= 256 && !name.chars().any(char::is_control),
        "invalid name"
    );
    let id = link_cmd::reference(text(&p, "id")?, "id")?;
    rpc("vibe.pty.label", json!({"id":id,"name":name}))
}
