//! Spot repository endpoint routing, authenticated PNG wire container,
//! Telegram transport, and multi-account session/state management.
pub mod accounts;
pub mod catalog;
pub mod manager;
pub mod peers;
pub mod publish;
pub mod resolve;
mod route;
pub mod share_link;
pub mod transport;
pub mod wire;
pub use route::*;
