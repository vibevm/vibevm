//! The units query's grammar (PROP-078 ##UNITS-QUERY-SURFACES): what a caller may ask, refused before anything is read.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-QUERY-SURFACES");

use super::{UnitKind, UnitSpace};
use crate::QueryError;
use specmark::spec;

/// Smallest accepted result limit.
pub const UNITS_LIMIT_MIN: u32 = 1;
/// Largest accepted result limit.
pub const UNITS_LIMIT_MAX: u32 = 256;

/// Validated filters and result limit for a units query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitsQuery {
    address_prefix: Option<String>,
    kind: Option<UnitKind>,
    space: Option<UnitSpace>,
    key: Option<String>,
    limit: u32,
}

impl Default for UnitsQuery {
    fn default() -> Self {
        Self {
            address_prefix: None,
            kind: None,
            space: None,
            key: None,
            limit: 100,
        }
    }
}

impl UnitsQuery {
    /// Validate wire spellings without reading sources or changing the key text.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-QUERY-SURFACES")]
    pub fn try_new(
        address_prefix: Option<&str>,
        kind: Option<&str>,
        space: Option<&str>,
        key: Option<&str>,
        limit: u32,
    ) -> Result<Self, UnitsQueryError> {
        if let Some(prefix) = address_prefix
            && !prefix.starts_with("spec://")
        {
            return Err(UnitsQueryError::InvalidQuery {
                member: "address_prefix",
                value: prefix.into(),
                reason: "an address prefix starts with spec://",
                fix: "pass a prefix such as spec://org.example/demo/common/",
            });
        }
        let kind = kind
            .map(|s| {
                UnitKind::parse(s).ok_or_else(|| UnitsQueryError::InvalidQuery {
                    member: "kind",
                    value: s.into(),
                    reason: "the kinds are req, scenario, principle, prop, design, guide",
                    fix: "pass one of the six kind spellings",
                })
            })
            .transpose()?;
        let space = space
            .map(|s| {
                UnitSpace::parse(s).ok_or_else(|| UnitsQueryError::InvalidQuery {
                    member: "space",
                    value: s.into(),
                    reason: "the spaces are baseline, change, closed",
                    fix: "pass one of the three space spellings",
                })
            })
            .transpose()?;
        if !(UNITS_LIMIT_MIN..=UNITS_LIMIT_MAX).contains(&limit) {
            return Err(UnitsQueryError::InvalidQuery {
                member: "limit",
                value: limit.to_string(),
                reason: "the limit is 1 to 256",
                fix: "pass a limit from 1 to 256",
            });
        }
        Ok(Self {
            address_prefix: address_prefix.map(str::to_owned),
            kind,
            space,
            key: key.map(str::to_owned),
            limit,
        })
    }

    pub fn address_prefix(&self) -> Option<&str> {
        self.address_prefix.as_deref()
    }
    pub fn kind(&self) -> Option<UnitKind> {
        self.kind
    }
    pub fn space(&self) -> Option<UnitSpace> {
        self.space
    }
    pub fn key(&self) -> Option<&str> {
        self.key.as_deref()
    }
    pub fn limit(&self) -> u32 {
        self.limit
    }
}

/// An invalid filter or an error from the underlying requirements query.
#[derive(Debug, thiserror::Error)]
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-QUERY-SURFACES")]
pub enum UnitsQueryError {
    #[error(
        "the units query refuses `{value}` for `{member}`: {reason} (violates REQ spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-QUERY-SURFACES ; fix: {fix})"
    )]
    InvalidQuery {
        member: &'static str,
        value: String,
        reason: &'static str,
        fix: &'static str,
    },
    #[error(transparent)]
    Query(#[from] QueryError),
}
