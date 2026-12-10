//! Projection outcomes are independent of data transaction success.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
/// A sanitized best-effort publication outcome; no paths or document contents in errors.
/// ```
/// assert_ne!(jsonslug::ProjectionStatus::Conflict,jsonslug::ProjectionStatus::Stale);
/// ```
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum ProjectionStatus {
    Published,
    Stale,
    Conflict,
    InvalidDestination,
    Failed,
}
