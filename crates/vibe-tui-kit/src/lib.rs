#![deny(unsafe_code)]
//! Shared terminal UI primitives. Callers supply terminal capabilities explicitly.

pub mod collision;
pub mod glyphs;
pub mod keymap_bridge;
pub mod theme;

pub use glyphs::Glyphs;
pub use theme::{UiLang, UiTier, UiTokens};
