//! The vibe-units-report/1 document (PROP-078 §8): a Rust-owned serde document, not a registered format.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-REPORT");

use serde::Serialize;

/// The units report's protocol identifier (PROP-078 ##UNITS-REPORT).
pub const UNITS_REPORT_PROTOCOL: &str = "vibe-units-report/1";

/// The ordered root of the units report (PROP-078 ##UNITS-REPORT-ROOT-MEMBERS).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UnitsReport {
    pub protocol: String,
    pub observation: UnitsObservation,
    pub query: UnitsQueryEcho,
    pub units: Vec<UnitEntry>,
    pub diagnostics: Vec<vibe_dialect::Diagnostic>,
    pub truncated: bool,
}

/// Identifies the observation behind the report (PROP-078 ##UNITS-REPORT-ROOT-MEMBERS).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UnitsObservation {
    pub observation_id: String,
    pub observed_at: crate::Timestamp,
    pub source_digest: String,
}

/// The filters and limit used for this report (PROP-078 ##UNITS-REPORT-ROOT-MEMBERS).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UnitsQueryEcho {
    pub address_prefix: Option<String>,
    pub kind: Option<String>,
    pub space: Option<String>,
    pub key: Option<String>,
    pub limit: u32,
}

/// One addressed unit (PROP-078 ##UNITS-REPORT-UNIT-MEMBERS).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UnitEntry {
    pub address: String,
    pub kind: String,
    pub key: Option<String>,
    pub label: Option<String>,
    pub parent: Option<String>,
    pub space: String,
    pub digest: String,
    pub source: UnitSource,
    pub origin: Option<UnitOrigin>,
    pub relations: Vec<UnitRelation>,
}

/// The source of a reported unit (PROP-078 ##UNITS-REPORT-UNIT-MEMBERS).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UnitSource {
    pub kind: String,
    pub package: String,
}

/// The dialect source span for a lowered unit (PROP-078 ##UNITS-REPORT-ORIGIN).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UnitOrigin {
    pub dialect: String,
    pub edition: String,
    pub file: String,
    pub start_line: u32,
    pub end_line: u32,
}

/// One relation and the observed state of its target (PROP-078 ##UNITS-REPORT-RELATION-STATE).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UnitRelation {
    pub verb: String,
    pub target: String,
    pub state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heir: Option<String>,
}
