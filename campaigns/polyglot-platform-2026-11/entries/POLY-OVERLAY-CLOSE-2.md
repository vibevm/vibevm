# POLY-OVERLAY-CLOSE-2

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe_requirements::change::close_change` writes `closure.toml` (schema, change id, delta identity, and per operation its target, pin and result digest) into the change directory when every operation is already applied, replaces an existing one with identical bytes for identical inputs, and otherwise writes nothing and reports each unapplied operation with `not-applied`.

**Write.** `crates/vibe-requirements/src/change/close.rs`, `crates/vibe-requirements/src/change/close_cases.rs`, `crates/vibe-requirements/src/change/mod.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-requirements --lib change::close_cases`

**Depends on.** POLY-OVERLAY-CLOSE-1, POLY-OVERLAY-PINS-1, POLY-DIALECT-CRATE

**Read first.**
- `crates/vibe-core/src/manifest/change/closure.rs` (from POLY-OVERLAY-CLOSE-1: `ClosureRecord`, `ClosureOperation`, `render`, `CLOSURE_FILE`)
- `crates/vibe-requirements/src/change/freshness.rs` (from POLY-OVERLAY-PINS-1: `pub(crate) fn already_applied`)
- `crates/vibe-requirements/src/change/model.rs` and `model/documents.rs` (from POLY-OVERLAY-MODEL-1/2: `read_change_model`, `read_documents`, `ChangeModel::{id, delta_identity, directory, operations}`, `DocumentSet::{section, get}`, `ModelError`). The diagnostic struct is `vibe_dialect::Diagnostic`, with `vibe_dialect`'s `Severity` and the constant `NOT_APPLIED` (`crates/vibe-dialect/src/diagnostic.rs`, exists once capability POLY-DIALECT-CRATE is done)
- `crates/vibe-requirements/src/change/documents_cases.rs` and `freshness_cases.rs` (fixtures `project`, `load`, `SESSION`, `ADDR`, `ID`, `REPLACE_15`)
- `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml` (facts CLOSURE-RECORD, CLOSURE-REPORT)

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-080#CLOSURE-RECORD, spec://org.vibevm.core/vibevm/common/PROP-080#CLOSURE-REPORT. No status changes in this entry: both become impl/done with the command in POLY-OVERLAY-CLOSE-3.

**Decisions already made.**
- New file `close.rs` (section 18 of the design names it): line 1 `//! Closing a change: record that every operation is applied (PROP-080 section 7).`, line 2 `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#CLOSURE-RECORD");`. `change/mod.rs` adds `mod close;`, `pub use close::{CLOSE_PROTOCOL, CloseOutcome, CloseReport, close_change};` and `#[cfg(test)]` `mod close_cases;`.
- Items:
  - `pub const CLOSE_PROTOCOL: &str = "vibe-change-close/1";`
  - `#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)] #[serde(rename_all = "lowercase")] pub enum CloseOutcome { Closed, Refused }`.
  - `#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)] pub struct CloseReport { pub protocol: &'static str, pub change: String, pub outcome: CloseOutcome, pub path: Option<String>, pub diagnostics: Vec<vibe_dialect::Diagnostic> }`.
  - Imports in `close.rs`, exactly: `use vibe_dialect::{Diagnostic, Severity};` and `use vibe_dialect::diagnostic::NOT_APPLIED;`. No code is written as a string literal in production code.
  - `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#CLOSURE-RECORD")] pub fn close_change(selected: &vibe_workspace::SelectedWorkspace, id: &str) -> Result<CloseReport, ModelError>`.
