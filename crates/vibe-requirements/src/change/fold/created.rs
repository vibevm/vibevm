//! A title match alone must never authorize adding children to an occupied file.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-TARGET-STATE");
use super::{FoldInput, effect::Working, plan::fold_order};
use crate::change::{
    DocumentSet, Operation, OperationClass,
    model::{creation_path, split_address},
};
use vibe_specdoc::doc::{SpecDoc, Title};

pub(crate) fn created_matches(op: &Operation, input: FoldInput<'_>, docs: &DocumentSet) -> bool {
    let Some((key, None)) = split_address(&op.target) else {
        return false;
    };
    let (Some(actual), Some(payload)) = (docs.get(&key), input.payload_of(&op.id)) else {
        return false;
    };
    if creation_path(&key).ok().as_ref() != Some(&actual.path) {
        return false;
    }
    let mut working = Working::from_set(&DocumentSet::default());
    working.documents.insert(
        key.clone(),
        SpecDoc {
            title: Some(Title {
                text: payload.section.title.clone(),
                id: None,
            }),
            ..Default::default()
        },
    );
    for child in fold_order(input.operations).into_iter().filter(|other| {
        other.id != op.id && split_address(&other.target).is_some_and(|(d, _)| d == key)
    }) {
        if child.class != OperationClass::Add
            || working
                .apply(
                    child,
                    input.payload_of(&child.id).map(|p| &p.section),
                    input.policy,
                )
                .is_err()
        {
            return false;
        }
    }
    working.documents.get(&key).is_some_and(|doc| {
        doc == &actual.doc && vibe_specdoc::to_xml(doc).as_bytes() == actual.bytes
    })
}
