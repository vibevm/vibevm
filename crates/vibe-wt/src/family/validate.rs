//! Reject ambiguous identities, dangling live edges, and invalid version metadata before writing.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY");
use super::{FamilyDocument, PendingKind, PendingPhase, TransferMode, invalid, *};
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
        if !matches!(self.schema, 1 | 2)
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
        if self.schema == 1 && (!self.places.is_empty() || !self.branches.is_empty()) {
            return Err(invalid("schema 1 has v2 collections"));
        }
        if self.schema == 2 {
            validate_places_branches(self)?;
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

fn short_branch(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with("refs/")
        && !s.chars().any(|c| c.is_control() || c.is_whitespace())
}
fn validate_places_branches(d: &FamilyDocument) -> WtResult<()> {
    if !d.places.is_empty()
        && d.nodes
            != d.places
                .iter()
                .map(|(k, p)| (k.clone(), p.to_legacy_node()))
                .collect()
    {
        return Err(invalid("legacy nodes differ from places"));
    }
    for (id, p) in &d.places {
        if id != &p.id
            || p.reg_generation == 0
            || p.label.trim().is_empty()
            || p.label.contains(['\0', '\n', '\r'])
        {
            return Err(invalid("invalid place identity or label"));
        }
        match &p.attachment {
            PlaceAttachment::Attached { branch } | PlaceAttachment::Unborn { branch }
                if !short_branch(branch) =>
            {
                return Err(invalid("invalid attached branch"));
            }
            PlaceAttachment::Detached { oid: Some(oid) } if !is_valid_hex_oid(oid) => {
                return Err(invalid("invalid detached OID"));
            }
            _ => (),
        }
        if let Some(c) = &p.head_cursor
            && (c.head_oid.as_deref().is_some_and(|o| !is_valid_hex_oid(o))
                || c.attached_branch
                    .as_deref()
                    .is_some_and(|b| !short_branch(b)))
        {
            return Err(invalid("invalid HEAD cursor"));
        }
        if let Some(branch) = p.attachment.attached_branch()
            && !d.branches.get(&local_branch_ref(branch)).is_some_and(|b| {
                b.home
                    == (BranchHome::Active {
                        place_id: id.clone(),
                    })
            })
        {
            return Err(invalid("attachment has no matching active home"));
        }
    }
    let mut active = BTreeSet::new();
    for (key, b) in &d.branches {
        let remote = matches!(b.home, BranchHome::RemoteOnly { .. });
        let prefix = if remote {
            "refs/remotes/"
        } else {
            "refs/heads/"
        };
        if key != &b.full_ref
            || key.strip_prefix(prefix) != Some(b.name.as_str())
            || !short_branch(&b.name)
            || b.last_tip.as_deref().is_some_and(|o| !is_valid_hex_oid(o))
            || b.fork_frontier.iter().any(|o| !is_valid_hex_oid(o))
            || b.shelf_id
                .as_deref()
                .is_some_and(|s| s.is_empty() || s.contains(['/', '\\', '\0', '\n', '\r']))
        {
            return Err(invalid("invalid branch ref, OID or shelf"));
        }
        match &b.home {
            BranchHome::Active { place_id } => {
                if !active.insert(place_id)
                    || !d
                        .places
                        .get(place_id)
                        .is_some_and(|p| p.attachment.attached_branch() == Some(&b.name))
                {
                    return Err(invalid("active home attachment mismatch"));
                }
            }
            BranchHome::Deferred { place_id } if !d.places.contains_key(place_id) => {
                return Err(invalid("missing deferred home"));
            }
            BranchHome::RemoteOnly { remote_ref }
                if remote_ref != key
                    || b.shelf_id.is_some()
                    || !b
                        .name
                        .split_once('/')
                        .is_some_and(|(r, n)| !r.is_empty() && !n.is_empty()) =>
            {
                return Err(invalid("invalid remote-only branch"));
            }
            _ => (),
        }
        for edge in [&b.logical_parent, &b.merge_target].into_iter().flatten() {
            if edge == key || !d.branches.contains_key(edge) {
                return Err(invalid("dangling or self branch edge"));
            }
        }
        if let Some(r) = &b.remote_cache {
            if r.remote_oid
                .as_deref()
                .is_some_and(|o| !is_valid_hex_oid(o))
            {
                return Err(invalid("invalid remote OID"));
            }
            if let Some(pr) = &r.pull_request
                && (pr.state.trim().is_empty()
                    || pr.base_ref.trim().is_empty()
                    || !is_valid_hex_oid(&pr.head_oid))
            {
                return Err(invalid("invalid PR observation"));
            }
        }
        let mut seen = BTreeSet::new();
        let mut cursor = Some(key);
        while let Some(k) = cursor {
            if !seen.insert(k) {
                return Err(invalid("cycle in branch graph"));
            }
            cursor = d.branches.get(k).and_then(|b| b.logical_parent.as_ref());
        }
    }
    Ok(())
}
