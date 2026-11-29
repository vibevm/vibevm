//! Spot repository endpoint routing, authenticated PNG wire container,
//! Telegram transport, and multi-account session/state management.
pub mod accounts;
mod route;
pub mod transport;
pub mod wire;
pub use route::*;
