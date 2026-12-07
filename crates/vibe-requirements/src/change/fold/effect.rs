//! Apply native fold effects to private copies of the observed documents.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#OPERATION-CLASSES");

use super::super::{
    DocumentSet, Operation, OperationClass, freshness,
    model::{find_section, is_tombstone, split_address},
};
use super::input::IdentityPolicy;
use super::plan::TouchedUnit;
use progress_core::model::{Stage, State};
use std::collections::BTreeMap;
use vibe_specdoc::{
    doc::{Section, SpecDoc, StatusEl},
    unit_digest,
};

pub(super) struct Working {
    pub(super) documents: BTreeMap<String, SpecDoc>,
    renamed: BTreeMap<(String, String), String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum EffectError {
    TargetMissing,
    ParentMissing,
}
use EffectError::{ParentMissing, TargetMissing};

impl Working {
    pub(super) fn from_set(docs: &DocumentSet) -> Self {
        Self {
            documents: docs
                .documents
                .iter()
                .map(|(path, d)| (path.clone(), d.doc.clone()))
                .collect(),
            renamed: BTreeMap::new(),
        }
    }

    fn resolve(&self, address: &str) -> Option<(String, Option<String>)> {
        let (doc, id) = split_address(address)?;
        let id = id.map(|id| {
            self.renamed
                .get(&(doc.clone(), id.clone()))
                .cloned()
                .unwrap_or(id)
        });
        Some((doc, id))
    }

    #[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#OPERATION-ADD")]
    #[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#OPERATION-MOVE")]
    pub(super) fn apply(
        &mut self,
        op: &Operation,
        payload: Option<&Section>,
        policy: IdentityPolicy,
    ) -> Result<(), EffectError> {
        use OperationClass::*;
        let (path, id) = self.resolve(&op.target).ok_or(TargetMissing)?;
        let id = id.ok_or(TargetMissing)?;
        let parent = if matches!(op.class, Add | Move) {
            let (doc, parent) = self
                .resolve(op.parent.as_deref().ok_or(ParentMissing)?)
                .ok_or(ParentMissing)?;
            if doc != path {
                return Err(ParentMissing);
            }
            parent
        } else {
            None
        };
        let sections = &mut self.documents.get_mut(&path).ok_or(TargetMissing)?.sections;
        if op.class == Add {
            let payload = payload.ok_or(TargetMissing)?;
            children(sections, parent.as_deref())?.push(payload.clone());
            return Ok(());
        }
        let target_path = locate(sections, &id).ok_or(TargetMissing)?;
        let (index, ancestors) = target_path.split_last().ok_or(TargetMissing)?;
        let siblings = walk(sections, ancestors).ok_or(TargetMissing)?;
        let target = siblings
            .get_mut(*index)
            .filter(|s| !is_tombstone(s))
            .ok_or(TargetMissing)?;
        match op.class {
            AddDoc => return Err(TargetMissing),
            Add => unreachable!("add needs no existing target"),
            Replace => *target = freshness::replaced(target, payload.ok_or(TargetMissing)?),
            Retext => *target = freshness::retexted(target, payload.ok_or(TargetMissing)?),
            Remove => remove(target, op.reason.clone(), op.heir.clone()),
            Rename => {
                let key = op.to_key.as_deref().ok_or(TargetMissing)?;
                let (base, old) = op.target.split_once('#').ok_or(TargetMissing)?;
                let new_id = policy.renamed_id(key).ok_or(TargetMissing)?;
                let tombstone = rename(target, &new_id, format!("{base}#{new_id}"));
                if policy == IdentityPolicy::Title {
                    target.title = key.to_owned();
                    target.key = Some(key.to_owned());
                    for child in &mut target.sections {
                        if let Some(key) = &child.key
                            && let Ok(id) = vibe_specdoc::names::child_id(&new_id, key)
                        {
                            child.id = Some(id);
                        }
                    }
                }
                siblings.insert(index + 1, tombstone);
                self.renamed.insert((path, old.into()), new_id);
            }
            Move => {
                // Look up the destination after detaching: its old indices can shift.
                let moved = siblings.remove(*index);
                match children(sections, parent.as_deref()) {
                    Ok(destination) => destination.push(moved),
                    Err(err) => {
                        // Detaching never changes the path to the source's ancestors.
                        walk(sections, ancestors)
                            .ok_or(TargetMissing)?
                            .insert(*index, moved);
                        return Err(err);
                    }
                }
            }
        }
        Ok(())
    }

