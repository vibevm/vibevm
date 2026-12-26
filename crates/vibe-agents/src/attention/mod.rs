#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A05-attention#routing");
pub mod routing;
pub use routing::*;
pub mod badge;
pub mod marks;
pub mod sync;
pub use badge::*;
pub use marks::*;
pub use sync::*;

#[cfg(test)]
mod tests;

mod policy;
