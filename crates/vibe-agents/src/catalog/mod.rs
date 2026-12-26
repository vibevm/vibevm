#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A07-catalog-and-launch#preflight"
);
mod flags;
pub mod launch;
pub mod options;
pub mod preflight;
mod probe;
#[cfg(all(test, unix))]
mod probe_tests;
pub mod rename;
pub(crate) mod settings;
pub mod source;
#[cfg(test)]
mod tests;
