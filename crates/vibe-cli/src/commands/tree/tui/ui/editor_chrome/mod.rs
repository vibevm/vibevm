#![deny(unsafe_code)]
//! The shared editor chrome: one layer every editor draws its page through.
//!
//! An editor (Markdown, source code, later the structural XML/JSON editors)
//! keeps its own text core and contributes to the chrome through
//! [`contribution::EditorShellContribution`]. The chrome owns what must look
//! and behave the same everywhere: the sheet lying on a neutral canvas with
//! no frame around it, page padding («поля листа»), the scroll safety band,
//! soft-wrap break rules, special-character marks and the reserved slot for
//! line annotations (blame) on the canvas left of the sheet.
//!
//! Only doc_store performs I/O.
#![allow(dead_code, reason = "Shared editor integration surface")]
mod agents_chrome;
#[allow(unused_imports)]
pub(crate) use agents_chrome::*;
pub(crate) mod all_commands;
pub(crate) mod doc_store;
pub(crate) mod glyphs;
pub(crate) mod height_plan;
pub(crate) mod injection;
pub(crate) mod ribbon;
mod ribbon_popup;
pub(crate) mod ribbon_render;
pub(crate) mod ribbon_tabs;
#[cfg(test)]
mod ribbon_tests;

pub(crate) mod change_lane;
pub(crate) mod contribution;
pub(crate) mod keybar;
pub(crate) mod margins_modal;
pub(crate) mod marks;
pub(crate) mod panels;
pub(crate) mod problems;
pub(crate) mod row;
pub(crate) mod ruler;
pub(crate) mod scroll;
pub(crate) mod sheet;
pub(crate) mod shell;
pub(crate) mod stats_modal;
pub(crate) mod status_bar;
pub(crate) mod wrap_rules;

use crate::commands::tree::tui::settings::page_prefs::SpecialChars;
