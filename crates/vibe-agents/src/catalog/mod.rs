#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A07-catalog-and-launch#preflight"
);
mod flags;
pub mod launch;
pub mod options;
pub mod preflight;
mod probe;
pub mod rename;
pub mod source;