- `close_change`: `read_change_model` and `read_documents` (errors return). For every operation in file order, `freshness::already_applied(op, &model, &docs)`; each that is not applied gets one `Diagnostic { severity: Severity::Error, code: NOT_APPLIED, message: "this operation is not applied".into(), file: docs.get(<document of target>).map(|d| d.path.clone()), start_line: None, end_line: None, address: Some(op.target.clone()), fix: Some("run vibe change apply first".into()) }`. Any such diagnostic: `CloseReport { outcome: Refused, path: None, .. }` and nothing is written. Otherwise build `ClosureRecord { change: model.id.clone(), delta_identity: model.delta_identity.clone(), operations }` with one `ClosureOperation { id, target, base: op.base.as_wire().map(String::from), result: docs.section(&op.target).map(vibe_specdoc::unit_digest) }` per operation, write `record.render()` with `vibe_safefs::Project::open(&selected.selected_root)` and `Project::write_atomic(&self, relative: &str, bytes: &[u8]) -> Result<Published, PublishError>` as `write_atomic(&vibe_core::machine_json_path(&model.directory.join(CLOSURE_FILE)), ..)` (an open or write failure maps to `ModelError::Unavailable(<that path>)`), and return `Closed` with `path: Some(<that path>)`. An existing `closure.toml` is replaced. A change with no operation is closed with a record that has no operation.
- `closure.toml` is derived output: it is never read back as an input here and no row of `change.toml` is added.
- No `unwrap`/`expect` in production code. Both files stay under 600 lines. clippy `-D warnings`.

**Tests and steps.**
1. Create `close.rs` and the `mod.rs` lines.
2. Create `close_cases.rs` with `use super::*;`, `use super::documents_cases::{ADDR, ID, SESSION, load, project};`, `use super::freshness_cases::REPLACE_15;`, a helper `fn close(root: &tempfile::TempDir) -> CloseReport` (discover, `close_change(&selected, ID).unwrap()`) and `fn closure_path(root: &tempfile::TempDir) -> std::path::PathBuf` = `<root>/vibevm/vibespecs/changes/<ID>/closure.toml`.
3. Test `a_fully_applied_change_is_closed` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#CLOSURE-RECORD")]`: session `SESSION.replace("30 minutes", "15 minutes")`; delta with op-1 `replace` of `#IDLE-TIMEOUT` with `base` = `format!("sha256:{}", "a".repeat(64))` and payload `op-1.xml` = `REPLACE_15`, and op-2 `remove` of `#GONE` without base (addresses `ADDR` + `#` + id). The report is `Closed` with `path == Some(format!("vibevm/vibespecs/changes/{ID}/closure.toml"))` and no diagnostic; the file equals exactly `format!("schema = 1\nchange = \"{ID}\"\ndelta_identity = \"{}\"\n\n[[operation]]\nid = \"op-1\"\ntarget = \"{ADDR}#IDLE-TIMEOUT\"\nbase = \"sha256:{}\"\nresult = \"{}\"\n\n[[operation]]\nid = \"op-2\"\ntarget = \"{ADDR}#GONE\"\n", model.delta_identity, "a".repeat(64), <unit_digest of IDLE-TIMEOUT in the session>)` (take `model` from `load`). Closing again leaves the file byte-identical.
4. Test `an_unapplied_change_is_refused_and_writes_nothing` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#CLOSURE-REPORT")]`: session `SESSION`, the same op-1 alone. The report is `Refused`, `path == None`, `diagnostics` has one element with `code == "not-applied"` and `address == Some(format!("{ADDR}#IDLE-TIMEOUT"))`; `closure_path` does not exist; `serde_json::to_value(&report)` has `protocol == "vibe-change-close/1"` and `outcome == "refused"`.
5. Test `a_change_without_operations_is_closed` (CLOSURE-RECORD edge): delta `schema = 1\n`; the report is `Closed` and the file equals `format!("schema = 1\nchange = \"{ID}\"\ndelta_identity = \"{}\"\n", model.delta_identity)`.
6. Run the check, `cargo fmt -p vibe-requirements` and `cargo clippy -p vibe-requirements --all-targets -- -D warnings`.

**Not in this entry.** The command (POLY-OVERLAY-CLOSE-3), moving or archiving the change directory, closing dialect changes (POLY-WRITEBACK-APPLY), and recording time or author.

Entries that write `crates/vibe-requirements/src/change/mod.rs` run one after another.
