//! Physical checkout identity and logical branch state are independent.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-FAMILY");
use super::{FamilyNode, TransferMode};
use serde::{Deserialize, Serialize};

/// Current family format.
/// ```
/// assert_eq!(vibe_wt::family::FAMILY_SCHEMA_VERSION, 2);
/// ```
pub const FAMILY_SCHEMA_VERSION: u32 = 2;
/// Canonical local branch key.
/// ```
/// assert_eq!(vibe_wt::family::local_branch_ref("topic"), "refs/heads/topic");
/// ```
pub fn local_branch_ref(short_name: &str) -> String {
    format!("refs/heads/{short_name}")
}
/// Display a canonical ref without its namespace.
/// ```
/// assert_eq!(vibe_wt::family::display_branch_name("refs/remotes/origin/a"), "origin/a");
/// ```
pub fn display_branch_name(value: &str) -> &str {
    value
        .strip_prefix("refs/heads/")
        .or_else(|| value.strip_prefix("refs/remotes/"))
        .unwrap_or(value)
}
/// Accept only full, nonzero, lowercase SHA-1 or SHA-256 object IDs.
/// ```
/// assert!(vibe_wt::family::is_valid_hex_oid(&"a".repeat(40)));
/// assert!(!vibe_wt::family::is_valid_hex_oid(&"0".repeat(40)));
/// ```
pub fn is_valid_hex_oid(s: &str) -> bool {
    matches!(s.len(), 40 | 64)
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        && !s.bytes().all(|b| b == b'0')
}
/// Observed checkout attachment, independent of historical creation anchors.
/// ```
/// use vibe_wt::family::PlaceAttachment;
/// assert_eq!(PlaceAttachment::Missing.attached_branch(), None);
/// ```
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum PlaceAttachment {
    Attached {
        branch: String,
    },
    Detached {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        oid: Option<String>,
    },
    Unborn {
        branch: String,
    },
    Missing,
}
impl PlaceAttachment {
    /// Only a live attached branch has an active home.
    /// ```
    /// use vibe_wt::family::PlaceAttachment;
    /// assert_eq!(PlaceAttachment::Unborn { branch: "main".into() }.attached_branch(), None);
    /// ```
    pub fn attached_branch(&self) -> Option<&str> {
        match self {
            Self::Attached { branch } => Some(branch),
            _ => None,
        }
    }
}
/// Last observed HEAD and optional reflog hint.
/// ```
/// use vibe_wt::family::HeadCursor;
/// let cursor: HeadCursor = serde_json::from_str("{}").unwrap();
/// assert!(cursor.head_oid.is_none());
/// ```
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeadCursor {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head_oid: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attached_branch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reflog_tip_entry: Option<String>,
}
/// Stable physical checkout identity.
/// ```
/// use vibe_wt::family::PlaceRecord;
/// fn identity(p: &PlaceRecord) -> &str { &p.id }
/// ```
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlaceRecord {
    pub id: String,
    pub reg_generation: u64,
    pub git_id: String,
    pub path: String,
    pub label: String,
    #[serde(deserialize_with = "Option::deserialize")]
    pub parent_place: Option<String>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub created_from_oid: Option<String>,
    pub transfer_mode: TransferMode,
    pub rainbow_slot: u64,
    #[serde(deserialize_with = "Option::deserialize")]
    pub reparented_from: Option<String>,
    pub attachment: PlaceAttachment,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head_cursor: Option<HeadCursor>,
    pub created_at_ms: u64,
}
/// Initial label prefers the branch, then the directory, then the ID.
/// ```
/// assert_eq!(vibe_wt::family::default_place_label("/repo/topic", None, "wt1"), "topic");
/// ```
pub fn default_place_label(path: &str, branch: Option<&str>, fallback_id: &str) -> String {
    branch
        .filter(|s| !s.is_empty())
        .or_else(|| {
            std::path::Path::new(path)
                .file_name()
                .and_then(|s| s.to_str())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or(fallback_id)
        .to_owned()
}
impl PlaceRecord {
    /// Render the place and its current branch without hiding a changed attachment.
    /// ```
    /// use vibe_wt::family::PlaceRecord;
    /// let render: fn(&PlaceRecord) -> String = PlaceRecord::display_coordinate;
    /// ```
    pub fn display_coordinate(&self) -> String {
        match &self.attachment {
            PlaceAttachment::Attached { branch } if self.label == *branch => self.label.clone(),
            PlaceAttachment::Attached { branch } => format!("{} : {}", self.label, branch),
            PlaceAttachment::Detached { oid: Some(oid) } => {
                format!("{} : @{}", self.label, &oid[..oid.len().min(7)])
            }
            PlaceAttachment::Detached { oid: None } => format!("{} : @detached", self.label),
            PlaceAttachment::Unborn { branch } if self.label == *branch => {
                format!("{} (unborn)", self.label)
            }
            PlaceAttachment::Unborn { branch } => format!("{} : {} (unborn)", self.label, branch),
            PlaceAttachment::Missing => format!("{} : (missing)", self.label),
        }
    }
    /// Compatibility projection for existing family consumers.
    /// ```
    /// use vibe_wt::family::{PlaceRecord, FamilyNode};
    /// let project: fn(&PlaceRecord) -> FamilyNode = PlaceRecord::to_legacy_node;
    /// ```
    pub fn to_legacy_node(&self) -> FamilyNode {
        FamilyNode {
            id: self.id.clone(),
            parent_id: self.parent_place.clone(),
            git_id: self.git_id.clone(),
            path: self.path.clone(),
            branch: self.attachment.attached_branch().map(str::to_owned),
            created_from_oid: self.created_from_oid.clone(),
            transfer_mode: self.transfer_mode,
            rainbow_slot: self.rainbow_slot,
            reparented_from: self.reparented_from.clone(),
            created_at_ms: self.created_at_ms,
        }
    }
    pub(super) fn from_node(
        n: &FamilyNode,
        attachment: PlaceAttachment,
        head_cursor: Option<HeadCursor>,
    ) -> Self {
        Self {
            id: n.id.clone(),
            reg_generation: 1,
            git_id: n.git_id.clone(),
            path: n.path.clone(),
            label: default_place_label(&n.path, n.branch.as_deref(), &n.id),
            parent_place: n.parent_id.clone(),
            created_from_oid: n.created_from_oid.clone(),
            transfer_mode: n.transfer_mode,
            rainbow_slot: n.rainbow_slot,
            reparented_from: n.reparented_from.clone(),
            attachment,
            head_cursor,
            created_at_ms: n.created_at_ms,
        }
    }
}
/// Evidence strength of a branch's fork frontier.
/// ```
/// assert_ne!(vibe_wt::family::ForkConfidence::Recorded, vibe_wt::family::ForkConfidence::Unknown);
/// ```
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ForkConfidence {
    Recorded,
    Inferred,
    Rewritten,
    Unknown,
}
/// Branch placement; deferred branches retain their lineage and shelf.
/// ```
/// use vibe_wt::family::BranchHome;
/// assert_eq!(serde_json::to_value(BranchHome::Shelved).unwrap()["state"], "shelved");
/// ```
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum BranchHome {
    Active { place_id: String },
    Deferred { place_id: String },
    Shelved,
    RemoteOnly { remote_ref: String },
}
/// Cached PR evidence never grants authority for a different tip.
/// ```
/// use vibe_wt::family::PullRequestObservation;
/// fn state(p: &PullRequestObservation) -> &str { &p.state }
/// ```
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PullRequestObservation {
    pub number: u64,
    pub state: String,
    pub head_oid: String,
    pub base_ref: String,
    pub observed_at_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
}
impl PullRequestObservation {
    /// Closure must match the tip and freshness window and have no observation error.
    /// ```
    /// use vibe_wt::family::PullRequestObservation;
    /// let p = PullRequestObservation { number: 1, state: "closed".into(), head_oid: "a".repeat(40), base_ref: "main".into(), observed_at_ms: 10, last_error: None };
    /// assert!(p.is_confirmed_closed_for_tip(Some(&p.head_oid), 5, 15));
    /// ```
    pub fn is_confirmed_closed_for_tip(
        &self,
        current_tip: Option<&str>,
        max_age_ms: u64,
        now_ms: u64,
    ) -> bool {
        matches!(self.state.as_str(), "closed" | "merged")
            && self.last_error.is_none()
            && current_tip.is_some_and(|t| t == self.head_oid)
            && now_ms.saturating_sub(self.observed_at_ms) <= max_age_ms
    }
}
/// Locally observed remote ref and independently cached PR.
/// ```
/// use vibe_wt::family::RemoteObservation;
/// let r: RemoteObservation = serde_json::from_str(r#"{"observed_at_ms":0}"#).unwrap();
/// assert!(r.tracking_ref.is_none());
/// ```
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemoteObservation {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tracking_ref: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_oid: Option<String>,
    pub observed_at_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pull_request: Option<PullRequestObservation>,
}
/// Logical branch keyed by full ref, never by an ambiguous display name.
/// ```
/// use vibe_wt::family::BranchRecord;
/// fn key(b: &BranchRecord) -> &str { &b.full_ref }
/// ```
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BranchRecord {
    pub full_ref: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_tip: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logical_parent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merge_target: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fork_frontier: Vec<String>,
    pub fork_confidence: ForkConfidence,
    pub home: BranchHome,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shelf_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_cache: Option<RemoteObservation>,
    pub updated_at_ms: u64,
}
impl BranchRecord {
    pub(super) fn observed(
        full_ref: String,
        last_tip: Option<String>,
        home: BranchHome,
        updated_at_ms: u64,
    ) -> Self {
        Self {
            name: display_branch_name(&full_ref).into(),
            full_ref,
            last_tip,
            logical_parent: None,
            merge_target: None,
            fork_frontier: vec![],
            fork_confidence: ForkConfidence::Unknown,
            home,
            shelf_id: None,
            remote_cache: None,
            updated_at_ms,
        }
    }
}
