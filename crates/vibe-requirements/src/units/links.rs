//! What the target of a relation names, over every available source of
//! one observation (PROP-078 ##UNITS-REPORT-RELATION-STATE): a live unit or
//! fact, a tombstone with its heir, or nothing.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-REPORT-RELATION-STATE");

use super::UnitsQueryError;
use crate::QueryError;
use std::collections::BTreeMap;
use std::path::Path;
use vibe_core::manifest::SpecFormat;
use vibe_facts::UnitSpace;
use vibe_wire::generated::requirements_report::RequirementSourceKind;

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

/// One relation that a unit of the selected project states, with the
/// state of its target (PROP-078 ##UNITS-REPORT-RELATION-STATE).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitLink {
    /// The address of the unit that states the relation.
    pub unit: String,
    /// The file that holds the unit, relative to the project root,
    /// `/`-separated: the dialect file of its origin for a unit of a dialect
    /// source (PROP-081 ##DIAGNOSTIC-FIELDS), else the document it was read from.
    pub document: String,
    /// The first line of the unit in `document` for a unit of a dialect
    /// source; `None` for a native document, which records no line.
    pub line: Option<u32>,
    /// The verb in its wire spelling.
    pub verb: &'static str,
    /// The target, as written.
    pub target: String,
    /// `resolved`, `missing` or `void`.
    pub state: &'static str,
    /// The tombstone's status `ref`, present only when `state` is `void` and the status has one.
    pub heir: Option<String>,
}

/// Every relation stated by a unit of the selected project that is not in
/// space `closed`, resolved over the project and every package its lock
/// selects, without a limit.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-REPORT-RELATION-STATE")]
pub fn unit_links(
    selected_root: &Path,
    materialized_format: Option<SpecFormat>,
) -> Result<Vec<UnitLink>, UnitsQueryError> {
    let selected = vibe_workspace::Workspace::discover_selected(selected_root)
        .map_err(|source| QueryError::Workspace { source })?;
    let snapshot = vibe_facts::Registry::load_with_witnesses(&selected.selected_root)
        .map_err(|source| QueryError::Registry { source })?;
    let workspace_root = selected.workspace.root.clone();
    let coords = crate::sources::enumerate(&workspace_root, &selected, &snapshot.registry)?;
    let mut outcomes = Vec::new();
    for coord in &coords {
        outcomes.push(match coord.root.as_deref() {
            Some(_) => {
                crate::sources::observe(coord, &workspace_root, &coords, materialized_format)?
            }
            None => crate::sources::orphan_or_unavailable(coord, &snapshot.registry)?,
        });
    }
    let index = LinkIndex::from_outcomes(&outcomes);
    let mut links = Vec::new();
    for outcome in &outcomes {
        if outcome.result.source.kind != RequirementSourceKind::Host
            || outcome.result.state != SourceResultState::Available
        {
            continue;
        }
        for unit in &outcome.units {
            if unit.space == UnitSpace::Closed {
                continue;
            }
            let (document, line) = match &unit.origin {
                Some(origin) => (origin.file.clone(), Some(origin.start_line)),
                None => (unit.document.clone(), None),
            };
            for relation in &unit.relations {
                let (state, heir) = index.state(&relation.target);
                links.push(UnitLink {
                    unit: unit.address.clone(),
                    document: document.clone(),
                    line,
                    verb: relation.verb.as_str(),
                    target: relation.target.clone(),
                    state,
                    heir,
                });
            }
        }
    }
    Ok(links)
}
