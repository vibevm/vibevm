#![deny(unsafe_code)]
use super::*;
use crate::{
    artifacts::{Grants, Scope as GrantScope},
    transfer::{
        Fragment, KarmanStore,
        presets::{Preset, Presets},
    },
};
#[derive(Default)]
pub(super) struct Transfers {
    grants: Grants,
    pub(super) pocket: KarmanStore,
    presets: Presets,
}
impl Transfers {
    pub(super) fn call(
        &mut self,
        method: &str,
        p: &Value,
        live: &BTreeMap<String, Entry>,
    ) -> Result<Value, Code> {
        let index = || {
            p["index"]
                .as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .ok_or("invalid_argument")
        };
        let text = || p["text"].as_str().ok_or("invalid_argument");
        match method {
            "karman.push" => {
                if p["secret"] == true {
                    return Err("forbidden");
                }
                let source = serde_json::from_value(p["provenance"].clone()).unwrap_or_default();
                let saved = self
                    .pocket
                    .capture(Fragment::output(text()?, None, source))
                    .map_err(|_| "invalid_argument")?;
                Ok(json!({"saved":saved}))
            }
            "karman.list" => {
                let mut rows = Vec::new();
                let mut budget = 512_000usize;
                for (i, f) in self.pocket.search(None, None, "").enumerate() {
                    let row = json!({"index":i,"text":f.text,"provenance":f.provenance});
                    let Some(left) = budget.checked_sub(row.to_string().len() + 1) else {
                        return Ok(json!({"items":rows,"overflow":true}));
                    };
                    rows.push(row);
                    budget = left;
                }
                Ok(json!({"items":rows,"overflow":false}))
            }
            "karman.delete" => Ok(json!({"removed":self.pocket.remove(index()?).is_some()})),
            "presets.upsert" | "karman.pin" => {
                let mut item: Preset =
                    serde_json::from_value(p["preset"].clone()).map_err(|_| "invalid_argument")?;
                if method == "karman.pin" {
                    item.text = self
                        .pocket
                        .search(None, None, "")
                        .nth(index()?)
                        .ok_or("invalid_argument")?
                        .text
                        .clone();
                }
                Ok(json!(
                    self.presets.upsert(item).map_err(|_| "invalid_argument")?
                ))
            }
            "presets.delete" => {
                let origin =
                    serde_json::from_value(p["origin"].clone()).map_err(|_| "invalid_argument")?;
                let slot =
                    serde_json::from_value(p["slot"].clone()).map_err(|_| "invalid_argument")?;
                Ok(json!({"removed":self.presets.delete(origin,slot).is_some()}))
            }
            "presets.list" => {
                serde_json::from_slice(&self.presets.wire().map_err(|_| "invalid_argument")?)
                    .map_err(|_| "invalid_argument")
            }
            "artifacts.grant" | "artifacts.read" | "artifacts.write" => {
                let e = live
                    .get(p["id"].as_str().ok_or("invalid_argument")?)
                    .ok_or("pty_missing")?;
                let client = p["client"]
                    .as_str()
                    .filter(|s| !s.is_empty() && s.len() <= 128)
                    .ok_or("invalid_argument")?;
                let root = Path::new(e.row["cwd"].as_str().ok_or("invalid_argument")?)
                    .canonicalize()
                    .map_err(|_| "forbidden")?;
                let raw = p["path"].as_str().ok_or("invalid_argument")?;
                if raw.starts_with(['/', '\\'])
                    && raw.chars().nth(1).is_some_and(|c| matches!(c, '/' | '\\'))
                {
                    return Err("forbidden");
                }
                let path = root.join(raw).canonicalize().map_err(|_| "forbidden")?;
                if !path.starts_with(&root) {
                    return Err("forbidden");
                }
                let scope = GrantScope {
                    worktree: root,
                    client: Some(client.into()),
                    ssh: false,
                };
                let grant =
                    || serde_json::from_value(p["grant"].clone()).map_err(|_| "invalid_argument");
                if method == "artifacts.read" {
                    return self
                        .grants
                        .text(grant()?, &scope, &path, false)
                        .map(|s| json!({"text":s}))
                        .map_err(|_| "forbidden");
                }
                let info = if method == "artifacts.write" {
                    self.grants.write(grant()?, &scope, &path, text()?)
                } else {
                    self.grants.resolve(&scope, &path)
                }
                .map_err(|_| "forbidden")?;
                Ok(
                    json!({"grant":info.id,"bytes":info.bytes,"binary":info.binary,"directory":info.directory}),
                )
            }
            _ => Err("method_not_supported"),
        }
    }
}
