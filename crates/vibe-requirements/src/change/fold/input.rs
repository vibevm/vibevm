//! What a fold reads of a change, whatever its storage form (PROP-080
//! CHANGE-MODEL), and the identity policy of the units it targets (PROP-079).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#OPERATION-RENAME");

use vibe_core::manifest::change::Operation;
use vibe_specdoc::doc::SpecDoc;

use crate::change::{ChangeModel, DialectChange, PayloadUnit};

/// The identity policy of the units a change targets: `Identity` for native
/// documents, `Title` for the lowered documents of a dialect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdentityPolicy {
    /// The new id of a rename is `to_key`, which must match `[A-Za-z][A-Za-z0-9_-]*`.
    Identity,
    /// The new id of a rename is `encode_title(to_key)`; its children take `child_id(new id, key)`.
    Title,
}

impl IdentityPolicy {
    /// The id a rename to `to_key` gives, or `None` when `to_key` gives no valid id.
    #[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#OPERATION-RENAME")]
    pub fn renamed_id(self, to_key: &str) -> Option<String> {
        match self {
            IdentityPolicy::Identity => is_identity(to_key).then(|| to_key.to_string()),
            IdentityPolicy::Title => vibe_specdoc::names::encode_title(to_key).ok(),
        }
    }
}

/// `[A-Za-z][A-Za-z0-9_-]*`.
fn is_identity(id: &str) -> bool {
    let mut chars = id.chars();
    chars
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

type Finish<'a> = dyn Fn(&str, &mut SpecDoc) + 'a;

/// What a fold reads of one change: its id, its operations, the units they
/// bring, the identity policy of their targets, and an optional last touch
/// of the planned documents.
#[derive(Clone, Copy)]
pub struct FoldInput<'a> {
    pub id: &'a str,
    pub operations: &'a [Operation],
    pub payload: &'a [PayloadUnit],
    pub policy: IdentityPolicy,
    /// Runs once on every planned document that an operation names, with its
    /// key, after the operations are applied and before any planned digest
    /// is taken; `None` for a native change. A dialect fold puts the
    /// tombstones of its edition in place with it (POLY-WRITEBACK-APPLY-2),
    /// so the digests the plan returns are final.
    pub finish: Option<&'a Finish<'a>>,
}

impl<'a> FoldInput<'a> {
    /// A native change: its units follow the identity policy.
    pub fn native(model: &'a ChangeModel) -> Self {
        FoldInput {
            id: &model.id,
            operations: &model.operations,
            payload: &model.payload,
            policy: IdentityPolicy::Identity,
            finish: None,
        }
    }

    /// A dialect change: every edition of this campaign uses the title
    /// policy; the fold of the edition sets `finish`.
    pub fn dialect(change: &'a DialectChange) -> Self {
        FoldInput {
            id: &change.id,
            operations: &change.operations,
            payload: &change.payload,
            policy: IdentityPolicy::Title,
            finish: None,
        }
    }

    /// The unit an operation brings.
    pub fn payload_of(&self, operation: &str) -> Option<&'a PayloadUnit> {
        self.payload.iter().find(|unit| unit.operation == operation)
    }

    /// The new id of a rename, by the policy; `None` for every other class.
    pub fn new_id(&self, operation: &Operation) -> Option<String> {
        operation
            .to_key
            .as_deref()
            .and_then(|key| self.policy.renamed_id(key))
    }
}
