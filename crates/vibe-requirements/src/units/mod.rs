//! The units query (PROP-078 §8): every kinded unit of the selected project and
//! of every package its lock selects, as the document vibe-units-report/1.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-REPORT");

mod links;
pub use links::{UnitLink, unit_links};
#[cfg(test)]
mod links_tests;
mod query;
mod report;
pub mod text;
#[cfg(test)]
mod unit_links_tests;
pub(crate) use query::expected_prefix;
pub use query::{
    UNITS_LIMIT_MAX, UNITS_LIMIT_MIN, UnitsContext, UnitsQuery, UnitsQueryError, units_query,
};
pub use report::{
    UNITS_REPORT_PROTOCOL, UnitEntry, UnitOrigin, UnitRelation, UnitSource, UnitsObservation,
    UnitsQueryEcho, UnitsReport,
};
pub use vibe_facts::UnitSpace;
pub use vibe_specdoc::UnitKind;

#[cfg(test)]
mod tests;
