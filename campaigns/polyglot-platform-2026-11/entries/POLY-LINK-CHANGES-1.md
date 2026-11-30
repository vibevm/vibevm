# POLY-LINK-CHANGES-1

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe_requirements::change::read_dialect_changes(selected)` lowers every dialect row of the selected node in memory and returns each open change in the change model (the change name as id, operations with full `spec://` addresses and the pins of `vibe-change.toml` as `base`, payload units, the diagnostics of the change directory) with the baseline documents its operations target, and `dialect_operation_states` gives each operation `fresh`, `stale` or `unknown` and its already-applied mark by the native rules, a rename taking the id `encode_title(to_key)`.

**Write.** `crates/vibe-requirements/src/change/model.rs`, `crates/vibe-requirements/src/change/model/dialect.rs` (new), `crates/vibe-requirements/src/change/freshness.rs`, `crates/vibe-requirements/src/change/mod.rs`, `crates/vibe-requirements/src/change/dialect_change_cases.rs` (new), `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml`, `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-requirements --lib change::dialect_change_cases`

**Depends on.** POLY-OVERLAY-PINS, POLY-OPENSPEC-CHANGE, POLY-SPECKIT-SPEC, POLY-DIALECT-SCAN, POLY-DIALECT-ROW, POLY-NAMES-CODEC, POLY-MODEL-UNITS

**Read first.**
- `crates/vibe-requirements/src/change/model.rs` (exists once POLY-OVERLAY-MODEL is done): `PayloadUnit { operation, path, bytes, section }`, `ChangeModel::payload_of`, `ModelError` (its variants `Saved`, `Delta`, `Unavailable(String)`, `Document { path, reason }` and its house message form), the lines `mod documents;`, `pub use documents::{..};` and `pub(crate) use documents::{find_section, is_tombstone, split_address, taken_ids};`
- `crates/vibe-requirements/src/change/model/documents.rs` (POLY-OVERLAY-MODEL-2): `DocumentSet` (derives `Default`; field `documents: BTreeMap<String, CurrentDocument>`, and `mounts` once POLY-OVERLAY-PLAN-6 is done), `get`, `section`, `live_unit`, `CurrentDocument { document, path, form, bytes, doc }`, `DocumentForm`, `split_address`
- `crates/vibe-requirements/src/change/freshness.rs` (POLY-OVERLAY-PINS-1): `operation_states`, `already_applied` (called by the fold), `OperationState`, `Freshness`, `change_freshness`, the imports of `Section` and `Operation`
- `crates/vibe-dialect/src/recipe.rs` (POLY-DIALECT-CRATE, POLY-OPENSPEC-CHANGE): `LoweredChange { name, space, directory, operations, questions, work_items, roles }`, `LoweredOperation { id, class, document, target, parent, base, to_key, reason, heir, payload, source, start_line, end_line }`, `LoweredDocument { path, space, change, source, doc, units }`, `Space`, `SourceTree`; the registry functions `vibe_dialect::recipe` and `vibe_dialect::area`
- `crates/vibe-facts/src/scan/dialect.rs` (POLY-DIALECT-SCAN-1 and -2): `capture_dialect_tree(node_root, directory, area, node_rows) -> Result<SourceTree, RegistryError>` (the held no-follow walker; links are left out), and step 4 of SCAN-2's `with_dialect_sources` (the digest-only recheck this entry repeats); `crates/vibe-facts/src/scan.rs`: `SourceFileWitness::of(path, raw)` (`pub`, re-exported as `vibe_facts::SourceFileWitness`, derives `PartialEq`)
- `crates/vibe-core/src/manifest/source_descriptor/mod.rs` (POLY-DIALECT-ROW): `dialect_rows(manifest) -> Vec<(&SourceDescriptor, &DialectSource)>`, `DialectSource { dialect, edition, mount }`, `SourceDescriptor::selector().path()`
- `crates/vibe-workspace/src/lib.rs`: `Workspace::iter_nodes() -> impl Iterator<Item = (&str, &Manifest)>` (the root as `"."`; `SelectedWorkspace { workspace, selected_root, selected }` is in `discovery.rs`)
- `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml`: CHANGE-MODEL-STORAGE-FORMS, FRESHNESS-OF-AN-OPERATION, ALREADY-APPLIED, OPERATION-RENAME (the dialect sentence); the PROP-081 and PROP-082 facts the decisions cite are quoted there

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-MODEL-STORAGE-FORMS, spec://org.vibevm.core/vibevm/common/PROP-078#UNIT-DIGEST-USE, and in part spec://org.vibevm.core/vibevm/common/PROP-080#FRESHNESS-OF-AN-OPERATION, spec://org.vibevm.core/vibevm/common/PROP-080#ALREADY-APPLIED, spec://org.vibevm.core/vibevm/common/PROP-082#FOLD-CURRENT-DOCUMENTS, spec://org.vibevm.core/vibevm/common/PROP-081#HOST-QUERIES-READ-SOURCES, spec://org.vibevm.core/vibevm/common/PROP-081#UNSUPPORTED-EDITION-REFUSES, spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-SOURCE-TREE (the query's capture and recheck; POLY-DIALECT-MIRROR-3 flips it). Status: CHANGE-MODEL-STORAGE-FORMS (both storage forms are now read into the model) and UNIT-DIGEST-USE (the native pins of POLY-OVERLAY-PINS, the dialect pins of this entry and the `digest` member of POLY-MODEL-UNITS are all the unit digest) become impl/done in this entry (step 6). PROP-080 CHANGE-MODEL stays spec/done until `pin`, `apply` and `close` read dialect changes (POLY-WRITEBACK).

