#![deny(unsafe_code)]
use super::{Binding, Key, Keymap, format_chord};
use crate::{ActionAddr, ActionScope, Registry};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConflictKind {
    HardSameScope,
    ShadowGlobalVsScreen { winner: ActionAddr },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScopedConflict {
    pub chord: Vec<Key>,
    pub incumbent: ActionAddr,
    pub scope_id: &'static str,
    pub kind: ConflictKind,
}

impl Keymap {
    pub fn bindings_for(&self, addr: &ActionAddr) -> Vec<&Binding> {
        self.bindings.iter().filter(|b| &b.addr == addr).collect()
    }

    /// Highest weight first, preserving registration order on ties.
    pub fn primary_label(&self, addr: &ActionAddr) -> Option<String> {
        self.bindings
            .iter()
            .filter(|b| &b.addr == addr)
            .min_by_key(|b| std::cmp::Reverse(b.weight))
            .map(|b| format_chord(&b.chord))
    }

    /// `ignore_addr` identifies the candidate action. Only a binding already
    /// present for this chord supplies a candidate weight; otherwise the
    /// incumbent wins, as it does on a tie.
    pub fn conflicts_for(
        &self,
        registry: &Registry,
        scope: &ActionScope,
        chord: &[Key],
        ignore_addr: Option<&ActionAddr>,
    ) -> Vec<ScopedConflict> {
        let candidate = self
            .bindings
            .iter()
            .filter(|b| Some(&b.addr) == ignore_addr && b.chord == chord)
            .max_by_key(|b| b.weight);
        self.bindings
            .iter()
            .filter(|b| b.chord == chord && Some(&b.addr) != ignore_addr)
            .filter_map(|b| {
                let other = registry.get(&b.addr)?.scope();
                let kind = if scope.id == other.id {
                    ConflictKind::HardSameScope
                } else if scope.is_global != other.is_global {
                    let winner = candidate.filter(|c| c.weight > b.weight).unwrap_or(b);
                    ConflictKind::ShadowGlobalVsScreen {
                        winner: winner.addr.clone(),
                    }
                } else {
                    return None;
                };
                Some(ScopedConflict {
                    chord: b.chord.clone(),
                    incumbent: b.addr.clone(),
                    scope_id: other.id,
                    kind,
                })
            })
            .collect()
    }
}

impl Keymap {
    /// Resolve a contextual override without swallowing an ineligible global fallback.
    pub fn scoped_stroke(
        &self,
        key: Key,
        group: &str,
        eligible: impl Fn(&str) -> bool,
    ) -> Option<ActionAddr> {
        match self.resolve(&[key], |a| a.group() == group && eligible(a.name())) {
            super::Match::Found(a, _) => Some(a),
            _ => None,
        }
    }
}