    pub(super) fn restore(&mut self, document: String, before: SpecDoc, op: &Operation) {
        if op.class == OperationClass::Rename
            && let Some((_, id)) = op.target.split_once('#')
        {
            // No other accepted operation can have the same original target.
            self.renamed.remove(&(document.clone(), id.to_owned()));
        }
        self.documents.insert(document, before);
    }

    /// Observe the effective section and its physical parent at this fold step.
    pub(super) fn snapshot(
        &self,
        address: &str,
        input: super::FoldInput<'_>,
    ) -> Option<(Section, Option<String>)> {
        let (document, id) = self.resolve(address)?;
        let id = id?;
        let base = address.split_once('#')?.0;
        let doc = self.documents.get(&document)?;
        let path = locate(&doc.sections, &id)?;
        let mut sections = &doc.sections;
        let mut parent = Some(base.to_owned());
        let (last, ancestors) = path.split_last()?;
        for &index in ancestors {
            let ancestor = sections.get(index)?;
            parent = ancestor.id.as_ref().map(|id| format!("{base}#{id}"));
            sections = &ancestor.sections;
        }
        let section = if input.policy == IdentityPolicy::Title
            && let Some(finish) = input.finish
        {
            // Normalize this pivot, not the document left by subsequent operations.
            let mut pivot = doc.clone();
            finish(&document, &mut pivot);
            find_section(&pivot.sections, &id)?.clone()
        } else {
            sections.get(*last)?.clone()
        };
        Some((section, parent))
    }

    // Report addresses are literal: a rename's old address names the tombstone.
    pub(super) fn final_unit(&self, address: &str) -> Option<TouchedUnit> {
        let (document, id) = split_address(address)?;
        let id = id?;
        let digest = unit_digest(find_section(&self.documents.get(&document)?.sections, &id)?);
        Some(TouchedUnit {
            document,
            id,
            digest,
        })
    }
}

fn locate(sections: &[Section], id: &str) -> Option<Vec<usize>> {
    fn search(sections: &[Section], id: &str, path: &mut Vec<usize>) -> bool {
        for (index, section) in sections.iter().enumerate() {
            path.push(index);
            if section.id.as_deref() == Some(id) || search(&section.sections, id, path) {
                return true;
            }
            path.pop();
        }
        false
    }
    let mut path = Vec::new();
    search(sections, id, &mut path).then_some(path)
}

fn walk<'a>(mut sections: &'a mut Vec<Section>, path: &[usize]) -> Option<&'a mut Vec<Section>> {
    for &index in path {
        sections = &mut sections.get_mut(index)?.sections;
    }
    Some(sections)
}

fn children<'a>(
    sections: &'a mut Vec<Section>,
    parent: Option<&str>,
) -> Result<&'a mut Vec<Section>, EffectError> {
    let Some(id) = parent else {
        return Ok(sections);
    };
    let path = locate(sections, id).ok_or(ParentMissing)?;
    let (index, ancestors) = path.split_last().ok_or(ParentMissing)?;
    let parent = walk(sections, ancestors)
        .and_then(|v| v.get_mut(*index))
        .filter(|s| !is_tombstone(s))
        .ok_or(ParentMissing)?;
    Ok(&mut parent.sections)
}

fn void(comment: Option<String>, r#ref: Option<String>) -> StatusEl {
    StatusEl {
        stage: Stage::Spec,
        state: State::Void,
        action: None,
        actionstage: None,
        audience: Vec::new(),
        comment,
        r#ref,
    }
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#OPERATION-REMOVE")]
fn remove(section: &mut Section, reason: Option<String>, heir: Option<String>) {
    section.blocks.clear();
    section.kind = None;
    section.label.clear();
    section.relations.clear();
    section.status = section.id.as_ref().map(|_| void(reason, heir));
    for child in &mut section.sections {
        if !is_tombstone(child) {
            remove(child, None, None);
        }
    }
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#OPERATION-RENAME")]
fn rename(section: &mut Section, key: &str, address: String) -> Section {
    let mut old = Section::default();
    old.title.clone_from(&section.title);
    old.id = section.id.replace(key.into());
    if section.key.is_some() {
        old.key = section.key.replace(key.into());
    }
    old.status = Some(void(None, Some(address)));
    old
}
