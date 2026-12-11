//! Resolve the shared title, section and fact namespace after edition lowering.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#UNIFIED-SPECDOC-IN-DIALECTS");

use crate::{Diagnostic, DialectFactOrigin, Severity, UnitOrigin, diagnostic::DUPLICATE_KEY};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use vibe_specdoc::doc::{Block, BlockNode, Relation, Section, SpecDoc, Unit, UnitKind};

const AUTHORED: &str = "\0brace-authored";

/// Mark brace-authored headings before validation. This private provenance
/// bit is consumed by the ledger, never serialized into a unit manifest.
pub fn mark_authored_section(origin: &mut UnitOrigin) {
    origin.attrs.insert(AUTHORED.into(), String::new());
}

enum Site<'a> {
    Title(&'a mut Option<String>),
    Section {
        id: &'a mut Option<String>,
        kind: &'a mut Option<UnitKind>,
        key: &'a mut Option<String>,
        labels: &'a mut Vec<String>,
        relations: &'a mut Vec<Relation>,
    },
    Fact {
        unit: &'a mut Unit,
        cell: bool,
        fence: Option<&'a mut Option<String>>,
    },
}
struct Def<'a> {
    id: String,
    structural: bool,
    range: Option<(u32, u32)>,
    origin: Option<usize>,
    site: Site<'a>,
}

type Origins = BTreeMap<String, VecDeque<usize>>;
struct Ledger<'a, 'o> {
    defs: Vec<Def<'a>>,
    structural: &'o BTreeSet<String>,
    units: &'o [UnitOrigin],
    facts: &'o [DialectFactOrigin],
    sections_by_id: Origins,
    facts_by_id: Origins,
}
fn index<'a>(ids: impl Iterator<Item = &'a str>) -> Origins {
    let mut index = Origins::new();
    for (i, id) in ids.enumerate() {
        index.entry(id.into()).or_default().push_back(i);
    }
    index
}

impl<'a> Ledger<'a, '_> {
    fn unit(&mut self, unit: &'a mut Unit, cell: bool) -> Option<usize> {
        let id = unit.fact.as_ref()?.id.as_ref()?;
        let origin = self.facts_by_id.get_mut(id).and_then(VecDeque::pop_front);
        let range = origin.map(|i| (self.facts[i].start_line, self.facts[i].end_line));
        let pos = self.defs.len();
        self.defs.push(Def {
            id: id.clone(),
            structural: false,
            range,
            origin,
            site: Site::Fact {
                unit,
                cell,
                fence: None,
            },
        });
        Some(pos)
    }
    fn blocks(&mut self, blocks: &'a mut [BlockNode]) {
        let mut previous: Option<usize> = None;
        for node in blocks {
            previous = match &mut node.block {
                Block::Paragraph(u) | Block::Quote(u) => self.unit(u, false),
                Block::List { items, .. } => items
                    .iter_mut()
                    .map(|u| self.unit(u, false))
                    .last()
                    .flatten(),
                Block::Table { rows } => rows
                    .iter_mut()
                    .flatten()
                    .map(|u| self.unit(u, true))
                    .last()
                    .flatten(),
                Block::Fence { fact, .. } => {
                    if let Some(def) = previous.and_then(|i| self.defs.get_mut(i))
                        && fact.as_ref() == Some(&def.id)
                        && let Site::Fact { fence, .. } = &mut def.site
                    {
                        *fence = Some(fact);
                    }
                    None
                }
                _ => None,
            };
        }
    }
    fn sections(&mut self, sections: &'a mut [Section]) {
        for s in sections {
            if let Some(id) = &s.id {
                let origin = self
                    .sections_by_id
                    .get_mut(id)
                    .and_then(VecDeque::pop_front);
                let u = origin.map(|i| &self.units[i]);
                self.defs.push(Def {
                    id: id.clone(),
                    structural: self.structural.contains(id)
                        && u.is_none_or(|u| !u.attrs.contains_key(AUTHORED)),
                    range: u.map(|u| (u.start_line, u.end_line)),
                    origin,
                    site: Site::Section {
                        id: &mut s.id,
                        kind: &mut s.kind,
                        key: &mut s.key,
                        labels: &mut s.label,
                        relations: &mut s.relations,
                    },
                });
            }
            self.blocks(&mut s.blocks);
            self.sections(&mut s.sections);
        }
    }
}