**Decisions already made.**
- Where the model of a dialect change lives: the new child module `change/model/dialect.rs`, declared in `model.rs` as `mod dialect;` with `pub use dialect::{DialectChange, DialectChanges, dialect_operation_states, read_dialect_changes};`; `change/mod.rs` adds the same four names to its `pub use model::{..};` line. A dialect change is not a `ChangeModel` (that type carries the native `change.toml`); it carries the same parts of PROP-080 CHANGE-MODEL (id, operations, payload, diagnostics) with the same types `Operation`, `PayloadUnit` and `vibe_dialect::Diagnostic`, so freshness and, later, the fold of POLY-WRITEBACK reuse one rule set.
- Only open changes (`Space::Change`) are read; an archived change (`Space::Closed`) is no change of any command (PROP-082 ARCHIVE-DISCOVERY). A Spec Kit feature is an open change without operations (PROP-083 FEATURE-IS-A-CHANGE-SPACE).
- The current documents are the documents of space `Baseline` of the same lowering (PROP-082 FOLD-CURRENT-DOCUMENTS, PROP-081 HOST-QUERIES-READ-SOURCES): the mirror is never read. The skeleton of PROP-082 PATCH-NEW-CAPABILITY is not built here: it holds only a Purpose and an empty Requirements section, so it changes no freshness and no already-applied mark; the fold of POLY-WRITEBACK builds it.
- Addresses (PROP-081 RECIPE-TYPES, PROP-082 DELTA-TARGET-ADDRESSES): with `coordinate = manifest.consumer_node().map(|node| node.coordinate()).unwrap_or_default()` and `doc = format!("spec://{coordinate}/{mount}/{document}")`, a target is `{doc}#{target}`; a parent is `{doc}#{parent}`, or `doc` itself for an `Add` or `Move` without parent, or `None`. A document of the set is keyed by `split_address(&doc)`'s document path, the same function `DocumentSet::get`, `section` and `live_unit` apply to an address, so keys and addresses always agree (`openspec/session` for the mount `openspec` and the capability `session`).
- `read.documents.mounts` (the field POLY-OVERLAY-PLAN-6 adds) stays empty: `DialectChanges::default()` gives an empty list and nothing here fills it. That list feeds the refusal of a native change that targets a lowered tree; the documents of this set are the lowered documents themselves, and the dialect fold of POLY-WRITEBACK reads this set, so a filled list would refuse every dialect operation.
- A `CurrentDocument` of a lowered document: `document` is that key, `path` the node path of its source file (`openspec/specs/session/spec.md`), `form` `DocumentForm::Markdown` (the source is Markdown; nothing writes a dialect document through this set), `bytes` the exact bytes of the source file from the captured tree, `doc` the lowered pivot document.
- A pin is `base`: `None` gives `BasePin::Unpinned`, `Some("absent")` gives `BasePin::Absent`, any other `Some(d)` gives `BasePin::Digest(d)` (the recipe already refused a malformed pins file, POLY-OPENSPEC-CHANGE-6).
- Rename under the title policy (PROP-080 OPERATION-RENAME, PROP-079): the new id of a dialect rename is `vibe_specdoc::names::encode_title(to_key)` (signature `pub fn encode_title(key: &str) -> Result<String, NameError>`); every edition of this campaign uses the title policy. The recipe gives no operation for a key the codec refuses, so the `Err` arm is never taken; it gives no new id, and the rename then is never already applied.
- An edition without a recipe refuses the whole read (PROP-081 UNSUPPORTED-EDITION-REFUSES: a query answers with a refusal, not with an incomplete result). `ModelError` in `model.rs` gains, after its last variant:
  ```rust
      #[error(
          "violates REQ spec://org.vibevm.core/vibevm/common/PROP-081#UNSUPPORTED-EDITION-REFUSES: unsupported-edition: the source row for `{directory}` names the dialect edition `{dialect}/{edition}`, which this vibe does not read; `vibe dialect list` shows the editions it reads ; fix: declare a dialect edition that `vibe dialect list` shows"
      )]
      UnsupportedEdition {
          directory: String,
          dialect: String,
          edition: String,
      },
      #[error(
          "violates REQ spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-SOURCE-TREE: the files of dialect source `{directory}` changed while they were observed ; fix: run the command again once the files no longer change"
      )]
      SourceChanged { directory: String },
  ```
  `grep -rn "ModelError::" crates` before the edit: a `match` without a wildcard arm over `ModelError` gets an arm for each new variant (none is expected; the tests use `matches!` or `_`).
