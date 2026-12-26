#![deny(unsafe_code)]
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Diff,
    Markdown,
}
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    Unstaged,
    Staged,
    Branch,
}
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Modified,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Comment {
    pub id: String,
    pub worktree_id: String,
    pub file_path: String,
    pub line_number: u32,
    pub start_line: Option<u32>,
    pub body: String,
    pub created_at: f64,
    pub updated_at: Option<f64>,
    pub sent_at: Option<f64>,
    pub selected_text: Option<String>,
    pub source: Option<Source>,
    pub side: Side,
    pub scope: Option<Scope>,
    pub old_path: Option<String>,
    pub diff_identity: Option<String>,
    pub unstaged_diff_content_id: Option<String>,
}
impl Comment {
    pub fn valid(&self) -> bool {
        [&self.id, &self.worktree_id, &self.file_path, &self.body]
            .iter()
            .all(|s| !s.trim().is_empty() && !s.contains('\0'))
            && self
                .start_line
                .is_none_or(|n| n > 0 && n <= self.line_number)
            && self.created_at.is_finite()
            && self.updated_at.is_none_or(f64::is_finite)
            && self.sent_at.is_none_or(f64::is_finite)
    }
    pub fn edit(&mut self, body: String, now: f64) -> bool {
        if body.trim().is_empty() || body.contains('\0') || !now.is_finite() {
            return false;
        }
        self.body = body;
        self.updated_at = Some(now);
        self.sent_at = None;
        true
    }
    pub fn matches(&self, b: &Self) -> bool {
        self.id == b.id
            && self.worktree_id == b.worktree_id
            && self.body == b.body
            && self.file_path == b.file_path
            && self.line_number == b.line_number
            && self.start_line == b.start_line
            && self.selected_text == b.selected_text
            && self.source == b.source
            && self.updated_at == b.updated_at
    }
}
pub type List = BTreeMap<String, Comment>;
pub fn parse(owner: &str, json: &[u8]) -> std::io::Result<List> {
    let mut list = List::new();
    for c in serde_json::from_slice::<Vec<Comment>>(json)? {
        if !c.valid() || c.worktree_id != owner || list.insert(c.id.clone(), c).is_some() {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
    }
    Ok(list)
}
/// Apply only the writer's delta. An uncertain previous save is compensated
/// only where the host still carries the attempted value, not a peer edit.
pub fn merge(base: &List, local: &List, host: &List, uncertain: Option<&List>) -> List {
    let mut result = host.clone();
    for id in base
        .keys()
        .chain(local.keys())
        .chain(uncertain.into_iter().flat_map(|x| x.keys()))
    {
        let old = base.get(id);
        let new = local.get(id);
        if old != new || uncertain.is_some_and(|u| u.get(id) != old && u.get(id) == host.get(id)) {
            match new {
                Some(c) => {
                    result.insert(id.clone(), c.clone());
                }
                None => {
                    result.remove(id);
                }
            }
        }
    }
    result
}
pub fn rollback(before: &List, failed: &List, current: &List) -> List {
    merge(before, before, current, Some(failed))
}
pub fn remap<T: Eq>(line: u32, before: &[T], after: &[T]) -> u32 {
    if line == 0 {
        return 0;
    }
    let prefix = before.iter().zip(after).take_while(|(a, b)| a == b).count();
    let suffix = before[prefix..]
        .iter()
        .rev()
        .zip(after[prefix..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let n = line as usize;
    if n > before.len() - suffix && n <= before.len() {
        (after.len() - (before.len() - n)) as u32
    } else {
        line.min(after.len().max(1) as u32)
    }
}
#[derive(Default)]
pub struct Drafts {
    pub active: Option<Comment>,
    pending: BTreeMap<u64, Comment>,
    failed: Option<Comment>,
    serial: u64,
    closed: bool,
}
impl Drafts {
    pub fn open(&mut self, draft: Comment) {
        self.closed = false;
        if self.active.is_none() {
            self.active = self.failed.take().or(Some(draft))
        }
    }
    pub fn refresh<T: Eq>(&mut self, before: &[T], after: &[T]) {
        for c in self
            .active
            .iter_mut()
            .chain(self.pending.values_mut())
            .chain(self.failed.iter_mut())
        {
            c.line_number = remap(c.line_number, before, after);
            c.start_line = c
                .start_line
                .map(|n| remap(n, before, after).min(c.line_number))
        }
    }
    pub fn submit(&mut self) -> Option<u64> {
        let draft = self.active.take()?;
        self.serial += 1;
        self.pending.insert(self.serial, draft);
        Some(self.serial)
    }
    pub fn complete(&mut self, id: u64, ok: bool) {
        if let Some(c) = self.pending.remove(&id)
            && !ok
            && !self.closed
        {
            if self.active.is_none() && id == self.serial {
                self.active = Some(c)
            } else {
                self.failed = Some(c)
            }
        }
    }
    pub fn close(&mut self) {
        self.closed = true;
        self.pending.clear()
    }
    pub fn cancel(&mut self) {
        self.close();
        self.active = None;
        self.failed = None
    }
}