/// Spec-vocabulary documents only. Each sidecar records occurrences of the
/// same ID in the corresponding pivot traversal order; precedence itself
/// uses physical lines, not traversal order. Reserved IDs win even without
/// an origin (for example a synthesized structural title).
pub fn validate_document_namespace(
    doc: &mut SpecDoc,
    file: &str,
    title_line: Option<u32>,
    structural_ids: &BTreeSet<String>,
    units: &mut Vec<UnitOrigin>,
    fact_origins: &mut Vec<DialectFactOrigin>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let mut ledger = Ledger {
        defs: Vec::new(),
        structural: structural_ids,
        sections_by_id: index(units.iter().map(|u| u.id.as_str())),
        facts_by_id: index(fact_origins.iter().map(|f| f.id.as_str())),
        units,
        facts: fact_origins,
    };
    if let Some(title) = &mut doc.title
        && let Some(id) = &title.id
    {
        ledger.defs.push(Def {
            id: id.clone(),
            structural: structural_ids.contains(id),
            range: title_line.map(|l| (l, l)),
            origin: None,
            site: Site::Title(&mut title.id),
        });
    }
    ledger.blocks(&mut doc.preamble);
    ledger.sections(&mut doc.sections);
    // Stable sort preserves column order for facts in different cells on one line.
    ledger
        .defs
        .sort_by_key(|d| (!d.structural, d.range.map(|r| r.0)));
    let mut winners = BTreeMap::new();
    let mut remove_units = BTreeSet::new();
    let mut remove_facts = BTreeSet::new();
    for d in ledger.defs {
        let winner = match winners.entry(d.id.clone()) {
            std::collections::btree_map::Entry::Occupied(e) => *e.get(),
            std::collections::btree_map::Entry::Vacant(e)
                if d.structural || !structural_ids.contains(&d.id) =>
            {
                e.insert(d.range.map(|r| r.0));
                continue;
            }
            _ => None,
        };
        match d.site {
            Site::Fact { unit, cell, fence } => {
                unit.fact = None;
                // An anchor-only carrier has no residual prose. XML forbids
                // empty paragraphs/items/quotes: preserve its spelling as text.
                if !cell && unit.text.trim().is_empty() {
                    unit.text = format!("@fact:{}", d.id);
                }
                if let Some(f) = fence {
                    *f = None;
                }
                remove_facts.extend(d.origin);
            }
            Site::Section {
                id,
                kind,
                key,
                labels,
                relations,
            } => {
                *id = None;
                *kind = None;
                *key = None;
                labels.clear();
                relations.clear();
                remove_units.extend(d.origin);
            }
            Site::Title(id) => *id = None,
        }
        let winner = winner.map_or_else(
            || "reserved/structural unit".into(),
            |l| format!("line {l}"),
        );
        diagnostics.push(Diagnostic {
            severity: Severity::Error,
            code: DUPLICATE_KEY,
            message: format!(
                "duplicate id `{}`; the winning definition is at {winner}",
                d.id
            ),
            file: Some(file.into()),
            start_line: d.range.map(|r| r.0),
            end_line: d.range.map(|r| r.1),
            address: None,
            fix: None,
        });
    }
    let mut i = 0;
    units.retain_mut(|u| {
        u.attrs.remove(AUTHORED);
        let keep = !remove_units.contains(&i);
        i += 1;
        keep
    });
    let mut i = 0;
    fact_origins.retain(|_| {
        let keep = !remove_facts.contains(&i);
        i += 1;
        keep
    });
}
