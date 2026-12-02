//! Contradictions within one change, judged against the documents before the fold.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-CONFLICTS");

use super::super::{DocumentSet, Operation, OperationClass, model::find_section};
use super::input::IdentityPolicy;
use std::collections::{BTreeMap, BTreeSet};

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-CONFLICTS")]
pub(super) fn conflicting(
    operations: &[Operation],
    docs: &DocumentSet,
    policy: IdentityPolicy,
) -> BTreeSet<String> {
    use OperationClass::*;
    let mut ids = BTreeSet::new();
    let mut targets: BTreeMap<&str, Vec<&Operation>> = BTreeMap::new();
    for op in operations {
        targets.entry(&op.target).or_default().push(op);
    }
    for group in targets.values().filter(|group| group.len() > 1) {
        ids.extend(group.iter().map(|op| op.id.clone()));
    }
    let inside = |child: &str, ancestor: &str| {
        let Some((document, id)) = child.split_once('#') else {
            return false;
        };
        ancestor
            .split_once('#')
            .is_some_and(|(other, _)| other == document)
            && docs
                .section(ancestor)
                .is_some_and(|section| find_section(&section.sections, id).is_some())
    };
    for op in operations {
        match op.class {
            Rename => {
                if let Some(((document, _), key)) = op
                    .target
                    .split_once('#')
                    .zip(op.to_key.as_deref().and_then(|key| policy.renamed_id(key)))
                    && let Some(group) = targets.get(format!("{document}#{key}").as_str())
                {
                    for add in group.iter().filter(|candidate| candidate.class == Add) {
                        ids.insert(op.id.clone());
                        ids.insert(add.id.clone());
                    }
                }
            }
            Remove => {
                for other in operations {
                    let touches_child = matches!(other.class, Replace | Retext | Rename | Move)
                        && inside(&other.target, &op.target);
                    let uses_parent = matches!(other.class, Add | Move)
                        && other.parent.as_deref().is_some_and(|parent| {
                            parent == op.target || inside(parent, &op.target)
                        });
                    if touches_child || uses_parent {
                        ids.insert(op.id.clone());
                        ids.insert(other.id.clone());
                    }
                }
            }
            Move if op
                .parent
                .as_deref()
                .is_some_and(|parent| parent == op.target || inside(parent, &op.target)) =>
            {
                ids.insert(op.id.clone());
            }
            _ => {}
        }
    }
    ids
}