- Capture and recheck (PROP-081 DIALECT-SOURCE-TREE as amended: the bytes are captured once through the held no-follow source read, a query rechecks digests only after lowering, a symbolic link is never followed). The files of every row are captured with `vibe_facts::capture_dialect_tree` (POLY-DIALECT-SCAN-1), the one host walker: it holds the canonical node root with `vibe_safefs`, lists and reads no-follow and leaves every link out. This entry reads no dialect file with `std::fs` and has no walker of its own. Before `read_dialect_changes` answers, it rechecks as POLY-DIALECT-SCAN-2 does: it captures every row again with the same function and compares the `(path, digest)` witnesses, `vibe_facts::SourceFileWitness::of(<node path>, &bytes)`, with those of the first capture; the recaptured bytes are only hashed, never lowered; a difference refuses with `ModelError::SourceChanged`. (The held root of SCAN-2's own capture and recheck is private to `vibe-facts`; the public `capture_dialect_tree` holds the node root again for each call.)
- `freshness.rs`, one rule set for both forms. (a) New `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#ALREADY-APPLIED")] pub(crate) fn already_applied_to(op: &Operation, payload: Option<&Section>, docs: &DocumentSet, new_id: Option<&str>) -> bool` holds the rules `already_applied` holds today with two substitutions: the payload unit is `payload` where `already_applied` took the section of `model.payload_of(&op.id)`, and the `rename` rule reads "`docs.live_unit(&op.target)` is `None`, `new_id` is `Some(id)` and `docs.live_unit(&format!("{}#{id}", <target before #>))` is `Some`". (b) `already_applied(op, model, docs)` keeps its signature, its edge and its callers; its body becomes `already_applied_to(op, model.payload_of(&op.id).map(|unit| &unit.section), docs, op.to_key.as_deref())`. (c) New `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#FRESHNESS-OF-AN-OPERATION")] pub(crate) fn state_of(op: &Operation, payload: Option<&Section>, docs: &DocumentSet, new_id: Option<&str>) -> OperationState` builds what `operation_states` builds today for one operation, with `already_applied: already_applied_to(op, payload, docs, new_id)`. (d) The body of `operation_states` becomes `model.operations.iter().map(|op| state_of(op, model.payload_of(&op.id).map(|unit| &unit.section), docs, op.to_key.as_deref())).collect()`. Native behaviour does not change: `freshness_cases` and every fold test stay green.
- `change/model/dialect.rs`, exactly:
  ```rust
  //! The dialect storage form of the change model (PROP-080 ##CHANGE-MODEL-STORAGE-FORMS):
  //! every open change that a recipe finds in a dialect source of the selected
  //! node, lowered in memory from the source files each time it is read
  //! (PROP-081 ##HOST-QUERIES-READ-SOURCES). Reading writes nothing.

  specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-MODEL-STORAGE-FORMS");

  use specmark::spec;
  use vibe_core::manifest::change::{BasePin, Operation, OperationClass};
  use vibe_core::manifest::{DialectSource, SourceDescriptor};
  use vibe_dialect::{AreaPath, Diagnostic, LoweredChange, SourceTree, Space};
  use vibe_facts::SourceFileWitness;

  use super::{CurrentDocument, DocumentForm, DocumentSet, ModelError, PayloadUnit, split_address};
  use crate::change::OperationState;

  /// One open change of a dialect source of the selected node, in the change
  /// model of PROP-080: its id is the change name the edition gives.
  #[derive(Debug, Clone, PartialEq)]
  pub struct DialectChange {
      /// The change name (`shorten-idle-timeout`, `007-remember-me`).
      pub id: String,
      pub dialect: String,
      pub edition: String,
      pub mount: String,
      /// The change directory relative to the node root.
      pub directory: String,
      /// The operations with full `spec://` addresses and their pins as `base`.
      pub operations: Vec<Operation>,
      /// One unit per operation that brings one; `path` is the node path of its source file.
      pub payload: Vec<PayloadUnit>,
      /// The diagnostics of the lowering whose file lies in the change directory, as node paths.
      pub diagnostics: Vec<Diagnostic>,
      /// The change as the recipe gave it: names below the mount, files below the declared directory.
      pub lowered: LoweredChange,
  }

  impl DialectChange {
      /// The payload unit of one operation.
      pub fn payload_of(&self, operation: &str) -> Option<&PayloadUnit> {
          self.payload.iter().find(|unit| unit.operation == operation)
      }
  }

  /// Every open dialect change of the selected node, and the baseline documents
  /// of its dialect sources that their operations are evaluated against.
  #[derive(Debug, Clone, Default, PartialEq)]
  pub struct DialectChanges {
      pub changes: Vec<DialectChange>,
      pub documents: DocumentSet,
  }

  /// The node path of `file`, a path below the declared directory `directory`.
  fn node_path(directory: &str, file: &str) -> String {
      if directory == "." {
          file.to_string()
      } else {
          format!("{directory}/{file}")
      }
  }

  /// One row as first captured: what the recheck captures again and compares.
  struct Captured<'a> {
      directory: &'a str,
      area: &'static [AreaPath],
      witnesses: Vec<SourceFileWitness>,
  }

  /// The `(path, digest)` witnesses of a captured tree, by node path (PROP-081
  /// ##DIALECT-SOURCE-TREE: the recheck compares digests only).
  fn witnesses(directory: &str, tree: &SourceTree) -> Vec<SourceFileWitness> {
      tree.files
          .iter()
          .map(|file| SourceFileWitness::of(node_path(directory, &file.path), &file.bytes))
          .collect()
  }

  fn file_bytes(tree: &SourceTree, path: &str) -> Vec<u8> {
      tree.files
          .iter()
          .find(|file| file.path == path)
          .map(|file| file.bytes.clone())
          .unwrap_or_default()
  }

  /// Lowers every dialect row of the selected node in memory, rows in manifest
  /// order and changes in the order of their recipe, and reads each open change
  /// into the change model together with the baseline documents of the rows.
  /// The files are captured through the held no-follow read of
  /// `vibe_facts::capture_dialect_tree` and rechecked before the answer.
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-MODEL-STORAGE-FORMS")]
  pub fn read_dialect_changes(
      selected: &vibe_workspace::SelectedWorkspace,
  ) -> Result<DialectChanges, ModelError> {
      let mut read = DialectChanges::default();
      let Some((_, manifest)) = selected
          .workspace
          .iter_nodes()
          .find(|(node, _)| *node == selected.selected.as_str())
      else {
          return Ok(read);
      };
      let node_rows: &[SourceDescriptor] = match &manifest.package {
          Some(package) => package.sources.as_deref(),
          None => manifest.project.as_ref().and_then(|project| project.sources.as_deref()),
      }
      .unwrap_or(&[]);
      let coordinate = manifest
          .consumer_node()
          .map(|node| node.coordinate())
          .unwrap_or_default();
      let mut captured = Vec::new();
      for (row, source) in vibe_core::manifest::dialect_rows(manifest) {
          let directory = row.selector().path();
          let (Some(recipe), Some(area)) = (
              vibe_dialect::recipe(&source.dialect, &source.edition),
              vibe_dialect::area(&source.dialect, &source.edition),
          ) else {
              return Err(ModelError::UnsupportedEdition {
                  directory: directory.to_string(),
                  dialect: source.dialect.clone(),
                  edition: source.edition.clone(),
              });
          };
          let tree =
              vibe_facts::capture_dialect_tree(&selected.selected_root, directory, area, node_rows)
                  .map_err(|_| ModelError::Unavailable(directory.to_string()))?;
          captured.push(Captured {
              directory,
              area,
              witnesses: witnesses(directory, &tree),
          });
          let lowered = recipe.lower(&tree);
          for document in lowered.documents.iter().filter(|document| document.space == Space::Baseline) {
              let address = format!("spec://{coordinate}/{}/{}", source.mount, document.path);
              let Some((key, _)) = split_address(&address) else {
                  continue;
              };
              read.documents.documents.insert(
                  key.clone(),
                  CurrentDocument {
                      document: key,
                      path: node_path(directory, &document.source),
                      form: DocumentForm::Markdown,
                      bytes: file_bytes(&tree, &document.source),
                      doc: document.doc.clone(),
                  },
              );
          }
          for change in lowered.changes.iter().filter(|change| change.space == Space::Change) {
              read.changes.push(dialect_change(
                  change,
                  directory,
                  source,
                  &coordinate,
                  &tree,
                  &lowered.diagnostics,
              ));
          }
      }
      // PROP-081 ##DIALECT-SOURCE-TREE: before answering, capture every row
      // again through the same walker and compare digests only; these bytes
      // are never lowered.
      for row in &captured {
          let again =
              vibe_facts::capture_dialect_tree(&selected.selected_root, row.directory, row.area, node_rows)
                  .map_err(|_| ModelError::Unavailable(row.directory.to_string()))?;
          if witnesses(row.directory, &again) != row.witnesses {
              return Err(ModelError::SourceChanged {
                  directory: row.directory.to_string(),
              });
          }
      }
      Ok(read)
  }

  fn dialect_change(
      change: &LoweredChange,
      directory: &str,
      source: &DialectSource,
      coordinate: &str,
      tree: &SourceTree,
      diagnostics: &[Diagnostic],
  ) -> DialectChange {
      let mut operations = Vec::new();
      let mut payload = Vec::new();
      for lowered in &change.operations {
          let document = format!("spec://{coordinate}/{}/{}", source.mount, lowered.document);
          let file = node_path(directory, &lowered.source);
          if let Some(section) = &lowered.payload {
              payload.push(PayloadUnit {
                  operation: lowered.id.clone(),
                  path: file.clone(),
                  bytes: file_bytes(tree, &lowered.source),
                  section: section.clone(),
              });
          }
          operations.push(Operation {
              id: lowered.id.clone(),
              class: lowered.class,
              target: format!("{document}#{}", lowered.target),
              parent: match (&lowered.parent, lowered.class) {
                  (Some(parent), _) => Some(format!("{document}#{parent}")),
                  (None, OperationClass::Add | OperationClass::Move) => Some(document.clone()),
                  (None, _) => None,
              },
              base: match lowered.base.as_deref() {
                  None => BasePin::Unpinned,
                  Some("absent") => BasePin::Absent,
                  Some(digest) => BasePin::Digest(digest.to_string()),
              },
              to_key: lowered.to_key.clone(),
              reason: lowered.reason.clone(),
              heir: lowered.heir.clone(),
              payload: lowered.payload.as_ref().map(|_| file.clone()),
          });
      }
      let prefix = format!("{}/", change.directory);
      let diagnostics = diagnostics
          .iter()
          .filter(|diagnostic| {
              diagnostic
                  .file
                  .as_deref()
                  .is_some_and(|file| file.starts_with(&prefix))
          })
          .map(|diagnostic| Diagnostic {
              file: diagnostic.file.as_deref().map(|file| node_path(directory, file)),
              ..diagnostic.clone()
          })
          .collect();
      DialectChange {
          id: change.name.clone(),
          dialect: source.dialect.clone(),
          edition: source.edition.clone(),
          mount: source.mount.clone(),
          directory: node_path(directory, &change.directory),
          operations,
          payload,
          diagnostics,
          lowered: change.clone(),
      }
  }

  /// The freshness and the already-applied mark of every operation of a
  /// dialect change against `docs`, by the rules of native changes; a rename
  /// gives its unit the id of the title policy, `encode_title(to_key)`.
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#FRESHNESS-OF-AN-OPERATION")]
  pub fn dialect_operation_states(change: &DialectChange, docs: &DocumentSet) -> Vec<OperationState> {
      change
          .operations
          .iter()
          .map(|operation| {
              let new_id = operation
                  .to_key
                  .as_deref()
                  .and_then(|key| vibe_specdoc::names::encode_title(key).ok());
              crate::change::freshness::state_of(
                  operation,
                  change.payload_of(&operation.id).map(|unit| &unit.section),
                  docs,
                  new_id.as_deref(),
              )
          })
          .collect()
  }
  ```
  (Calling `lower` on the `&'static dyn LoweringRecipe` needs no `use` of the trait: the methods of a trait object's trait are found without it. `freshness` is a private module of `change`, which `change::model::dialect` may reach.)
