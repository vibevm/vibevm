//! # vibe-dialect: dialect editions lowered into the vibe spec model (PROP-081)
//!
//! A dialect is a way of writing specs that is not the native Vibe form; an
//! edition is one frozen grammar version of it. A lowering recipe reads the
//! files of one edition and returns lowered documents, ordinary pivot
//! documents with kinded units, and diagnostics. This crate has no I/O of its
//! own: it receives bytes and returns values.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-CRATE");

pub mod blocks;
pub mod diagnostic;

pub use diagnostic::{ALL_CODES, Diagnostic, Severity, sort_diagnostics};
