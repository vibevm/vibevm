//! Reverse-context reports shared by inspector callers.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-HIT-REPORT");

mod report;

pub use report::{WhereHit, WhereReport, finish};

/// Maximum rows to return when the caller provides no explicit limit.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-PHRASE-MODE")]
pub const DEFAULT_LIMIT: u16 = 50;
