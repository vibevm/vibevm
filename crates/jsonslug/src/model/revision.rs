//! Full-width logical revision, independent of signed SQLite INTEGERs.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
/// Outcome of an atomic document write.
/// ```
/// use jsonslug::WriteResult;
/// let unchanged = WriteResult { revision: u64::MAX, changed: false };
/// assert!(!unchanged.changed);
/// ```
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WriteResult {
    pub revision: u64,
    pub changed: bool,
}
