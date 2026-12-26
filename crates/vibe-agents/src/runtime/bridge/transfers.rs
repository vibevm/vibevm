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
    pub(super) root: Option<std::path::PathBuf>,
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
        let (_, _, presets) = load(root)?;
        self.transfers.root = Some(root.into());
        self.transfers.pocket = pocket;
        self.transfers.presets = presets;
        Ok(())
    }
}
fn settings_path(root: &Path) -> std::path::PathBuf {
    if root.ends_with("agents/state")
        && let Some(host) = root.parent().and_then(Path::parent)
    {
        return host.join("settings.toml");
    }
    if std::env::var_os("VIBE_AGENTS_STATE_DIR").as_deref() == Some(root.as_os_str())
        && let Some(host) = crate::sessions::history::host_dir()
    {
        return host.join("settings.toml");
    }
    root.join("settings.toml")
}

#[test]
fn bridge_opens_before_host_settings_exist() {
    if std::env::var_os("VIBE_TEST_FRESH_HOST").is_none() {
        let tmp = tempfile::tempdir().unwrap();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "runtime::bridge::transfers::bridge_opens_before_host_settings_exist",
            ])
            .env("VIBE_TEST_FRESH_HOST", "1")
            .env("VIBE_SETTINGS", tmp.path().join("host"))
            .env("VIBE_AGENTS_STATE_DIR", tmp.path())
            .current_dir(tmp.path())
            .status()
            .unwrap();
        assert!(status.success());
        assert!(tmp.path().join("host").is_dir());
        return;
    }
    let state = std::path::PathBuf::from(std::env::var_os("VIBE_AGENTS_STATE_DIR").unwrap());
    assert!(!state.join("host").exists());
    assert_eq!(settings_path(&state), state.join("host/settings.toml"));
    Bridge::new_with_state(&state, "owner", Limit::resolve(None).unwrap()).unwrap();
}

fn invalid(_: impl std::fmt::Debug) -> io::Error {
    io::ErrorKind::InvalidData.into()
}
fn load(root: &Path) -> io::Result<(std::fs::File, toml::Table, Presets)> {
    let path = settings_path(root);
    // A separate state directory can exist before the host settings directory.
    if let Some(parent) = path.parent() {
        if parent.is_symlink() {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        std::fs::create_dir_all(parent)?;
    }
    let guard = karman::lock(&path)?;
    let mut doc: toml::Table = match path.symlink_metadata() {
        Ok(m) if m.is_file() && m.len() <= 4 * 1024 * 1024 => {
            toml::from_str(&std::fs::read_to_string(&path)?).map_err(invalid)?
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Default::default(),
        Err(e) => return Err(e),
        _ => return Err(invalid(())),
    };
    let rows: Vec<Preset> = doc
        .get("agents")
        .and_then(|a| a.get("presets"))
        .cloned()
        .map(|v| v.try_into())
        .transpose()
        .map_err(invalid)?
        .unwrap_or_default();
    let mut presets = Presets::from_canonical(rows.clone()).map_err(invalid)?;
    let legacy = root.join("presets.json");
    if legacy.try_exists()? {
        let _legacy = karman::lock(&legacy)?;
        let old: Vec<Preset> = karman::read_rows(&legacy, LIST_LIMIT, 64)?;
        Presets::from_canonical(old.clone()).map_err(invalid)?;
        for item in old {
            if !rows
                .iter()
                .any(|r| r.origin == item.origin && r.slot == item.slot)
            {
                presets.upsert(item).map_err(invalid)?;
            }
        }
        save(&path, &mut doc, &presets)?;
        std::fs::remove_file(legacy)?;
    }
    Ok((guard, doc, presets))
}
fn save(path: &Path, doc: &mut toml::Table, presets: &Presets) -> io::Result<()> {
    if path.is_symlink() || path.metadata().is_ok_and(|m| m.permissions().readonly()) {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let rows: Vec<Preset> =
        serde_json::from_slice(&presets.wire().map_err(invalid)?).map_err(invalid)?;
    let agents = doc
        .entry("agents")
        .or_insert_with(|| toml::Value::Table(Default::default()))
        .as_table_mut()
        .ok_or_else(|| invalid(()))?;
    agents.insert(
        "presets".into(),
        toml::Value::try_from(rows).map_err(invalid)?,
    );
    let text = toml::to_string(doc).map_err(invalid)?;
    if text.len() > 4 * 1024 * 1024 {
        return Err(invalid(()));
    }
    karman::replace(path, text.as_bytes())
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
            let path = settings_path(root);
            let (_guard, mut doc, presets) = load(root).map_err(|_| "storage")?;
            self.presets = presets;
            let result = self.execute(method, p, live)?;
            if method != "presets.list" {
                save(&path, &mut doc, &self.presets).map_err(|_| "storage")?;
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

#[test]
fn preset_migration_preserves_settings_and_edits() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("agents/state");
    std::fs::create_dir_all(&root).unwrap();
    let path = dir.path().join("settings.toml");
    std::fs::write(&path, "[agents.general]\nflag=true").unwrap();
    let legacy = root.join("presets.json");
    let mut item = json!({"slot":"й","id":"example","label":"example","text":"test","scope":"global","kind":"agent_prompt","enter":false,"origin":"user"});
    std::fs::write(&legacy, json!([item]).to_string()).unwrap();
    let open = || Transfers {
        root: Some(root.clone()),
        ..Default::default()
    };
    let live = Default::default();
    assert_eq!(
        open().call("presets.list", &Value::Null, &live).unwrap(),
        json!([item])
    );
    assert!(!legacy.exists());
    item["text"] = json!("edited");
    open()
        .call("presets.upsert", &json!({"preset":item}), &live)
        .unwrap();
    assert_eq!(
        open().call("presets.list", &Value::Null, &live).unwrap(),
        json!([item])
    );
    let text = std::fs::read_to_string(path).unwrap();
    assert!(text.contains("[[agents.presets]]") && text.contains("flag = true"));
    assert!(!legacy.exists());
}
