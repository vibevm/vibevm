//! Bound untrusted import input before allocating it.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
pub(crate) const MAX_IMPORT_BYTES: u64 = 64 * 1024 * 1024;
