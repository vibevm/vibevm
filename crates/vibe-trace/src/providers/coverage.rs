//! Project only implementing and verifying edges; retain all possible declaring items.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-EVIDENCE");

use specmap_core::generated::specmap::{EdgeVerb, Specmap};
use std::{collections::HashMap, path::Path};
use vibe_requirements::coverage::provider::{
    CoverageEdge, CoverageError, MapItem, MapObservation, MapState, MappedEdge,
};

#[path = "provenance.rs"]
mod provenance;
#[cfg(test)]
#[path = "provenance_tests.rs"]
mod provenance_tests;

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-REPORT")]
pub(super) fn snapshot(root: &Path) -> Result<MapObservation, CoverageError> {
    let before = provenance::Boundary::capture(root);
    let (map, witness) =
        crate::docscan::observed_host_map(root).map_err(|e| CoverageError::new(e.to_string()))?;
    let mut observation = project(map);
    (observation.head, observation.state) = before.finish(root, &witness);
    Ok(observation)
}

// Normalize separators and harmless `.` components without resolving filesystem
// aliases or cancelling `..` across a possibly symbolic directory.
fn file_key(file: &str) -> std::path::PathBuf {
    Path::new(&file.replace('\\', "/"))
        .components()
        .filter(|c| *c != std::path::Component::CurDir)
        .collect()
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-EVIDENCE")]
pub(super) fn project(map: Specmap) -> MapObservation {
    let items: Vec<_> = map
        .codeItems
        .into_iter()
        .map(|c| MapItem {
            crate_name: c.crateName,
            symbol: c.symbol,
            file: c.file,
            line: c.line,
        })
        .collect();
    let mut declarations = HashMap::new();
    for (i, c) in items.iter().enumerate() {
        declarations
            .entry((c.symbol.as_str(), file_key(&c.file)))
            .and_modify(|unique| *unique = None)
            .or_insert(Some(i));
    }
    let edges = map
        .edges
        .into_iter()
        .filter_map(|e| {
            let verb = match e.verb {
                EdgeVerb::Implements => "implements",
                EdgeVerb::Verifies => "verifies",
                _ => return None,
            };
            let item = declarations
                .get(&(e.fromSymbol.as_str(), file_key(&e.file)))
                .copied()
                .flatten();
            Some(MappedEdge {
                address: e.uri,
                edge: CoverageEdge {
                    crate_name: item
                        .map(|i| items[i].crate_name.clone())
                        .unwrap_or_default(),
                    symbol: e.fromSymbol,
                    file: e.file,
                    line: e.line,
                    verb: verb.into(),
                },
                item,
            })
        })
        .collect();
    MapObservation {
        head: None,
        state: MapState::Unknown,
        addresses: map.specUnits.into_iter().map(|u| u.uri).collect(),
        edges,
        items,
    }
}
