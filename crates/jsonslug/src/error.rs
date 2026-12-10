//! Errors preserve the underlying SQLite/OS codes for callers.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
/// A failed write never publishes a partial revision.
/// ```
/// use jsonslug::JsonslugError;
/// assert!(JsonslugError::Overflow.to_string().contains("revision"));
/// ```
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE")]
#[derive(Debug, thiserror::Error)]
pub enum JsonslugError {
    #[error(
        "mutation outcome unknown; inspect the revision or retry with the same idempotency key (spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE)"
    )]
    OutcomeUnknown,
    #[error(
        "daemon authentication failed; check the private runtime state (spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE)"
    )]
    Authentication,
    #[error(
        "incompatible daemon protocol or schema; use a compatible binary (spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE)"
    )]
    Protocol,
    #[error(
        "no usable daemon executable or local transport; check daemon configuration (spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE)"
    )]
    Unavailable,
    #[error(
        "daemon request failed: {0} (spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE)"
    )]
    Remote(String),
    #[error(
        "isolated evaluator unavailable; configure a trusted worker executable (spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE)"
    )]
    BoundedEvalUnavailable,
    #[error(
        "{0} limit exceeded; reduce the query or snapshot (spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE)"
    )]
    Limit(&'static str),
    #[error(
        "filesystem: {0}; check path ownership and permissions (spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE)"
    )]
    Io(#[from] std::io::Error),
    #[error(
        "sqlite: {0}; inspect the SQLite error before retrying (spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE)"
    )]
    Sql(#[from] rusqlite::Error),
    #[error(
        "JSON: {0}; supply valid JSON with unique keys (spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE)"
    )]
    Json(#[from] serde_json::Error),
    #[error(
        "{0}; check the input against the storage contract (spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE)"
    )]
    Invalid(&'static str),
    #[error(
        "unrecognized or unsupported database schema; select a compatible database (spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE)"
    )]
    Schema,
    #[error(
        "revision conflict: expected {expected}, found {actual}; reread the document before retrying (spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE)"
    )]
    Conflict { expected: u64, actual: u64 },
    #[error(
        "revision exhausted; start a new store after archival (spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE)"
    )]
    Overflow,
}
