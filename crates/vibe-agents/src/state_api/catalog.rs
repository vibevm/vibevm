#![deny(unsafe_code)]
use super::store::*;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, VecDeque};
fn hash(v: &Value) -> String {
    URL_SAFE_NO_PAD.encode(&Sha256::digest(v.to_string().as_bytes())[..24])
}
#[derive(Default)]
pub struct Catalog {
    history: VecDeque<(String, Vec<String>)>,
    previous: Vec<(Value, String)>,
}
impl Catalog {
    pub fn poll(&mut self, mut envelope: Value, after: Option<&str>, delta: bool) -> Result<Value> {
        let rows = envelope
            .get("worktrees")
            .and_then(Value::as_array)
            .ok_or(Error::Denied("missing worktrees"))?;
        let mut next = vec![];
        for (i, row) in rows.iter().enumerate() {
            let prior = self.previous.get(i).filter(|(r, _)| r == row).or_else(|| {
                self.previous
                    .iter()
                    .find(|(r, _)| r["worktreeId"] == row["worktreeId"] && r == row)
            });
            next.push((
                row.clone(),
                prior.map(|(_, h)| h.clone()).unwrap_or_else(|| hash(row)),
            ));
        }
        self.previous = next;
        let hashes = self
            .previous
            .iter()
            .map(|(_, h)| h.clone())
            .collect::<Vec<_>>();
        let mut identity = envelope.clone();
        identity["worktrees"] = json!(hashes);
        let id = hash(&identity);
        let base = self
            .history
            .iter()
            .find(|(k, _)| Some(k.as_str()) == after)
            .cloned();
        self.history.retain(|(k, _)| k != &id);
        self.history.push_front((id.clone(), hashes.clone()));
        self.history.truncate(16);
        if after == Some(id.as_str()) {
            return Ok(json!({"unchanged":true,"snapshotId":id}));
        }
        if delta && let Some((key, base)) = base {
            let changes = hashes
                .iter()
                .enumerate()
                .map(|(i, h)| {
                    base.iter()
                        .position(|v| v == h)
                        .map(Value::from)
                        .unwrap_or_else(|| rows[i].clone())
                })
                .collect();
            envelope.as_object_mut().unwrap().remove("worktrees");
            envelope["reused_rows"] = Value::Array(changes);
            envelope["prior_snapshot_id"] = key.into();
        }
        envelope["snapshotId"] = id.into();
        Ok(envelope)
    }
}
/// Keep unknown domains untouched. Use an explicit runtime decoder for versioned records.
pub struct Hydrated {
    pub data: BTreeMap<String, Value>,
    pub revision: u64,
    pub repairs_allowed: bool,
}
pub enum Record {
    Valid,
    Unreadable,
    Newer,
}
impl Hydrated {
    pub fn load(
        snapshot: &Snapshot,
        repairs_allowed: bool,
        decode: impl Fn(&Value) -> Record,
    ) -> Result<Self> {
        if !snapshot.damaged.is_empty() {
            return Err(Error::Denied("damaged profile"));
        }
        let mut data = BTreeMap::new();
        for (k, v) in &snapshot.sections {
            data.insert(k.clone(), serde_json::from_str::<Value>(v)?);
        }
        if snapshot.revision == 0 && data.is_empty() {
            data.insert("workspaces".into(), json!([{"id":"home"}]));
        }
        if let Some(settings) = data.get_mut("settings") {
            if let Some(dir) = settings["workspaceDir"].as_str() {
                settings["workspaceDir"] = dir.trim().into();
            }
            if let Some(history) = settings["recent_workspace_dirs"].as_array_mut() {
                history.retain(|x| {
                    x["path"].as_str().is_some_and(|p| !p.trim().is_empty())
                        && x["nested_workspaces"].is_boolean()
                })
            }
        }
        let mut groups: [Vec<Value>; 3] = Default::default();
        let names = ["bots", "bots_store_unreadable", "bots_schema_newer"];
        for name in names {
            if let Some(v) = data.remove(name) {
                let entries = match v {
                    Value::Array(a) => a,
                    v => vec![v],
                };
                for entry in entries {
                    groups[match decode(&entry) {
                        Record::Valid => 0,
                        Record::Unreadable => 1,
                        Record::Newer => 2,
                    }]
                    .push(entry);
                }
            }
        }
        for (k, entries) in names.into_iter().zip(groups) {
            if !entries.is_empty() {
                data.insert(k.into(), Value::Array(entries));
            }
        }
        Ok(Self {
            data,
            revision: snapshot.revision,
            repairs_allowed,
        })
    }
    pub fn prune(&mut self, time: u64, missing_local: impl Fn(&str, &Value) -> bool) -> usize {
        let mut removed = vec![];
        if let Some(map) = self
            .data
            .get_mut("wt_records")
            .and_then(Value::as_object_mut)
        {
            map.retain(|key, row| {
                let stale = row["lastActiveAt"]
                    .as_u64()
                    .is_some_and(|t| time.saturating_sub(t) > 30 * 86400000)
                    && missing_local(key, row);
                if stale {
                    removed.push(key.clone())
                }
                !stale
            });
        }
        if let Some(map) = self
            .data
            .get_mut("wt_ancestry_by_id")
            .and_then(Value::as_object_mut)
        {
            for k in &removed {
                map.remove(k);
            }
        }
        removed.len()
    }
}
#[test]
fn delta() -> Result<()> {
    let mut c = Catalog::default();
    let mut data = json!({"worktrees":[{"id":1},{"id":2}]});
    let s = c.poll(data.clone(), None, true)?;
    let id = s["snapshotId"].as_str();
    assert_eq!(c.poll(data.clone(), id, true)?["unchanged"], true);
    data["worktrees"].as_array_mut().unwrap().reverse();
    assert_eq!(c.poll(data, id, true)?["reused_rows"], json!([1, 0]));
    Ok(())
}
