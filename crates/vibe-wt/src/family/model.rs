//! Schema v1. The pending map is intentionally separate from live edges.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY");
pub use super::places_branches::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// How a worktree entered the family.
/// ```
/// use vibe_wt::family::TransferMode;
/// assert_eq!(serde_json::to_string(&TransferMode::DirtyCopy).unwrap(), "\"dirty-copy\"");
/// ```
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TransferMode {
    Root,
    Discovered,
    DirtyCopy,
    CommitsOnly,
}

/// Kind of reserved operation.
/// ```
/// use vibe_wt::family::PendingKind;
/// assert_ne!(PendingKind::Create, PendingKind::Remove);
/// ```
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PendingKind {
    Create,
    Remove,
    ReparentRemove,
}

/// Durable checkpoint; a partial operation is never evidence of success.
/// ```
/// use vibe_wt::family::PendingPhase;
/// assert_ne!(PendingPhase::Reserved, PendingPhase::Partial);
/// ```
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PendingPhase {
    Reserved,
    Added,
    Transferring,
    Removing,
    Partial,
}

/// One live worktree, keyed by its never-reused family ID.
/// ```
/// use vibe_wt::family::FamilyNode;
/// fn identity(node: &FamilyNode) -> (&str, u64) { (&node.id, node.rainbow_slot) }
/// ```
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FamilyNode {
    pub id: String,
    #[serde(deserialize_with = "Option::deserialize")]
    pub parent_id: Option<String>,
    pub git_id: String,
    pub path: String,
    #[serde(deserialize_with = "Option::deserialize")]
    pub branch: Option<String>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub created_from_oid: Option<String>,
    pub transfer_mode: TransferMode,
    pub rainbow_slot: u64,
    #[serde(deserialize_with = "Option::deserialize")]
    pub reparented_from: Option<String>,
    pub created_at_ms: u64,
}

/// Intent retained across process exits; not a new live node or edge.
/// ```
/// use vibe_wt::family::{PendingOp, PendingPhase};
/// fn needs_inspection(op: &PendingOp) -> bool { op.phase == PendingPhase::Partial }
/// ```
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PendingOp {
    pub op_id: String,
    pub kind: PendingKind,
    pub node_id: String,
    #[serde(deserialize_with = "Option::deserialize")]
    pub parent_id: Option<String>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub expected_branch: Option<String>,
    pub expected_path: String,
    #[serde(deserialize_with = "Option::deserialize")]
    pub expected_oid: Option<String>,
    pub phase: PendingPhase,
    pub created_at_ms: u64,
}

/// A single committed version (or the virtual empty document before genesis).
/// ```
/// use vibe_wt::family::FamilyDocument;
/// assert_eq!(FamilyDocument::default().revision, 0);
/// ```
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FamilyDocument {
    pub schema: u32,
    pub revision: u64,
    #[serde(deserialize_with = "Option::deserialize")]
    pub prev_sha256: Option<String>,
    pub next_id: u64,
    #[serde(default, deserialize_with = "super::validate::unique_map")]
    pub places: BTreeMap<String, PlaceRecord>,
    #[serde(default, deserialize_with = "super::validate::unique_map")]
    pub branches: BTreeMap<String, BranchRecord>,
    #[serde(deserialize_with = "super::validate::unique_map")]
    pub nodes: BTreeMap<String, FamilyNode>,
    #[serde(deserialize_with = "super::validate::unique_map")]
    pub pending: BTreeMap<String, PendingOp>,
}
impl Default for FamilyDocument {
    fn default() -> Self {
        Self {
            schema: FAMILY_SCHEMA_VERSION,
            revision: 0,
            prev_sha256: None,
            next_id: 1,
            places: BTreeMap::new(),
            branches: BTreeMap::new(),
            nodes: BTreeMap::new(),
            pending: BTreeMap::new(),
        }
    }
}

impl FamilyDocument {
    /// Rebuild the legacy view from the authoritative physical places.
    /// ```
    /// let mut d = vibe_wt::family::FamilyDocument::default();
    /// d.sync_legacy_nodes();
    /// assert!(d.nodes.is_empty());
    /// ```
    pub fn sync_legacy_nodes(&mut self) {
        self.nodes = self
            .places
            .iter()
            .map(|(id, p)| (id.clone(), p.to_legacy_node()))
            .collect();
    }
}

/// Selector syntax used by family query callers; bare selectors require unambiguous resolution.
/// ```
/// use vibe_wt::family::FamilySelector;
/// assert_eq!(FamilySelector::from("@"), FamilySelector::Current);
/// ```
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum FamilySelector {
    Current,
    Id(String),
    Branch(String),
    Path(String),
    Bare(String),
}
impl From<&str> for FamilySelector {
    fn from(value: &str) -> Self {
        match value.split_once(':') {
            Some(("id", s)) => Self::Id(s.into()),
            Some(("branch", s)) => Self::Branch(s.into()),
            Some(("path", s)) => Self::Path(s.into()),
            _ if value == "@" => Self::Current,
            _ => Self::Bare(value.into()),
        }
    }
}