- Gates: vibe-requirements is gated: no `unwrap`/`expect` in production code (`unwrap_or_default` and `let .. else` are used); `ModelError` keeps its `#[spec]` edge and the new message cites `spec://`; the new file starts with `specmark::scope!`; the items are not in `lib.rs`, so no doctest is needed. File budget 600: `dialect.rs` ends near 270 lines; `model.rs` grows by about 12 lines; `freshness.rs` grows by about 15 (`wc -l` it before and after). `dialect_change` has six parameters (clippy's limit is seven). `cargo clippy -p vibe-requirements --all-targets -- -D warnings`. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Edit `freshness.rs` as decided; run `cargo test -p vibe-requirements --lib change::` and see it stay green before going on.
2. Add the `ModelError` variant, `mod dialect;` and its `pub use` line to `model.rs`, create `model/dialect.rs`, add the four names to the `pub use model::{..};` line of `change/mod.rs` and `#[cfg(test)] mod dialect_change_cases;` there.
3. Create `change/dialect_change_cases.rs` with `use super::*;`, `use std::fs;`, `use std::path::Path;`, `use vibe_dialect::Severity;` and these items (each text constant is exactly the lines shown; they are `pub(super)` because POLY-LINK-CHANGES-2 and its fixtures reuse them):
   ```rust
   pub(super) const MANIFEST: &str = concat!(
       "[project]\n", "group = \"org.acme\"\n", "name = \"auth\"\n", "version = \"1.0.0\"\n", "\n",
       "[[project.sources]]\n", "directory = \"openspec\"\n", "media = \"text/markdown\"\n",
       "interpretation = \"dialect\"\n", "role = \"spec\"\n", "loading = \"scan\"\n",
       "dialect = \"openspec\"\n", "edition = \"2.2\"\n", "mount = \"openspec\"\n", "\n",
       "[[project.sources]]\n", "directory = \".\"\n", "media = \"text/markdown\"\n",
       "interpretation = \"dialect\"\n", "role = \"spec\"\n", "loading = \"scan\"\n",
       "dialect = \"speckit\"\n", "edition = \"1.4\"\n", "mount = \"speckit\"\n",
   );
   pub(super) const SESSION: &str = concat!(
       "# Session\n", "\n", "## Purpose\n", "\n",
       "Sessions keep a user signed in between requests and end when the user is away.\n", "\n",
       "## Requirements\n", "\n", "### Requirement: Idle timeout\n", "\n",
       "The system SHALL end a session after 15 minutes without activity.\n", "\n",
       "#### Scenario: Active session is kept\n", "\n",
       "- **WHEN** a request arrives within 15 minutes\n", "- **THEN** the session stays open\n", "\n",
       "#### Scenario: Session ends when idle\n", "\n",
       "- **WHEN** no request arrives for 15 minutes\n", "- **THEN** the session is closed\n",
   );
   pub(super) const REMEMBER: &str = concat!(
       "## ADDED Requirements\n", "\n", "### Requirement: Remember me\n", "\n",
       "The system SHALL remember a signed-in user for 30 days.\n", "\n",
       "#### Scenario: Returning user\n", "\n",
       "- **WHEN** the user returns within 30 days\n", "- **THEN** the user is still signed in\n",
   );
   pub(super) const SHORTEN: &str = concat!(
       "## MODIFIED Requirements\n", "\n", "### Requirement: Idle timeout\n", "\n",
       "The system SHALL end a session after 10 minutes without activity.\n", "\n",
       "#### Scenario: Active session is kept\n", "\n",
       "- **WHEN** a request arrives within 10 minutes\n", "- **THEN** the session stays open\n", "\n",
       "#### Scenario: Session ends when idle\n", "\n",
       "- **WHEN** no request arrives for 10 minutes\n", "- **THEN** the session is closed\n",
   );
   pub(super) const RENAME: &str = concat!(
       "## RENAMED Requirements\n", "\n",
       "- FROM: ### Requirement: Idle timeout\n", "- TO: ### Requirement: Session timeout\n",
   );
   pub(super) const FEATURE: &str = "# Feature Specification: Remember me\n";
   pub(super) const DOC: &str = "spec://org.acme/auth/openspec/session";

   pub(super) fn write(root: &Path, path: &str, text: &str) {
       let file = root.join(path);
       fs::create_dir_all(file.parent().unwrap()).unwrap();
       fs::write(file, text).unwrap();
   }

   /// The project `org.acme/auth` with an OpenSpec row, a Spec Kit row at the
   /// root, one capability spec, one feature, and the given change files below
   /// `openspec/changes/`.
   pub(super) fn project(changes: &[(&str, &str)]) -> tempfile::TempDir {
       let root = tempfile::tempdir().unwrap();
       write(root.path(), "vibe.toml", MANIFEST);
       write(root.path(), "openspec/specs/session/spec.md", SESSION);
       write(root.path(), "specs/007-remember-me/spec.md", FEATURE);
       for (path, text) in changes {
           write(root.path(), &format!("openspec/changes/{path}"), text);
       }
       root
   }

   pub(super) fn read(root: &tempfile::TempDir) -> DialectChanges {
       read_dialect_changes(&vibe_workspace::Workspace::discover_selected(root.path()).unwrap()).unwrap()
   }

   pub(super) fn states(read: &DialectChanges, id: &str) -> Vec<OperationState> {
       let change = read.changes.iter().find(|change| change.id == id).unwrap();
       dialect_operation_states(change, &read.documents)
   }

   pub(super) fn pins(digest: &str) -> String {
       let recipe = vibe_dialect::recipe("openspec", "2.2").unwrap().id();
       format!("schema = 1\nrecipe = \"{recipe}\"\n\n[[pin]]\ncapability = \"session\"\nclass = \"replace\"\nkey = \"Idle timeout\"\nbase = \"{digest}\"\n")
   }
   ```
4. Tests, each with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#<FACT>")]`, the fact in brackets:
   - `dialect_changes_are_read_into_the_model` [CHANGE-MODEL-STORAGE-FORMS]: `let read = read(&project(&[("broken/specs/spec.md", "## ADDED Requirements\n"), ("remember-me/specs/session/spec.md", REMEMBER), ("shorten-idle-timeout/specs/session/spec.md", SHORTEN)]));`. The changes as `(id, dialect, edition, mount, directory)` are exactly `("broken", "openspec", "2.2", "openspec", "openspec/changes/broken")`, `("remember-me", "openspec", "2.2", "openspec", "openspec/changes/remember-me")`, `("shorten-idle-timeout", "openspec", "2.2", "openspec", "openspec/changes/shorten-idle-timeout")`, `("007-remember-me", "speckit", "1.4", "speckit", "specs/007-remember-me")`. `read.changes[1].operations == vec![Operation { id: "op-add-a141df1ee0b8".into(), class: OperationClass::Add, target: format!("{DOC}#Remember_me"), parent: Some(format!("{DOC}#Requirements")), base: BasePin::Unpinned, to_key: None, reason: None, heir: None, payload: Some("openspec/changes/remember-me/specs/session/spec.md".into()) }]`; its `payload_of("op-add-a141df1ee0b8")` has that `path`, `bytes == REMEMBER.as_bytes()` and `section.id.as_deref() == Some("Remember_me")`; its `lowered.name == "remember-me"`. `read.changes[2].operations` has one element with `id == "op-replace-617b4267f15a"`, `class == OperationClass::Replace`, `target == format!("{DOC}#Idle_timeout")`, `parent == None`, `base == BasePin::Unpinned`. `read.changes[3]` has no operation and no payload unit. The changes 1 to 3 have no diagnostic; `read.changes[0].diagnostics` has exactly one element with `severity == Severity::Error`, `code == "unsupported-construct"`, `file.as_deref() == Some("openspec/changes/broken/specs/spec.md")`, `start_line == None`, and a message that starts with `` `changes/broken/specs/spec.md` is not read as a delta spec ``. The keys of `read.documents.documents` are exactly `["openspec/session"]`; `read.documents.get("openspec/session")` has `path == "openspec/specs/session/spec.md"` and `bytes == SESSION.as_bytes()`; `read.documents.live_unit(&format!("{DOC}#Idle_timeout"))` is `Some`.
   - `dialect_operations_follow_their_pins` [FRESHNESS-OF-AN-OPERATION]: on `project(&[("remember-me/specs/session/spec.md", REMEMBER), ("shorten-idle-timeout/specs/session/spec.md", SHORTEN)])`, `let first = read(&root);`: `states(&first, "remember-me")` has one state with `id == "op-add-a141df1ee0b8"`, `freshness == Freshness::Unknown`, `already_applied == false`, `current == "absent"`, and `change_freshness` of it is `Unknown`. `let digest = vibe_specdoc::unit_digest(first.documents.live_unit(&format!("{DOC}#Idle_timeout")).unwrap());` then write `openspec/changes/shorten-idle-timeout/vibe-change.toml` = `pins(&digest)`; read again: the operation of `shorten-idle-timeout` has `base == BasePin::Digest(digest.clone())` and its state is `Fresh`, not already applied, `current == digest`. Write `openspec/specs/session/spec.md` = `SESSION.replace("after 15 minutes", "after 20 minutes")`; read again: the state is `Stale`, `current != digest`, `change_freshness` is `Stale`, and `serde_json::to_value(&state).unwrap()["freshness"] == "stale"`.
   - `a_rename_takes_the_id_of_the_title_policy` [ALREADY-APPLIED]: on `project(&[("rename-idle-timeout/specs/session/spec.md", RENAME)])`, `read.changes[0].operations == vec![Operation { id: "op-rename-617b4267f15a".into(), class: OperationClass::Rename, target: format!("{DOC}#Idle_timeout"), parent: None, base: BasePin::Unpinned, to_key: Some("Session timeout".into()), reason: None, heir: None, payload: None }]` and its state is `Unknown` and not already applied. Write `openspec/specs/session/spec.md` = `SESSION.replace("### Requirement: Idle timeout", "### Requirement: Session timeout")`; read again: `live_unit(&format!("{DOC}#Session_timeout"))` is `Some`, the state is already applied, and `change_freshness` of the states is `Fresh`.
   - `an_edition_without_a_recipe_is_refused` [CHANGE-MODEL-STORAGE-FORMS]: on `project(&[])`, write `vibe.toml` = `MANIFEST.replace("edition = \"2.2\"", "edition = \"9.9\"")`; `read_dialect_changes(..)` is `Err(error)` with `matches!(error, ModelError::UnsupportedEdition { .. })` and `error.to_string().starts_with("violates REQ spec://org.vibevm.core/vibevm/common/PROP-081#UNSUPPORTED-EDITION-REFUSES: unsupported-edition: the source row for `openspec` names the dialect edition `openspec/9.9`, which this vibe does not read")`. A second temporary directory with only `vibe.toml` = `[project]\ngroup = "org.acme"\nname = "auth"\nversion = "1.0.0"\n` gives `DialectChanges::default()`.
   - `a_link_inside_the_declared_directory_is_left_out` [CHANGE-MODEL-STORAGE-FORMS], with `#[cfg(unix)]` and also `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-SOURCE-TREE")]`: `let root = project(&[("remember-me/specs/session/spec.md", REMEMBER)]);` and `let outside = tempfile::tempdir().unwrap();`; `write(outside.path(), "linked/specs/session/spec.md", SHORTEN)` and `write(outside.path(), "billing/spec.md", SESSION)`; then `std::os::unix::fs::symlink(outside.path().join("linked"), root.path().join("openspec/changes/linked")).unwrap()` and `std::os::unix::fs::symlink(outside.path().join("billing"), root.path().join("openspec/specs/billing")).unwrap()`. `let read = read(&root);`: the ids of `read.changes` are exactly `["remember-me", "007-remember-me"]` (no change `linked`), and the keys of `read.documents.documents` are exactly `["openspec/session"]` (no document `openspec/billing`): the walker leaves both links out without following them, so no byte from outside the project is lowered.
5. Run the check, then `cargo test -p vibe-requirements --lib change::`, `cargo fmt -p vibe-requirements` and `cargo clippy -p vibe-requirements --all-targets -- -D warnings`.
6. In `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml` change `<CHANGE-MODEL-STORAGE-FORMS fact="true" status="spec/done">` to `<CHANGE-MODEL-STORAGE-FORMS fact="true" status="impl/done">`; in `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml` change `<UNIT-DIGEST-USE fact="true" status="spec/done">` to `<UNIT-DIGEST-USE fact="true" status="impl/done">`. Change no other byte.

**Not in this entry.** The `vibe change list|show|check` documents (POLY-LINK-CHANGES-2), any command, writing `vibe-change.toml` (POLY-WRITEBACK-PINS), folding a dialect change, a borrowed fold view and the skeleton of a new capability (POLY-WRITEBACK; this entry only splits the freshness rules into `state_of` and `already_applied_to`), filling `DocumentSet::mounts`, a held handle shared by the capture and the recheck (`vibe-facts` offers only `capture_dialect_tree` for that), a test of a file that changes during the read, archived changes, and lowering the sources of a dependency.

Entries that write `crates/vibe-requirements/src/change/mod.rs`, `crates/vibe-requirements/src/change/model.rs`, `crates/vibe-requirements/src/change/freshness.rs`, `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml` or `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml` run one after another.
