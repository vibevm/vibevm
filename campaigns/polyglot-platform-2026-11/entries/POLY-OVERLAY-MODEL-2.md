# POLY-OVERLAY-MODEL-2

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe_requirements::change::read_documents` reads, once each, the current XML or Markdown document of every target and parent of a change model, refuses a document that exists in both forms, and answers which ids are live units, tombstones, facts or absent.

**Write.** `crates/vibe-requirements/src/change/model.rs`, `crates/vibe-requirements/src/change/model/documents.rs`, `crates/vibe-requirements/src/change/documents_cases.rs`, `crates/vibe-requirements/src/change/mod.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-requirements --lib change::documents_cases`

**Depends on.** POLY-OVERLAY-MODEL-1

**Read first.**
- `crates/vibe-requirements/src/change/model.rs` (from POLY-OVERLAY-MODEL-1: `ChangeModel`, `ModelError`, `read_change_model`)
- `crates/vibe-requirements/src/change/model_cases.rs` (from POLY-OVERLAY-MODEL-1: `fixture`, `PAYLOAD_OP1`, `PAYLOAD_OP3`, `DELTA`)
- `crates/vibe-specdoc/src/doc.rs` (`SpecDoc`, `Title`, `Section`, `StatusEl`, `Block`, `Unit`, `Fact`)
- `crates/vibe-specdoc/src/xml_in_ids.rs` (one id namespace: title anchor, section ids and fact ids)
- `crates/vibe-specdoc/src/xml_out.rs` and `xml_out_emit.rs` (the canonical bytes `to_xml` writes; the fixture below is in that form)
- `crates/vibe-safefs/src/file/source_read.rs` (`Project::read_source_bytes(&self, relative: &str) -> Result<Option<Vec<u8>>>`)
- `progress_core::model::State` (`State::Void` marks a tombstone)

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-STEPS (step 1), spec://org.vibevm.core/vibevm/common/PROP-080#LIVE-UNIT. No status changes in this entry: LIVE-UNIT becomes impl/done with the target-state check in POLY-OVERLAY-PLAN-1.

**Decisions already made.**
- New child module `crates/vibe-requirements/src/change/model/documents.rs`, declared in `model.rs` as `mod documents;` with `pub use documents::{CurrentDocument, DocumentForm, DocumentSet, read_documents};` and `pub(crate) use documents::{find_section, is_tombstone, split_address, taken_ids};`. Line 1: `//! The current documents a change names, each read once before any check (PROP-080 step 1).` Line 2: `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#LIVE-UNIT");`.
- Items:
  - `#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum DocumentForm { Xml, Markdown }`.
  - `#[derive(Debug, Clone, PartialEq)] pub struct CurrentDocument { pub document: String, pub path: String, pub form: DocumentForm, pub bytes: Vec<u8>, pub doc: vibe_specdoc::doc::SpecDoc }` — `document` is the document path of the address (`common/SESSION`), `path` the node-relative file (`vibevm/vibespecs/common/SESSION.xml`, built with `vibe_core::machine_json_path` over `vibe_core::layout::current_specs_root()`), `bytes` the exact bytes read.
  - `#[derive(Debug, Clone, Default, PartialEq)] pub struct DocumentSet { pub documents: std::collections::BTreeMap<String, CurrentDocument> }` keyed by document path, with methods `pub fn get(&self, document: &str) -> Option<&CurrentDocument>`, `pub fn section(&self, address: &str) -> Option<&Section>` (the section with the address's id, live or tombstone, at any depth), `pub fn live_unit(&self, address: &str) -> Option<&Section>` (that section when it is not a tombstone), `pub fn is_taken(&self, address: &str) -> bool` (the id is the title anchor, a section id or a fact id of the document), `pub fn parent_of(&self, address: &str) -> Option<Option<String>>` (`None` when no section has the id, `Some(None)` for a top-level section, `Some(Some(parent_id))` otherwise; a parent section without id is reported as `Some(None)`).
  - `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-STEPS")] pub fn read_documents(selected: &vibe_workspace::SelectedWorkspace, model: &ChangeModel) -> Result<DocumentSet, ModelError>`.
  - `pub(crate) fn split_address(address: &str) -> Option<(String, Option<String>)>`: strip `spec://`, split at the first `#` (the rest is the id), split the path at `/`, drop the first two segments (`group`, `name`), join the rest with `/` as the document path; `None` when fewer than three segments.
  - `pub(crate) fn is_tombstone(section: &Section) -> bool` = `section.status.as_ref().is_some_and(|s| s.state == progress_core::model::State::Void)`.
  - `pub(crate) fn find_section<'a>(sections: &'a [Section], id: &str) -> Option<&'a Section>` (depth-first, document order).
  - `pub(crate) fn taken_ids(doc: &SpecDoc) -> std::collections::BTreeSet<String>`: the title id, every section id at every depth, and every `fact.id` of the units of `Block::Paragraph`, `Block::Quote`, `Block::List` items, `Block::Table` cells, `Block::Note` body and `Block::Figure` caption, in the preamble and in every section.
- `read_documents`: the document paths are those of every operation's `target` and `parent` (never `heir`), deduplicated. For each, read `<specs root>/<document>.xml` and `<specs root>/<document>.md` once each with `Project::read_source_bytes`. Both present: `ModelError::Document { path: <the .xml path>, reason: "one document has both an XML and a Markdown file" }`. Neither present: the document is not in the set (its units are absent). A read error: `ModelError::Document { path, reason: "document is unreadable" }`. Not UTF-8: reason `document is not UTF-8`. `.xml` is parsed with `vibe_specdoc::from_xml`, `.md` with `vibe_specdoc::from_markdown`; a parse error: reason `document does not parse`.
- `ModelError` in `model.rs` gains one variant:
```
    #[error(
        "violates REQ spec://org.vibevm.core/vibevm/common/PROP-080#FOLD-STEPS: document {path} cannot be read: {reason} ; fix: keep exactly one readable form of the document"
    )]
    Document { path: String, reason: &'static str },
```
- `change/mod.rs` re-exports `CurrentDocument, DocumentForm, DocumentSet, read_documents` from `model`.
- No `unwrap`/`expect` in production code. `documents.rs` and `documents_cases.rs` stay under 600 lines; `model.rs` grows by about 8 lines. clippy `-D warnings`.

**Tests and steps.**
1. Create `documents.rs`, add the `ModelError::Document` variant and the re-exports.
2. Create `documents_cases.rs` (declared `#[cfg(test)] mod documents_cases;` in `change/mod.rs`). It holds the shared fixture of every later fold test module. `pub(super) const ID: &str = "chg-0123456789abcdef0123456789abcdef";` and `pub(super) const SESSION: &str` with exactly these bytes (the canonical `to_xml` form, final newline included):
```
<?xml version="1.0" encoding="UTF-8"?>
<spec xmlns="https://vibevm.org/spec/1">
  <title>Session</title>
  <REQUIREMENTS title="Requirements">
    <IDLE-TIMEOUT title="Idle timeout" kind="req" key="Idle timeout">
      <p>The system SHALL end a session after 30 minutes without activity.</p>
      <ACTIVE-SESSION-IS-KEPT title="Active session is kept" kind="scenario" key="Active session is kept">
        <p>WHEN a request arrives within 30 minutes THEN the session stays open.</p>
      </ACTIVE-SESSION-IS-KEPT>
      <SESSION-ENDS-WHEN-IDLE title="Session ends when idle" kind="scenario" key="Session ends when idle">
        <p>WHEN no request arrives for 30 minutes THEN the session ends.</p>
      </SESSION-ENDS-WHEN-IDLE>
    </IDLE-TIMEOUT>
    <LEGACY-GRACE title="Legacy grace" kind="req" key="Legacy grace">
      <p>The system SHALL keep a grace period of 5 minutes.</p>
    </LEGACY-GRACE>
    <LOGOUT title="Logout" kind="req" key="Logout">
      <p>The system SHALL end a session on request.</p>
    </LOGOUT>
  </REQUIREMENTS>
</spec>
```
3. In `documents_cases.rs` add `pub(super) const ADDR: &str = "spec://org.fixture/alpha/common/SESSION";` and `pub(super) fn project(delta: &str, payloads: &[(&str, &str)], session: &str) -> tempfile::TempDir`: writes `vibe.toml` = `[project]\ngroup='org.fixture'\nname='alpha'\nversion='1.0.0'\n`; `<specs root>/common/SESSION.xml` = `session`; the change directory `<specs root>/changes/ID` with `change.toml` = the representative change-manifest corpus text (`include_str!` as in `model_cases.rs`), `intent.md` = `# Intent\n@fact:INTENT Shared intent.\n`, `acceptance.md` = `# Acceptance\n@fact:ACCEPT Local criterion.\n`, `delta.toml` = `delta`, and `payload/<name>` = text for each `(name, text)`. Add `pub(super) fn load(root: &tempfile::TempDir) -> (ChangeModel, DocumentSet)` = discover the selected workspace, `read_change_model`, `read_documents`, both unwrapped.
4. Test `documents_of_targets_and_parents_are_read_once` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#LIVE-UNIT")]`: delta `"schema = 1\n\n[[operation]]\nid = \"op-1\"\nclass = \"remove\"\ntarget = \"spec://org.fixture/alpha/common/SESSION#LEGACY-GRACE\"\n"`, no payloads, `SESSION`. Assert `docs.documents.len() == 1`; `docs.get("common/SESSION")` has `path == "vibevm/vibespecs/common/SESSION.xml"`, `form == DocumentForm::Xml`, `bytes == SESSION.as_bytes()`; `live_unit(&format!("{ADDR}#IDLE-TIMEOUT"))` is `Some`; `section(&format!("{ADDR}#REMEMBER-ME"))` is `None`; `is_taken(&format!("{ADDR}#REQUIREMENTS"))`; `parent_of(&format!("{ADDR}#IDLE-TIMEOUT")) == Some(Some("REQUIREMENTS".into()))`; `parent_of(&format!("{ADDR}#REQUIREMENTS")) == Some(None)`.
5. Test `tombstones_and_facts_are_taken_but_not_live` (same edge): session = `SESSION.replace("    <LOGOUT title=\"Logout\" kind=\"req\" key=\"Logout\">\n", "    <OLD-GRACE title=\"Old grace\">\n      <status stage=\"spec\" state=\"void\"/>\n    </OLD-GRACE>\n    <LOGOUT title=\"Logout\" kind=\"req\" key=\"Logout\">\n").replace("<p>The system SHALL end a session on request.</p>", "<p><GRACE-NOTE fact=\"true\">Grace note.</GRACE-NOTE></p>")`, same delta. Assert `live_unit(#OLD-GRACE)` is `None`, `section(#OLD-GRACE)` is `Some`, `is_taken(#OLD-GRACE)` and `is_taken(#GRACE-NOTE)` are true, `live_unit(#GRACE-NOTE)` is `None` (each address is `format!("{ADDR}#<id>")`).
6. Test `markdown_documents_are_read_and_pairs_refused` (same edge): with `SESSION`, delta `"schema = 1\n\n[[operation]]\nid = \"op-1\"\nclass = \"remove\"\ntarget = \"spec://org.fixture/alpha/common/LOGIN#LOCKOUT\"\n"`, also write `<specs root>/common/LOGIN.md` = `# Login\n\n## Lockout {#LOCKOUT}\n\nThe system SHALL lock an account after 5 failures.\n`. Then `docs.get("common/LOGIN").unwrap().form == DocumentForm::Markdown` and `live_unit("spec://org.fixture/alpha/common/LOGIN#LOCKOUT")` is `Some`. Write `<specs root>/common/LOGIN.xml` = `SESSION` too; `read_documents` now returns `Err(ModelError::Document { reason, .. })` with `reason == "one document has both an XML and a Markdown file"`. Run the check, `cargo fmt -p vibe-requirements` and `cargo clippy -p vibe-requirements --all-targets -- -D warnings`.

**Not in this entry.** Freshness and pins (POLY-OVERLAY-PINS-1), applying operations, writing any file, and documents of dependencies (a target never names another coordinate).

Entries that write `crates/vibe-requirements/src/change/mod.rs` or `crates/vibe-requirements/src/change/model.rs` run one after another.
