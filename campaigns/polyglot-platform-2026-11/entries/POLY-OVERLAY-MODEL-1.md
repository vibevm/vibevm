# POLY-OVERLAY-MODEL-1

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe_requirements::change::read_change_model` reads a native change with `delta.toml` and `payload/*.xml` into a `ChangeModel` (operations, payload sections parsed with `vibe_specdoc::from_xml`, the delta identity over the retained payload bytes) and refuses a broken payload file with a `payload` refusal naming the operation.

**Write.** `crates/vibe-requirements/src/change/model.rs`, `crates/vibe-requirements/src/change/model_cases.rs`, `crates/vibe-requirements/src/change/mod.rs`, `crates/vibe-requirements/Cargo.toml`, `Cargo.lock`, `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-requirements --lib change::model_cases`

**Depends on.** POLY-OVERLAY-DELTA-2, POLY-OVERLAY-DELTA-3, ADV-SDD-CHANGE-READ-1, POLY-MODEL-ATTRS, POLY-DIALECT-CRATE

**Read first.**
- `crates/vibe-requirements/src/change/read.rs` (`read_saved_change`, `SavedChange`, `SavedChangeError`, fn `observed`: the held no-follow read)
- `crates/vibe-requirements/src/change/mod.rs` (the `mod`/`pub use` lines; entries of ADV-SDD-CHANGE-READ-1..2 and WRITE-1 add lines here)
- `crates/vibe-core/src/manifest/change/delta.rs` (from POLY-OVERLAY-DELTA-1/2: `ChangeDelta::parse_str`, `ChangeDelta::identity`, `DeltaPayload`, `DeltaError` with pub fields, `DeltaErrorKind::Payload`, `DELTA_FILE`)
- `crates/vibe-specdoc/src/lib.rs` (`from_xml`) and `crates/vibe-specdoc/src/doc.rs` (`SpecDoc` fields `title`, `status`, `preamble`, `sections`; `Section` fields `id`, `sections`). `Section` gains `kind`, `key`, `label` once capability POLY-MODEL-ATTRS is done; this entry's payload fixtures use `kind` and `key` attributes, which only that reader accepts.
- `crates/vibe-dialect/src/diagnostic.rs` (exists once capability POLY-DIALECT-CRATE is done: the struct `Diagnostic`, re-exported from the crate root, with the eight fields `severity`, `code`, `message`, `file`, `start_line`, `end_line`, `address`, `fix`; `pub enum Severity { Error, Warning, Info }`; one `pub const` per code, for example `STALE_BASE`)
- `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml` (facts CHANGE-MODEL, OPERATION-FIELDS, DELTA-READ-REFUSALS, DELTA-PAYLOAD)

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-MODEL, spec://org.vibevm.core/vibevm/common/PROP-080#DELTA-PAYLOAD, spec://org.vibevm.core/vibevm/common/PROP-080#DELTA-READ-REFUSALS, spec://org.vibevm.core/vibevm/common/PROP-080#OPERATION-FIELDS. Status: DELTA-PAYLOAD, DELTA-READ-REFUSALS and OPERATION-FIELDS become impl/done in this entry. CHANGE-MODEL and CHANGE-MODEL-STORAGE-FORMS stay spec/done: their dialect half belongs to POLY-OPENSPEC-CHANGE and POLY-LINK-CHANGES.

**Decisions already made.**
- New file `model.rs`. Line 1: `//! One change model over the native storage form (PROP-080); reading writes nothing.` Line 2: `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-MODEL");`.
- The operation types are vibe-core's, re-exported, never copied: `change/mod.rs` adds `pub use vibe_core::manifest::change::{BasePin, Operation, OperationClass};`.
- One diagnostic envelope (planner decision, PROP-081 DIAGNOSTIC-ENVELOPE, DIAGNOSTIC-FIELDS, DIAGNOSTIC-JSON): every diagnostic of the change model and of the PROP-080 reports is a `vibe_dialect` `Diagnostic`, with `vibe_dialect`'s `Severity` and its code constants (`STALE_BASE`, `UNPINNED_BASE`, `TARGET_EXISTS`, `TARGET_MISSING`, `INVALID_KEY`, `CONFLICTING_OPERATIONS`, `CHILD_UNACCOUNTED`, `DUPLICATE_KEY`, `UNIT_RULE_VIOLATED`, `FOLD_WOULD_REFORMAT`, `UNSUPPORTED_TARGET_FORMAT`, `POST_VERIFY_MISMATCH`, `NOT_APPLIED`, `ALREADY_APPLIED`), all in `crates/vibe-dialect/src/diagnostic.rs`. This crate defines no diagnostic struct, no severity enum and no code constant of its own, and never writes a code as a string literal in production code.
- Import in `model.rs`: `use vibe_dialect::Diagnostic;` (the crate root re-exports it, PROP-081 DIAGNOSTIC-ENVELOPE). This entry names no severity and no code, so it imports nothing else from `vibe_dialect` (an unused import fails clippy). The later entries that name `Severity` and the code constants state their own import.
- Items of `model.rs`:
  - `#[derive(Debug, Clone, PartialEq)] pub struct PayloadUnit { pub operation: String, pub path: String, pub bytes: Vec<u8>, pub section: vibe_specdoc::doc::Section }` — `path` is the `payload` value (`payload/op-1.xml`), `bytes` the exact file bytes read once.
  - `#[derive(Debug, Clone)] pub struct ChangeModel { pub id: String, pub operations: Vec<Operation>, pub payload: Vec<PayloadUnit>, pub diagnostics: Vec<Diagnostic>, pub manifest: vibe_core::manifest::change::ChangeManifest, pub directory: std::path::PathBuf, pub delta_text: Option<String>, pub delta_identity: String }` (`Diagnostic` is the `vibe_dialect` struct) with `pub fn payload_of(&self, operation: &str) -> Option<&PayloadUnit>`. `directory` is the node-relative change directory (`manifest.directory()`), `delta_text` the exact `delta.toml` text (None when the file is absent), `delta_identity` the digest of `ChangeDelta::identity`. A native model always has empty `diagnostics`.
  - The error, with the edge `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#DELTA-READ-REFUSALS")]`:
    ```
    #[derive(Debug, thiserror::Error)]
    pub enum ModelError {
        #[error(transparent)]
        Saved(#[from] super::SavedChangeError),
        #[error(transparent)]
        Delta(#[from] vibe_core::manifest::change::DeltaError),
        #[error(
            "violates REQ spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-MODEL-STORAGE-FORMS: {0} is unreadable ; fix: make it a readable file below the selected node"
        )]
        Unavailable(String),
    }
    ```
  - `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#DELTA-PAYLOAD")] pub fn read_change_model(selected: &vibe_workspace::SelectedWorkspace, id: &str) -> Result<ChangeModel, ModelError>`.
- `read_change_model` body, in order: (1) `let saved = super::read_saved_change(&selected.selected_root, selected.selected.as_str(), None, id)?;` (2) `let project = vibe_safefs::Project::open(&selected.selected_root)` mapping an error to `ModelError::Unavailable("selected node".into())`. (3) `let delta_path = vibe_core::machine_json_path(&saved.manifest.directory().join(DELTA_FILE));` and `project.read_source_bytes(&delta_path)`: `Err(_)` gives `Unavailable(delta_path)`; `Ok(None)` gives `ChangeDelta::default()` and `delta_text: None`; `Ok(Some(bytes))` must be UTF-8, otherwise `DeltaError { kind: DeltaErrorKind::Syntax, operation: "document".into(), key: "document".into(), reason: "delta.toml is not UTF-8" }`; then `ChangeDelta::parse_str(&text, &saved.manifest)?`. (4) For each operation that has `payload`, in file order, read `machine_json_path(&directory.join(payload))` once with `read_source_bytes` and apply the payload rules below, each refusal being `ModelError::Delta(DeltaError { kind: DeltaErrorKind::Payload, operation: <op id>, key: "payload".into(), reason })`. (5) `delta.identity(&saved.manifest, &observations)?` with one `DeltaPayload { path, bytes }` per `PayloadUnit`. (6) Build the model: `id` = `manifest.id().as_str()`, `operations` = `delta.operations().to_vec()`.
- Payload rules, checked in this order with these exact reasons: file absent or unreadable: `payload file is missing or unreadable`; not UTF-8: `payload file is not UTF-8`; `vibe_specdoc::from_xml` fails: `payload file is not a native XML spec document`; `doc.sections.len() != 1` or `!doc.preamble.is_empty()` or `doc.status.is_some()`: `payload file must hold exactly one top-level section and nothing else but a title` (a `title` element is allowed and ignored); the section's `id` is not `Some(<the id after # in target>)`: `payload section id differs from the target id`; class `retext` and the section has child sections: `a retext payload has no child section`.
- `crates/vibe-requirements/Cargo.toml` gains two lines under `[dependencies]`, `vibe-specdoc.workspace = true` and `vibe-dialect.workspace = true`, each unless that exact line is already there (serde is already there since ADV-SDD-CHANGE-READ-1). The root `Cargo.toml` names `vibe-dialect` under `[workspace.dependencies]` once capability POLY-DIALECT-CRATE is done (`grep -n '^vibe-dialect' Cargo.toml` prints that line); if it prints nothing, stop and report the packet as unclear, because the root `Cargo.toml` is not in this entry's write area. `vibe-dialect` sits below `vibe-facts` and `vibe-workspace`, which this crate already depends on, so the edge makes no cycle. Running the check updates `Cargo.lock`; commit it.
- No `unwrap`/`expect` in production code (vibe-requirements is gated). `model.rs` and `model_cases.rs` stay under 600 lines. clippy `-D warnings`: every new pub item is re-exported from `change/mod.rs`.

**Tests and steps.**
1. Add the two dependency lines. Create `model.rs` with the items above. In `change/mod.rs` add `mod model;`, `pub use model::{ChangeModel, ModelError, PayloadUnit, read_change_model};`, `pub use vibe_core::manifest::change::{BasePin, Operation, OperationClass};` and `#[cfg(test)]` `mod model_cases;`.
2. Create `model_cases.rs` with `use super::*;`, `use std::fs;`, `use vibe_core::manifest::change::{ChangeDelta, DeltaErrorKind, DeltaPayload};` (the tests name these three; `use super::*` does not bring them in), `const ID: &str = "chg-0123456789abcdef0123456789abcdef";`, `const TEXT: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../formats/corpora/change-manifest/e1/valid/representative.toml"));`, `const DELTA: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../formats/corpora/change-delta/e1/valid/representative.toml"));` and these two payload texts (exact bytes, final newline included). `PAYLOAD_OP1`:
```
<?xml version="1.0" encoding="UTF-8"?>
<spec xmlns="https://vibevm.org/spec/1">
  <IDLE-TIMEOUT title="Idle timeout" kind="req" key="Idle timeout">
    <p>The system SHALL end a session after 15 minutes without activity.</p>
    <ACTIVE-SESSION-IS-KEPT title="Active session is kept" kind="scenario" key="Active session is kept">
      <p>WHEN a request arrives within 15 minutes THEN the session stays open.</p>
    </ACTIVE-SESSION-IS-KEPT>
    <SESSION-ENDS-WHEN-IDLE title="Session ends when idle" kind="scenario" key="Session ends when idle">
      <p>WHEN no request arrives for 15 minutes THEN the session ends.</p>
    </SESSION-ENDS-WHEN-IDLE>
  </IDLE-TIMEOUT>
</spec>
```
`PAYLOAD_OP3`:
```
<?xml version="1.0" encoding="UTF-8"?>
<spec xmlns="https://vibevm.org/spec/1">
  <title>Payload of op-3</title>
  <REMEMBER-ME title="Remember me" kind="req" key="Remember me">
    <p>The system SHALL keep a remembered session for 30 days.</p>
  </REMEMBER-ME>
</spec>
```
3. In `model_cases.rs` write `fn fixture(delta: Option<&str>) -> tempfile::TempDir` (a `tempfile::tempdir()` written with `std::fs`, the way the fixtures of ADV-SDD-CHANGE-READ-1 are): `vibe.toml` = `[project]\ngroup='org.fixture'\nname='alpha'\nversion='1.0.0'\n`; the change directory `root.join(vibe_core::layout::current_specs_root()).join("changes").join(ID)` with `change.toml` = `TEXT`, `intent.md` = `# Intent\n@fact:INTENT Shared intent.\n`, `acceptance.md` = `# Acceptance\n@fact:ACCEPT Local criterion.\n`; when `delta` is `Some(text)`, `delta.toml` = text, `payload/op-1.xml` = `PAYLOAD_OP1` and `payload/op-3.xml` = `PAYLOAD_OP3`. Helper `fn read(root: &tempfile::TempDir) -> Result<ChangeModel, ModelError>` = `read_change_model(&vibe_workspace::Workspace::discover_selected(root.path()).unwrap(), ID)`.
4. Test `model_reads_operations_payload_and_identity` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#DELTA-PAYLOAD")]`: with `fixture(Some(DELTA))`, the model has `id == ID`, operation ids `["op-1", "op-2", "op-3", "op-4"]`, two payload units; `payload_of("op-1")` has `path == "payload/op-1.xml"`, `bytes == PAYLOAD_OP1.as_bytes()`, `section.id == Some("IDLE-TIMEOUT".into())` and two child sections; `payload_of("op-3")` has `section.id == Some("REMEMBER-ME".into())`; `delta_text.as_deref() == Some(DELTA)`; and `delta_identity` equals `ChangeDelta::parse_str(DELTA, &model.manifest).unwrap().identity(&model.manifest, &[DeltaPayload { path: "payload/op-1.xml", bytes: PAYLOAD_OP1.as_bytes() }, DeltaPayload { path: "payload/op-3.xml", bytes: PAYLOAD_OP3.as_bytes() }]).unwrap().digest()`. Then rewrite `payload/op-1.xml` with `PAYLOAD_OP1.replace("15 minutes", "16 minutes")`, read again, and assert the new `delta_identity` differs.
5. Test `model_without_delta_has_no_operations` (verifies DELTA-PAYLOAD): `fixture(None)` gives empty `operations` and `payload`, `delta_text == None`, `diagnostics.is_empty()` and `delta_identity == ChangeDelta::default().identity(&model.manifest, &[]).unwrap().digest()`.
6. Test `model_refuses_broken_payload_files` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#DELTA-READ-REFUSALS")]`. Helper `fn refusal(r: Result<ChangeModel, ModelError>) -> (DeltaErrorKind, String, &'static str)` matching `Err(ModelError::Delta(e)) => (e.kind, e.operation, e.reason)` and panicking otherwise. Cases on a fresh `fixture(Some(DELTA))` each: delete `payload/op-3.xml` → `(Payload, "op-3", "payload file is missing or unreadable")`; write `payload/op-1.xml` = `PAYLOAD_OP1.replace("</spec>\n", "  <EXTRA title=\"Extra\">\n  </EXTRA>\n</spec>\n")` → `(Payload, "op-1", "payload file must hold exactly one top-level section and nothing else but a title")`; write it = `PAYLOAD_OP1.replace("IDLE-TIMEOUT", "OTHER-UNIT")` → `(Payload, "op-1", "payload section id differs from the target id")`; write `delta.toml` = `"schema = 1\n\n[[operation]]\nid = \"op-1\"\nclass = \"retext\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#IDLE-TIMEOUT\"\npayload = \"payload/op-1.xml\"\n"` → `(Payload, "op-1", "a retext payload has no child section")`; write `delta.toml` = `"schema = 1\n[[operation]\n"` → kind `Syntax`. Then in `PROP-080-overlay-operations-and-fold.xml` replace `<DELTA-PAYLOAD fact="true" status="spec/done">`, `<DELTA-READ-REFUSALS fact="true" status="spec/done">` and `<OPERATION-FIELDS fact="true" status="spec/done">` with the same text ending in `status="impl/done">`. Run the check, `cargo fmt -p vibe-requirements` and `cargo clippy -p vibe-requirements --all-targets -- -D warnings`.

**Not in this entry.** Reading the target documents (POLY-OVERLAY-MODEL-2), freshness, any CLI surface, dialect changes, adding the model to `vibe change show`, and a diagnostic type, severity or code constant of this crate (the envelope is `vibe_dialect`'s).

Entries that write `crates/vibe-requirements/src/change/mod.rs`, `crates/vibe-requirements/Cargo.toml` or `PROP-080-overlay-operations-and-fold.xml` run one after another.
