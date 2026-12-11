//! Reverse-context reports shared by inspector callers.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-HIT-REPORT");

mod dialect;
pub use dialect::target_mirror_addresses;
mod layers;
mod position;
#[cfg(test)]
mod position_tests;
pub use position::inspect;
mod phrase;
#[cfg(test)]
mod phrase_tests;
mod provider;
pub use provider::CodePositionProvider;
mod report;
pub use phrase::phrase_hits;
mod sources;
#[cfg(test)]
mod sources_tests;

pub use sources::{Origin, origin};

pub use report::{WhereHit, WhereReport, finish};

/// Maximum rows to return when the caller provides no explicit limit.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-PHRASE-MODE")]
pub const DEFAULT_LIMIT: u16 = 50;
