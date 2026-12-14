//! Git supplies membership. A family edge exists only between two unambiguous live nodes.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-WORKTREES");
use super::*;
use std::{collections::HashMap, path::Path};

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) struct SelectionKey {
    pub common: Option<PathBuf>,
    pub family_id: Option<String>,
    pub path: PathBuf,
}
#[derive(Default)]
pub(super) struct Node {
    pub key: SelectionKey,
    pub label: String,
    pub place_label: String,
    pub branch: Option<String>,
    pub head: Option<String>,
    pub detached: bool,
    pub pin: Option<std::sync::Arc<vibe_safefs::Project>>,
    pub primary: bool,
    pub slot: u64,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    pub live_descendant_count: usize,
}
#[derive(Default)]
pub(super) struct WorktreeModel {
    pub common: Option<PathBuf>,
    pub nodes: Vec<Node>,
    pub roots: Vec<usize>,
    pub warning: Option<String>,
}
impl WorktreeModel {
    pub fn join(snapshot: dir_prober::WorktreeInventorySnapshot) -> Self {
        // The live overlay may repair a stale registration's path. Such a repair
        // supplies display coordinates, not evidence authorizing a family edge.
        // FamilyStore::read also applies migration/live-coordinate normalization;
        // retain the authored path evidence before that projection instead.
        let recorded: Option<serde_json::Value> =
            std::fs::read(snapshot.common_dir.join("vwt/family.json"))
                .ok()
                .and_then(|bytes| serde_json::from_slice(&bytes).ok());
        let mut model = Self {
            common: Some(snapshot.common_dir),
            warning: snapshot
                .family_error
                .map(|e| format!("Family unavailable: {}", repos::safe_text(&e))),
            ..Self::default()
        };
        let mut evidence = HashMap::new();
        if let Some(doc) = &snapshot.family {
            for (id, node) in &doc.nodes {
                // Duplicate path claims are not a basis for a parent or comparison.
                evidence
                    .entry(Path::new(&node.path))
                    .and_modify(|v| *v = None)
                    .or_insert(Some((id, node)));
            }
        }
        let mut links = Vec::new();
        for row in snapshot.rows {
            let record = evidence
                .get(vibe_wt::strip_verbatim_prefix(&row.path).as_path())
                .copied()
                .flatten();
            let branch = if row.is_detached {
                row.head.as_ref().map_or_else(
                    || "detached".into(),
                    |oid| format!("detached @{}", oid.chars().take(7).collect::<String>()),
                )
            } else {
                row.branch.clone().unwrap_or_default()
            };
            let key = SelectionKey {
                common: model.common.clone(),
                family_id: record.map(|(id, _)| id.to_string()),
                path: row.path,
            };
            let name = key
                .path
                .file_name()
                .unwrap_or(key.path.as_os_str())
                .to_string_lossy();
            let label = repos::safe_text(&format!(
                "{name} {branch}{}",
                if row.is_locked { " [locked]" } else { "" }
            ));
            links.push((
                Node {
                    pin: vibe_safefs::Project::open(&key.path)
                        .ok()
                        .map(std::sync::Arc::new),
                    place_label: repos::safe_text(
                        &snapshot
                            .family
                            .as_ref()
                            .and_then(|d| {
                                d.places.values().find(|p| Path::new(&p.path) == key.path)
                            })
                            .map_or_else(|| name.to_string(), |p| p.label.clone()),
                    ),
                    branch: row.branch,
                    head: row.head,
                    detached: row.is_detached,
                    key,
                    label,
                    primary: row.is_primary,
                    slot: record.map_or(0, |(_, n)| n.rainbow_slot),
                    ..Default::default()
                },
                record.and_then(|(_, n)| n.parent_id.clone()),
            ));
        }
        links.sort_by(|a, b| a.0.key.cmp(&b.0.key));
        let ids: HashMap<_, _> = links
            .iter()
            .enumerate()
            .filter_map(|(i, (n, _))| Some((n.key.family_id.clone()?, i)))
            .collect();
        for (mut node, parent) in links {
            node.parent = parent.as_ref().and_then(|id| ids.get(id)).copied();
            if let Some(parent_id) = &parent {
                let recorded_parent = recorded.as_ref().and_then(|d| {
                    d.get("places")
                        .or_else(|| d.get("nodes"))?
                        .get(parent_id)?
                        .get("path")?
                        .as_str()
                });
                let live_parent = snapshot
                    .family
                    .as_ref()
                    .and_then(|d| d.nodes.get(parent_id));
                // Modern stores need not have the legacy JSON input. Reject a
                // contradictory recorded path, not absence of that legacy file.
                if matches!((recorded_parent, live_parent), (Some(old), Some(live)) if old != live.path)
                {
                    node.parent = None;
                }
            }
            if parent.is_some() && node.parent.is_none() {
                model
                    .warning
                    .get_or_insert_with(|| "Family incomplete: parent is not live".into());
            }
            if node.key.family_id.is_none() {
                node.slot = model.nodes.len() as u64;
            }
            model.nodes.push(node);
        }
        model.finish();
        model
    }
    pub(super) fn finish(&mut self) {
        // Each node changes white -> grey -> black once. Cut the back edge before constructing children.
        let mut marks = vec![0u8; self.nodes.len()];
        for start in 0..self.nodes.len() {
            let mut chain = Vec::new();
            let mut next = Some(start);
            while let Some(i) = next {
                if marks[i] != 0 {
                    break;
                }
                marks[i] = 1;
                chain.push(i);
                next = self.nodes[i].parent;
                if next.is_some_and(|p| marks[p] == 1) {
                    self.nodes[i].parent = None;
                    self.warning
                        .get_or_insert_with(|| "Family incomplete: cycle ignored".into());
                    break;
                }
            }
            for i in chain {
                marks[i] = 2;
            }
        }
        for i in 0..self.nodes.len() {
            if let Some(p) = self.nodes[i].parent {
                self.nodes[p].children.push(i);
            } else {
                self.roots.push(i);
            }
        }
        let mut stack = self.roots.clone();
        let mut order = Vec::new();
        while let Some(i) = stack.pop() {
            order.push(i);
            stack.extend(&self.nodes[i].children);
        }
        for i in order.into_iter().rev() {
            if let Some(p) = self.nodes[i].parent {
                self.nodes[p].live_descendant_count += 1 + self.nodes[i].live_descendant_count;
            }
        }
    }
    pub fn resolve(&self, key: &SelectionKey) -> Option<usize> {
        (key.common == self.common)
            .then(|| {
                self.nodes
                    .iter()
                    .position(|n| n.key == *key)
                    .or_else(|| self.nodes.iter().position(|n| n.key.path == key.path))
                    .or_else(|| {
                        self.nodes.iter().position(|n| {
                            key.family_id.is_some() && n.key.family_id == key.family_id
                        })
                    })
            })
            .flatten()
    }
    pub fn compare_target(&self, path: &Path) -> Result<PathBuf> {
        let n = self
            .nodes
            .iter()
            .find(|n| n.key.path == path)
            .ok_or_else(|| anyhow::anyhow!("Selected worktree is not live"))?;
        n.parent
            .and_then(|i| self.nodes.get(i))
            .or_else(|| self.nodes.iter().find(|n| n.primary))
            .filter(|n| n.key.path != path)
            .map(|n| n.key.path.clone())
            .ok_or_else(|| anyhow::anyhow!("No verified distinct parent or primary checkout"))
    }
}
