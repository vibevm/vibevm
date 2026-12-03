//! Validate supplied run records and join them to their mapped verifying items.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-EVIDENCE");

use super::provider::{CoverageError, MapObservation, MapState};
use super::{CoverageRow, EvidenceRecord, rows};
use serde::de::{Deserialize, Deserializer, MapAccess, Visitor, value::MapAccessDeserializer};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

// A derived struct also accepts a positional JSON array. Require an object
// before delegating field (including duplicate field) checks to the struct.
#[derive(serde::Deserialize)]
#[serde(transparent)]
struct EvidenceObject(#[serde(deserialize_with = "object")] EvidenceRecord);

fn object<'de, D: Deserializer<'de>>(deserializer: D) -> Result<EvidenceRecord, D::Error> {
    struct ObjectVisitor;
    impl<'de> Visitor<'de> for ObjectVisitor {
        type Value = EvidenceRecord;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("an evidence record object")
        }
        fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
            EvidenceRecord::deserialize(MapAccessDeserializer::new(map))
        }
    }
    deserializer.deserialize_map(ObjectVisitor)
}

impl EvidenceRecord {
    fn invalid_field(&self) -> Option<&'static str> {
        if !matches!(self.commit.len(), 40 | 64)
            || !self
                .commit
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            Some("commit must be a full lowercase hexadecimal OID")
        } else if self.run_id.is_empty() {
            Some("run_id must not be empty")
        } else if self.crate_name.is_empty() {
            Some("crate_name must not be empty")
        } else if !self.symbol.contains("::")
            || self.symbol.split("::").any(|part| part.trim().is_empty())
        {
            Some("symbol must contain a qualified module and item name")
        } else if !matches!(self.outcome.as_str(), "pass" | "fail") {
            Some("outcome must be pass or fail")
        } else {
            None
        }
    }
}

/// Decode a complete evidence array from bytes acquired by the caller.
///
/// ```
/// use vibe_requirements::coverage::parse_evidence;
/// assert!(parse_evidence(b"[]").unwrap().is_empty());
/// assert!(parse_evidence(b"null").is_err());
/// ```
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-EVIDENCE")]
pub fn parse_evidence(bytes: &[u8]) -> Result<Vec<EvidenceRecord>, CoverageError> {
    let records: Vec<EvidenceObject> = serde_json::from_slice(bytes)
        .map_err(|e| CoverageError::new(format!("invalid evidence: {e}")))?;
    records
        .into_iter()
        .enumerate()
        .map(|(i, EvidenceObject(record))| {
            if let Some(reason) = record.invalid_field() {
                return Err(CoverageError::new(format!(
                    "invalid evidence record {}: {reason}",
                    i + 1
                )));
            }
            Ok(record)
        })
        .collect()
}

/// Attach eligible passes in input order. Replays and unattested revisions retain the base rows.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-STATES")]
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-EVIDENCE")]
pub fn observed_rows(
    expected: &BTreeSet<String>,
    map: &MapObservation,
    evaluation_oid: Option<&str>,
    replay: bool,
    evidence: &[EvidenceRecord],
) -> Vec<CoverageRow> {
    let mut result = rows(expected, map);
    let Some(head) = map.head.as_deref() else {
        return result;
    };
    if replay || map.state != MapState::Clean || Some(head) != evaluation_oid || evidence.is_empty()
    {
        return result;
    }

    let mut unique_items = BTreeMap::new();
    for (i, item) in map.items.iter().enumerate() {
        unique_items
            .entry((item.crate_name.as_str(), item.symbol.as_str()))
            .and_modify(|unique| *unique = None)
            .or_insert(Some(i));
    }
    let mut targets = BTreeMap::<usize, BTreeSet<usize>>::new();
    let row_index: BTreeMap<_, _> = result
        .iter()
        .enumerate()
        .filter(|(_, row)| row.coverage_state == "edge-present-run-not-observed")
        .map(|(i, row)| (row.address.as_str(), i))
        .collect();
    for edge in &map.edges {
        if edge.edge.verb == "verifies"
            && let (Some(item), Some(&row)) = (edge.item, row_index.get(edge.address.as_str()))
        {
            targets.entry(item).or_default().insert(row);
        }
    }
    for record in evidence {
        if record.commit == head
            && record.outcome == "pass"
            && record.invalid_field().is_none()
            && let Some(Some(item)) =
                unique_items.get(&(record.crate_name.as_str(), record.symbol.as_str()))
            && let Some(indices) = targets.get(item)
        {
            for &i in indices {
                let row = &mut result[i];
                row.coverage_state = "verified-observed".into();
                row.observations.push(record.clone());
            }
        }
    }
    result
}
