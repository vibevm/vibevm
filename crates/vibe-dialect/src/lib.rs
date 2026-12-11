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
pub mod manifest;
pub mod openspec;
pub mod patch;
pub mod process;
pub mod recipe;
pub mod registry;
pub mod speckit;
pub mod tree;
pub mod vibe_ledger;

pub use diagnostic::{ALL_CODES, Diagnostic, Severity, sort_diagnostics};
pub use manifest::{LoweredManifest, ManifestDocument, ManifestError};
pub use patch::{
    PatchBackend, PatchVerification, PlannedDigest, PlannedOperation, TextEdit, apply_edits,
    verify_patch,
};
pub use process::{Artifact, FilePattern, Process, edition_process, native_process};
pub use recipe::{
    AreaPath, DialectFactOrigin, Lowered, LoweredChange, LoweredDocument, LoweredOperation,
    LoweredQuestion, LoweredWorkItem, LoweringRecipe, QuestionState, RecipeId, RoleFile,
    SKIPPED_DIRECTORY_NAMES, SourceFile, SourceTree, Space, UnitOrigin, UnitRef, in_area,
    may_enter, source_tree,
};
pub use registry::{area, patch_backend, recipe, recipes};
pub use tree::{LOWERED_MANIFEST_FILE, RenderedFile, render_tree};
