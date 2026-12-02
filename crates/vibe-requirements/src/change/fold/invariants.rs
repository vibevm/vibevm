//! Fold step 6: child accounting and the unit rules of the result (PROP-080).
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#CHILD-ACCOUNTING");

use crate::change::{DocumentForm, model::is_tombstone};
use std::collections::BTreeSet;
use vibe_specdoc::{
    UnitRule, UnitRuleViolation,
    doc::{Section, SpecDoc},
    unit_rule_violations,
};

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#CHILD-ACCOUNTING")]
pub(super) fn unaccounted(
    old: &Section,
    payload: &Section,
    document: &str,
    removed: &BTreeSet<(String, String)>,
) -> Vec<String> {
    let mut missing = Vec::new();
    for child in &old.sections {
        let Some(id) = &child.id else { continue };
        if is_tombstone(child) || removed.contains(&(document.to_owned(), id.clone())) {
            continue;
        }
        let name = child.key.as_ref().unwrap_or(id);
        if let Some(replacement) = payload
            .sections
            .iter()
            .find(|c| c.key.as_ref().or(c.id.as_ref()) == Some(name))
        {
            missing.extend(unaccounted(child, replacement, document, removed));
        } else {
            missing.push(name.clone());
        }
    }
    missing
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-UNIT-RULES")]
pub(super) fn new_violations(before: &SpecDoc, after: &SpecDoc) -> Vec<UnitRuleViolation> {
    let known: BTreeSet<_> = unit_rule_violations(before)
        .into_iter()
        .map(|v| v.message)
        .collect();
    unit_rule_violations(after)
        .into_iter()
        .filter(|v| !known.contains(&v.message))
        .collect()
}

pub(super) fn reads_back(doc: &SpecDoc, form: DocumentForm) -> bool {
    match form {
        DocumentForm::Xml => vibe_specdoc::from_xml(&vibe_specdoc::to_xml(doc)).is_ok(),
        DocumentForm::Markdown => {
            vibe_specdoc::from_markdown(&vibe_specdoc::to_markdown(doc)).is_ok()
        }
    }
}

pub(super) fn rule_name(rule: &UnitRule) -> &'static str {
    match rule {
        UnitRule::ScenarioParent => "scenario-parent",
        UnitRule::ScenarioHasNoKindedUnit => "scenario-has-no-kinded-unit",
        UnitRule::PrincipleNotInReq => "principle-not-in-req",
        UnitRule::SiblingKeysDiffer => "sibling-keys-differ",
    }
}
