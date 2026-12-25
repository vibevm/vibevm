#![deny(unsafe_code)]
use super::*;
use crate::{
    artifacts::{Grants, Scope as GrantScope},
    transfer::{
        Fragment, KarmanStore, karman,
        presets::{LIST_LIMIT, Preset, Presets},
    },
};
#[derive(Default)]
pub(super) struct Transfers {
    root: Option<std::path::PathBuf>,
    grants: Grants,
    pub(super) pocket: KarmanStore,
    presets: Presets,
}
impl Bridge {
    pub fn configure_transfer_store(&mut self, root: &Path) -> io::Result<()> {
        if self.transfers.root.as_deref() == Some(root) {
            return Ok(());
        }
        let pocket = KarmanStore::open_persisted(root.join("karman.json"))?;
        let presets = load(&root.join("presets.json"))?;
        self.transfers.root = Some(root.into());
        self.transfers.pocket = pocket;
        self.transfers.presets = presets;
        Ok(())
    }
}
fn load(path: &Path) -> io::Result<Presets> {
    Presets::from_canonical(karman::read_rows(path, LIST_LIMIT, 64)?)
        .map_err(|_| io::ErrorKind::InvalidData.into())
}
impl Transfers {
    pub(super) fn call(
        &mut self,
        method: &str,
        p: &Value,
        live: &BTreeMap<String, Entry>,
    ) -> Result<Value, Code> {
        if matches!(method, "karman.list" | "karman.pin") {
            self.pocket.reload().map_err(|_| "storage")?;
        }
        if let Some(root) = &self.root
            && (method.starts_with("presets.") || method == "karman.pin")
        {
            let path = root.join("presets.json");
            let _guard = karman::lock(&path).map_err(|_| "storage")?;
            self.presets = load(&path).map_err(|_| "storage")?;
            let result = self.execute(method, p, live)?;
            if method != "presets.list" {
                karman::replace(&path, &self.presets.wire().map_err(|_| "storage")?)
                    .map_err(|_| "storage")?;
            }
            return Ok(result);
        }
        self.execute(method, p, live)
    }
    fn execute(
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
                    .capture_with_id(Fragment::output(text()?, None, source))
                    .map_err(|e| match e {
                        vibe_mux::clipboard::TextError::Unavailable => "storage",
                        _ => "invalid_argument",
                    })?;
                Ok(match saved {
                    Some(id) => json!({"saved":true,"id":id}),
                    None => json!({"saved":false}),
                })
            }
            "karman.list" => {
                let offset = p
                    .get("offset")
                    .map(|v| serde_json::from_value::<usize>(v.clone()))
                    .transpose()
                    .map_err(|_| "invalid_argument")?
                    .unwrap_or(0);
                let entries = self.pocket.entries();
                let total = entries.len();
                let mut rows = Vec::new();
                let mut budget = 512_000usize;
                for (i, e) in entries.iter().enumerate().skip(offset) {
                    let row = json!({"id":e.id,"index":i,"text":e.fragment.text,"provenance":e.fragment.provenance});
                    let size = row.to_string().len() + 1;
                    if size > budget && !rows.is_empty() {
                        break;
                    }
                    rows.push(row);
                    budget = budget.saturating_sub(size);
                }
                let next = offset + rows.len();
                Ok(json!({"items":rows,"overflow":next<total,"next_offset":next,"total":total}))
            }
            "karman.update_provenance" => {
                let id = p["id"].as_str().ok_or("invalid_argument")?;
                let patch = p
                    .get("provenance")
                    .unwrap_or(p)
                    .as_object()
                    .ok_or("invalid_argument")?;
                let mut valid = true;
                let updated = self
                    .pocket
                    .update_provenance(id, |source| {
                        let mut merged = json!(source);
                        for (k, v) in patch {
                            if k != "id" {
                                merged[k] = v.clone();
                            }
                        }
                        match serde_json::from_value(merged) {
                            Ok(new) => *source = new,
                            Err(_) => valid = false,
                        }
                    })
                    .map_err(|_| "storage")?;
                if !valid {
                    return Err("invalid_argument");
                }
                Ok(json!({"updated":updated}))
            }
            "karman.delete" => {
                let removed = match p.get("id") {
                    Some(v) => self
                        .pocket
                        .remove_by_id(v.as_str().ok_or("invalid_argument")?),
                    None => self.pocket.try_remove(index()?),
                }
                .map_err(|_| "storage")?;
                Ok(json!({"removed":removed.is_some()}))
            }
            "presets.upsert" | "karman.pin" => {
                let mut item: Preset =
                    serde_json::from_value(p["preset"].clone()).map_err(|_| "invalid_argument")?;
                if method == "karman.pin" {
                    let entries = self.pocket.entries();
                    item.text = match p.get("id") {
                        Some(v) => {
                            let id = v.as_str().ok_or("invalid_argument")?;
                            entries.iter().find(|e| e.id == id)
                        }
                        None => entries.get(index()?),
                    }
                    .ok_or("invalid_argument")?
                    .fragment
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

#[test]
fn preset_layers_survive_reconnect() {
    let dir = tempfile::tempdir().unwrap();
    let live = Default::default();
    let open = || Transfers {
        root: Some(dir.path().into()),
        ..Default::default()
    };
    let mut a = open();
    let mut b = open();
    for (store, origin) in [(&mut a, "user"), (&mut b, "project")] {
        store.call("presets.upsert",&json!({"preset":{"slot":"q","id":origin,"label":"example","text":"test","scope":"global","kind":"agent_prompt","enter":false,"origin":origin}}),&live).unwrap();
    }
    assert_eq!(
        open()
            .call("presets.list", &Value::Null, &live)
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        2
    );
    a.call(
        "presets.delete",
        &json!({"origin":"project","slot":"q"}),
        &live,
    )
    .unwrap();
    let rows = open().call("presets.list", &Value::Null, &live).unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 1);
    assert_eq!(rows[0]["id"], "user");
}

#[test]
fn oversized_first_item_advances_and_updates_only_by_id() {
    let mut t = Transfers::default();
    let live = Default::default();
    let mut call = |method, params| t.call(method, &params, &live).unwrap();
    let old = call("karman.push", json!({"text":"older"}));
    let large = call("karman.push", json!({"text":"x".repeat(520_000)}));
    let first = call("karman.list", json!({}));
    assert_eq!(first["items"][0]["id"], large["id"]);
    assert_eq!(first["next_offset"], 1);
    assert_eq!(first["overflow"], true);
    call(
        "karman.update_provenance",
        json!({"id":old["id"],"terminal_title":"older title"}),
    );
    let second = call("karman.list", json!({"offset":1}));
    assert_eq!(second["items"][0]["id"], old["id"]);
    assert_eq!(
        t.pocket.entries()[1]
            .fragment
            .provenance
            .terminal_title
            .as_deref(),
        Some("older title")
    );
}
