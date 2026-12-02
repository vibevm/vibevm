//! Project final would-write subtrees onto live requirement addresses.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-ADDRESSES");

use super::{FoldEvaluation, OperationOutcome};
use crate::change::{
    DocumentSet,
    model::{is_tombstone, split_address},
};
use std::collections::{BTreeMap, BTreeSet};
use vibe_specdoc::{
    doc::{Section, UnitKind},
    unit_digest,
};

#[derive(PartialEq, Eq, Clone, Copy)]
enum Ancestor<'a> {
    Anchor(&'a str),
    Unanchored(&'a str, usize),
}

#[derive(PartialEq, Eq)]
struct Live<'a> {
    digest: String,
    ancestors: Vec<Ancestor<'a>>,
}

type Index<'a> = BTreeMap<String, Live<'a>>;

fn index<'a>(
    base: &str,
    sections: &'a [Section],
    roots: &BTreeSet<&str>,
    in_scope: bool,
    ancestors: &mut Vec<Ancestor<'a>>,
    out: &mut Index<'a>,
) {
    let mut anonymous = BTreeMap::new();
    for section in sections {
        let id = section.id.as_deref();
        let scoped = in_scope || id.is_some_and(|id| roots.contains(id));
        if scoped
            && let Some(id) = id
            && section.kind == Some(UnitKind::Req)
            && !is_tombstone(section)
        {
            out.insert(
                format!("{base}#{id}"),
                Live {
                    digest: unit_digest(section),
                    ancestors: ancestors.clone(),
                },
            );
        }
        let ancestor = match id {
            Some(id) => Ancestor::Anchor(id),
            None => {
                let ordinal = anonymous.entry(section.title.as_str()).or_insert(0);
                *ordinal += 1;
                Ancestor::Unanchored(&section.title, *ordinal)
            }
        };
        ancestors.push(ancestor);
        index(base, &section.sections, roots, scoped, ancestors, out);
        ancestors.pop();
    }
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-087#REVIEW-ADDRESSES")]
pub(super) fn project(e: &mut FoldEvaluation, before: &DocumentSet) {
    let mut roots = BTreeMap::<_, BTreeSet<_>>::new();
    for row in &e.plan.operations {
        if row.outcome == OperationOutcome::Apply {
            for address in std::iter::once(&row.target).chain(&row.renamed_to) {
                if let Some((base, id)) = address.split_once('#') {
                    roots.entry(base).or_default().insert(id);
                }
            }
        }
    }
    let mut affected = BTreeSet::new();
    let mut new = BTreeSet::new();
    for (base, roots) in roots {
        let Some((path, _)) = split_address(base) else {
            continue;
        };
        let mut old = Index::new();
        let mut now = Index::new();
        if let Some(doc) = before.get(&path) {
            index(
                base,
                &doc.doc.sections,
                &roots,
                false,
                &mut Vec::new(),
                &mut old,
            );
        }
        if let Some(doc) = e.documents.get(&path) {
            index(
                base,
                &doc.sections,
                &roots,
                false,
                &mut Vec::new(),
                &mut now,
            );
        }
        for (addr, prev) in &old {
            if now.get(addr) != Some(prev) {
                affected.insert(addr.clone());
            }
        }
        for addr in now.into_keys() {
            if old.contains_key(&addr) {
                continue;
            }
            // A replacement may relocate an existing requirement into this subtree.
            if before
                .live_unit(&addr)
                .is_some_and(|s| s.kind == Some(UnitKind::Req))
            {
                affected.insert(addr);
            } else {
                new.insert(addr);
            }
        }
    }
    e.affected_addresses = affected.into_iter().collect();
    e.new_addresses = new.into_iter().collect();
}
