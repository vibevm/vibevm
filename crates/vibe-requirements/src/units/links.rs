//! What the target of a relation names, over every available source of
//! one observation (PROP-078 ##UNITS-REPORT-RELATION-STATE): a live unit or
//! fact, a tombstone with its heir, or nothing.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-REPORT-RELATION-STATE");

use std::collections::BTreeMap;

use specmark::spec;
use vibe_facts::Tombstone;
use vibe_wire::generated::requirements_report::SourceResultState;

use crate::sources::SourceOutcome;

/// The relation state of a target that is a live unit or fact.
pub(crate) const RESOLVED: &str = "resolved";
/// The relation state of a target that names nothing observed.
pub(crate) const MISSING: &str = "missing";
/// The relation state of a target whose status state is `void`.
pub(crate) const VOID: &str = "void";

/// Every fact and unit address of the available sources of one
/// observation, each with its tombstone when its status state is `void`.
pub(crate) struct LinkIndex {
    targets: BTreeMap<String, Option<Tombstone>>,
}

impl LinkIndex {
    /// The addresses of every outcome whose state is `available`.
    #[spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-REPORT-RELATION-STATE"
    )]
    pub(crate) fn from_outcomes(outcomes: &[SourceOutcome]) -> LinkIndex {
        let mut targets = BTreeMap::new();
        for outcome in outcomes {
            if outcome.result.state != SourceResultState::Available {
                continue;
            }
            for fact in &outcome.facts {
                targets
                    .entry(fact.address.clone())
                    .or_insert_with(|| fact.tombstone.clone());
            }
            for unit in &outcome.units {
                targets
                    .entry(unit.address.clone())
                    .or_insert_with(|| unit.tombstone.clone());
            }
        }
        LinkIndex { targets }
    }

    /// The state of a relation whose target is written `target`, and the
    /// heir that goes with `void`.
    #[spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-REPORT-RELATION-STATE"
    )]
    pub(crate) fn state(&self, target: &str) -> (&'static str, Option<String>) {
        match self.targets.get(target) {
            None => (MISSING, None),
            Some(None) => (RESOLVED, None),
            Some(Some(tombstone)) => (VOID, tombstone.heir.clone()),
        }
    }
}
