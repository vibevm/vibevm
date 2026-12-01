//! Spot repository endpoint routing, authenticated PNG wire container,
//! Telegram transport, and multi-account session/state management.
pub mod access_source;
pub mod accounts;
pub mod cache_ops;
pub mod copy;
pub mod daemon;
pub mod pacing;
pub mod restore;
pub mod social;
pub use social::{format_social_telegram_url, normalize_social_spot_url};
pub mod catalog;
pub mod manager;
pub mod markdown;
pub mod peers;
pub mod progress;
pub mod publish;
pub mod resolve;
mod route;
pub mod share_link;
pub mod torrent;
pub mod transport;
pub mod wire;
pub use route::*;
