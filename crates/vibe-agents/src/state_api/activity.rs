#![deny(unsafe_code)]
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
const MAPS: [&str; 3] = [
    "acknowledgedAgentsByPaneKey",
    "activityClearedAtByPaneKey",
    "manuallyUnreadTurnsByPaneKey",
];
pub struct Activity {
    epoch: String,
    revision: u64,
    floor: u64,
    maps: [BTreeMap<String, (Option<u64>, u64)>; 3],
}
impl Activity {
    pub fn new() -> Result<Self, getrandom::Error> {
        let mut b = [0; 16];
        getrandom::fill(&mut b)?;
        b[6] = (b[6] & 15) | 64;
        b[8] = (b[8] & 63) | 128;
        let s = format!("{:032x}", u128::from_be_bytes(b));
        Ok(Self {
            epoch: format!(
                "{}-{}-{}-{}-{}",
                &s[..8],
                &s[8..12],
                &s[12..16],
                &s[16..20],
                &s[20..]
            ),
            revision: 0,
            floor: 0,
            maps: Default::default(),
        })
    }
    pub fn mark(
        &mut self,
        patch: &Value,
        open: &BTreeSet<String>,
        time: u64,
    ) -> Result<(), super::rpc::Code> {
        let mut updates = vec![];
        for (i, name) in MAPS.iter().enumerate() {
            if let Some(map) = patch[*name].as_object() {
                for (key, v) in map {
                    if matches!(key.as_str(), "__proto__" | "constructor" | "prototype") {
                        continue;
                    }
                    let n = if v.is_null() {
                        None
                    } else {
                        Some(v.as_u64().ok_or("invalid_argument")?.min(time))
                    };
                    updates.push((i, key, n));
                    if updates.len() > 1500 {
                        return Err("too_many_marks");
                    }
                }
            }
        }
        self.revision += 1;
        for (i, k, mut n) in updates {
            let map = &mut self.maps[i];
            if i == 0 && n.is_some() {
                n = n.max(map.get(k).and_then(|v| v.0))
            }
            map.insert(k.clone(), (n, self.revision));
        }
        for map in &mut self.maps {
            let mut live = map
                .iter()
                .filter_map(|(k, (t, r))| t.map(|t| (t, *r, k.clone())))
                .collect::<Vec<_>>();
            if live.len() > 500 {
                let mut count = live.len();
                live.sort();
                for (_, r, k) in live {
                    if r != self.revision && !open.contains(&k) {
                        map.insert(k, (None, self.revision));
                        count -= 1;
                        if count == 450 {
                            break;
                        }
                    }
                }
            }
            if map.len() > 6000 {
                map.retain(|_, (v, _)| v.is_some());
                self.floor = self.revision;
            }
        }
        Ok(())
    }
    pub fn marks(&self, epoch: &str, since: u64) -> Value {
        let mut v = json!({"epoch":self.epoch,"revision":self.revision});
        if epoch == self.epoch && since == self.revision {
            v["unchanged"] = true.into();
            return v;
        }
        let reset = epoch != self.epoch || since < self.floor || since > self.revision;
        v["reset"] = reset.into();
        v["marks"] = json!({});
        for (name, map) in MAPS.iter().zip(&self.maps) {
            for (k, (n, r)) in map {
                if if reset { n.is_some() } else { *r > since } {
                    v["marks"][*name][k] = json!(n);
                }
            }
        }
        v
    }
}
#[test]
fn catch_up() {
    let mut m = Activity::new().unwrap();
    m.mark(
        &json!({"acknowledgedAgentsByPaneKey":{"a":20}}),
        &Default::default(),
        10,
    )
    .unwrap();
    let full = m.marks("", 0);
    assert_eq!(full["marks"][MAPS[0]]["a"], 10);
    m.mark(
        &json!({"acknowledgedAgentsByPaneKey":{"a":null}}),
        &Default::default(),
        10,
    )
    .unwrap();
    assert_eq!(
        m.marks(&m.epoch, 1)["marks"][MAPS[0]].get("a"),
        Some(&Value::Null)
    );
}
