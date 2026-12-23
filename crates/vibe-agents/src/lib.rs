#![deny(unsafe_code)]
//! Host-independent lifecycle and terminal observations.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A01-status-model#attention"
);
pub mod types;
pub use types::*;

pub mod status;
pub use status::StatusEngine;
