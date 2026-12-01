//! BitTorrent transport for verified Spot package payloads.
pub mod config;
pub mod engine;
pub mod handler;
pub mod metainfo;
pub mod payload;
pub(crate) mod runtime;
pub use engine::SpotTorrentError;
