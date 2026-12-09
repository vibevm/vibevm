//! Reject ambiguous identities, dangling live edges, and invalid version metadata before writing.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY");
use super::{FamilyDocument, PendingKind, PendingPhase, TransferMode, invalid};
use crate::WtResult;
use serde::de::{Deserialize, Deserializer, Error, MapAccess, Visitor};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

pub(super) fn unique_map<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<BTreeMap<String, T>, D::Error> {
    struct Entries<T>(std::marker::PhantomData<T>);
    impl<'de, T: Deserialize<'de>> Visitor<'de> for Entries<T> {
        type Value = BTreeMap<String, T>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("unique family keys")
        }
        fn visit_map<A: MapAccess<'de>>(self, mut a: A) -> Result<Self::Value, A::Error> {
            let mut out = BTreeMap::new();
            while let Some((k, v)) = a.next_entry()? {
                if out.insert(k, v).is_some() {
                    return Err(A::Error::custom("duplicate family key"));
                }
            }
            Ok(out)
        }
    }
    d.deserialize_map(Entries(std::marker::PhantomData))
}

pub(super) fn number(s: &str) -> WtResult<u64> {
    s.strip_prefix("wt")
        .and_then(|n| n.parse::<u64>().ok())
        .filter(|n| format!("wt{n}") == s)
        .ok_or_else(|| invalid(format!("invalid family ID {s}")))
}
impl FamilyDocument {
    /// Check schema, version chain metadata, live graph, and reservations without modifying them.
    /// ```
    /// use vibe_wt::family::FamilyDocument;
    /// assert!(FamilyDocument::default().validate().is_ok());
    /// ```
    pub fn validate(&self) -> WtResult<()> {
        if self.schema != 1
            || self.next_id == 0
            || self.prev_sha256.is_some() != (self.revision > 1)
            || self.prev_sha256.as_ref().is_some_and(|s| {
                s.len() != 64
                    || !s
                        .bytes()
                        .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
            })
        {
            return Err(invalid("invalid family schema, revision hash, or next_id"));
        }
        let mut git_ids = BTreeSet::new();
        let mut paths = BTreeSet::new();
        let mut slots = BTreeSet::new();
        for (k, n) in &self.nodes {
            let idx = number(k)?;
            if k != &n.id
                || idx >= self.next_id
                || !git_ids.insert(&n.git_id)
                || !paths.insert(&n.path)
                || !slots.insert(n.rainbow_slot)
                || !Path::new(&n.path).is_absolute()
                || n.path.contains('\0')
            {
                return Err(invalid(format!(
                    "invalid or duplicate family identity: {k}"
                )));
            }
            if idx == 0 {
                if n.git_id != "primary"
                    || n.parent_id.is_some()
                    || n.transfer_mode != TransferMode::Root
                    || n.rainbow_slot != 0
                {
                    return Err(invalid("invalid primary identity"));
                }
            } else if !n.git_id.strip_prefix("worktrees/").is_some_and(|s| {
                !s.is_empty()
                    && s != "."
                    && s != ".."
                    && !s.contains(['/', '\0'])
                    && Path::new(s).file_name() == Some(s.as_ref())
            }) || n.transfer_mode == TransferMode::Root
                || n.rainbow_slot == 0
            {
                return Err(invalid("invalid linked git identity"));
            }
        }
        let mut checked = BTreeSet::new();
        for id in self.nodes.keys() {
            let mut chain = BTreeSet::new();
            let mut cursor = Some(id);
            while let Some(k) = cursor {
                if checked.contains(k) {
                    break;
                }
                if !chain.insert(k) {
                    return Err(invalid("cycle in family graph"));
                }
                cursor = self
                    .nodes
                    .get(k)
                    .ok_or_else(|| invalid(format!("missing parent {k}")))?
                    .parent_id
                    .as_ref();
            }
            checked.extend(chain);
        }
        let mut targets = BTreeSet::new();
        let mut branches = BTreeSet::new();
        for (k, p) in &self.pending {
            let idx = number(&p.node_id)?;
            if k != &p.op_id
                || k.is_empty()
                || idx == 0
                || idx >= self.next_id
                || !targets.insert(&p.node_id)
                || !Path::new(&p.expected_path).is_absolute()
            {
                return Err(invalid("invalid operation identity"));
            }
            if p.kind == PendingKind::Create {
                // The original parent can disappear externally while an intent is outstanding.
                let parent = p
                    .parent_id
                    .as_deref()
                    .ok_or_else(|| invalid("missing create parent"))?;
                if number(parent)? >= self.next_id
                    || parent == p.node_id
                    || self.nodes.contains_key(&p.node_id)
                    || p.phase == PendingPhase::Removing
                    || !paths.insert(&p.expected_path)
                    || !branches.insert(
                        p.expected_branch
                            .as_ref()
                            .ok_or_else(|| invalid("missing create branch"))?,
                    )
                    || p.expected_oid.is_none()
                {
                    return Err(invalid("invalid create reservation"));
                }
            } else if !self.nodes.contains_key(&p.node_id)
                || matches!(p.phase, PendingPhase::Added | PendingPhase::Transferring)
            {
                return Err(invalid("invalid remove reservation"));
            }
        }
        Ok(())
    }
    pub(super) fn allocate(&mut self) -> WtResult<(String, u64)> {
        let n = self.next_id;
        self.next_id = n
            .checked_add(1)
            .ok_or_else(|| invalid("family ID space exhausted"))?;
        Ok((format!("wt{n}"), n))
    }
}
