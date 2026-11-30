# POLY-WRITEBACK-PINS-2

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe_requirements::change::plan_dialect_pins(read, change, refresh)` gives, for an open OpenSpec change, the `vibe-change-pin/1` report (the change's own diagnostics first), the node path of its `vibe-change.toml` and the canonical text to write (none when the bytes would not change), keeping existing pins without `refresh`, recomputing all with it, dropping pins of no operation, and marking the plan refused when the file is refused or was computed by another recipe and `refresh` is false.

**Write.** `crates/vibe-requirements/src/change/model/dialect.rs`, `crates/vibe-requirements/src/change/model.rs`, `crates/vibe-requirements/src/change/freshness.rs`, `crates/vibe-requirements/src/change/pin_dialect.rs` (new), `crates/vibe-requirements/src/change/mod.rs`, `crates/vibe-requirements/src/change/dialect_pin_cases.rs` (new)

**Check.** `bash tools/cargo-test-ran.sh -p vibe-requirements --lib change::dialect_pin_cases`

**Depends on.** POLY-WRITEBACK-PINS-1, POLY-LINK-CHANGES-2

**Read first.**
- `crates/vibe-requirements/src/change/model/dialect.rs` (exists once POLY-LINK-CHANGES-1 and -2 are done): `read_dialect_changes`, `Named`, `resolve`, the loop over `vibe_core::manifest::dialect_rows(manifest)` with its locals `directory`, `source`, `coordinate`, `tree`, `lowered`; `DialectChanges { changes, documents }` (derives `Debug, Clone, Default, PartialEq`); `DialectChange { id, dialect, edition, mount, directory, operations, payload, diagnostics, lowered }` (`directory` is the node path of the change directory, `lowered.directory` the same path below the declared directory).
- `crates/vibe-requirements/src/change/model.rs`: the lines `pub use dialect::{..};` and `pub(crate) use dialect::{Named, resolve};` (POLY-LINK-CHANGES-2: `pub(crate) enum Named<'a> { Native(&'a str), Dialect(&'a DialectChange) }` and `pub(crate) fn resolve<'a>(read: &'a DialectChanges, id: &'a str) -> Result<Named<'a>, ModelError>`, the one rule by which `vibe change show` and `check` name a change: `native:<id>` names the native change, `<mount>:<name>` the open change of the dialect row with that mount or else `NoChange`, and a bare id its one candidate among the native change of that id, which is a candidate only when `<specs root>/changes/<id>/change.toml` exists (`DialectChanges::native`), and the open dialect changes of that name; several candidates refuse with `AmbiguousChange`. This entry only makes `Named` and `resolve` public and restates no other part of the rule; callers act on the `Named` value it returns).
- `crates/vibe-requirements/src/change/freshness.rs` (POLY-OVERLAY-PINS-1, POLY-LINK-CHANGES-1): `plan_pins(model, docs, refresh) -> PinReport`, `PinReport { protocol, change, operations, diagnostics }`, `PinRow { id, before, after }`.
- `crates/vibe-requirements/src/change/mod.rs`: the `mod`, `pub use` and `#[cfg(test)] mod` lines.
- `crates/vibe-core/src/manifest/change/pins.rs` (POLY-OPENSPEC-CHANGE, POLY-WRITEBACK-PINS-1): `PINS_FILE`, `ChangePins { recipe, pins }`, `Pin { capability, class, key, base }`, `ChangePins::parse_str`, `ChangePins::render`.
- `crates/vibe-dialect/src/recipe.rs` (POLY-DIALECT-CRATE, POLY-OPENSPEC-CHANGE): `LoweredOperation { id, class, document, target, .. }`, `SourceTree`, `Lowered`; `vibe_dialect::recipe(dialect, edition)`.
- `crates/vibe-specdoc/src/names.rs` (POLY-NAMES-CODEC): `decode_title(id) -> Result<String, NameError>`, the exact inverse of `encode_title`.
- `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml` section `<pins>`: PINS-FILE, PIN-MATCHING, PINS-RECIPE, PINS-READ-REFUSALS, PIN-COMMAND-FOR-OPENSPEC; CHANGE-ERRORS-STOP-THE-FOLD in `<fold>`.

**Spec.** In part `spec://org.vibevm.core/vibevm/common/PROP-082#PIN-COMMAND-FOR-OPENSPEC` and `spec://org.vibevm.core/vibevm/common/PROP-080#PIN-DIALECT-STORAGE`. No status changes in this entry: the command that writes the file is POLY-WRITEBACK-PINS-3.

**Decisions already made.**
- The check before and after the work: no test module `dialect_pin_cases` exists today, so the filter matches nothing and the wrapper exits 1. After the work four tests run and pass.
- One read for every command that writes a dialect change: `read_dialect_changes` also returns what it read of each row, so that `pin`, `apply` and `close` use the same bytes for the model, the documents and the files they write. In `model/dialect.rs` add, after `DialectChanges`:
  ```rust
  /// One dialect row of the selected node as `read_dialect_changes` read it:
  /// its declared directory as written (`openspec`, or `.` for the node root),
  /// its dialect, edition and mount, the coordinate of the node, the captured
  /// source tree and its lowering.
  #[derive(Debug, Clone, PartialEq)]
  pub struct DialectSourceRead {
      pub directory: String,
      pub dialect: String,
      pub edition: String,
      pub mount: String,
      pub coordinate: String,
      pub tree: SourceTree,
      pub lowered: vibe_dialect::Lowered,
  }

  impl DialectChanges {
      /// The row a change was read from (a mount names one row of a manifest).
      pub fn source_of(&self, change: &DialectChange) -> Option<&DialectSourceRead> {
          self.sources.iter().find(|source| source.mount == change.mount)
      }
  }
  ```
  `DialectChanges` gains, as its last field (after `native` of POLY-LINK-CHANGES-2), `pub sources: Vec<DialectSourceRead>,` (its one literal, the first statement of `read_dialect_changes`, ends with `..DialectChanges::default()`, so it needs no edit; `grep -rn "DialectChanges {" crates` lists only it and the struct). In `read_dialect_changes`, as the last statement of the body of the loop over the rows, after the documents and the changes of the row were taken, push `DialectSourceRead { directory: directory.to_string(), dialect: source.dialect.clone(), edition: source.edition.clone(), mount: source.mount.clone(), coordinate: coordinate.clone(), tree, lowered }` (the `tree` and the `lowered` of the row move in; nothing borrows them after this point). `DialectSourceRead` joins the `pub use dialect::{..};` lines of `model.rs` and `change/mod.rs`.
- One naming rule for every `vibe change` verb: `pin`, `apply` and `close` resolve their id with the `resolve` of POLY-LINK-CHANGES-2, which `show` and `check` use. This entry makes it public: in `model/dialect.rs` `pub(crate) enum Named` becomes `pub enum Named` and `pub(crate) fn resolve` becomes `pub fn resolve` (nothing else of them changes); in `model.rs` `pub(crate) use dialect::{Named, resolve};` becomes `pub use dialect::{Named, resolve};`, and `change/mod.rs` adds `Named, resolve` to its `pub use model::{..};` line. The functions of this milestone take the resolved `&DialectChange`, never a name, so two rows with one change name can never be confused. The tests name the change in its qualified form, `openspec:shorten`.
- `freshness.rs`: the body of `plan_pins` moves into the new `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#PIN-COMMAND")] pub(crate) fn pin_report(change: &str, operations: &[Operation], docs: &DocumentSet, refresh: bool) -> PinReport`, which uses `change` for the member `change` and `operations` where the body used `model.operations`; `plan_pins(model, docs, refresh)` keeps its signature and its edge and becomes `pin_report(&model.id, &model.operations, docs, refresh)`. Native behaviour does not change (`freshness_cases` stays green).
- New file `crates/vibe-requirements/src/change/pin_dialect.rs`, declared in `change/mod.rs` as `mod pin_dialect;` with `pub use pin_dialect::{DialectPins, plan_dialect_pins};`, exactly:
  ```rust
  //! `vibe change pin` for a change of a dialect (PROP-082 PIN-COMMAND-FOR-OPENSPEC):
  //! the pins of the change's own `vibe-change.toml`, computed against the
  //! current documents and written in canonical form.

  specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#PIN-COMMAND-FOR-OPENSPEC");

  use vibe_core::manifest::change::{BasePin, ChangePins, PINS_FILE, Pin};

  use super::freshness::pin_report;
  use super::{DialectChange, DialectChanges, PinReport};

  /// What `vibe change pin` does to one open dialect change.
  #[derive(Debug, Clone, PartialEq)]
  pub struct DialectPins {
      /// The `vibe-change-pin/1` report: the diagnostics of the change directory
      /// first, then the warnings of the pins.
      pub report: PinReport,
      /// The node path of the change's `vibe-change.toml`.
      pub path: String,
      /// The canonical text to write; `None` when the bytes would not change
      /// or when the plan is refused.
      pub text: Option<String>,
      /// True when the file holds pins that its reader refuses or that another
      /// recipe computed and `refresh` is false: nothing is written, exit 1.
      pub refused: bool,
  }

  /// The pins `vibe change pin <id> [--refresh]` writes for the open dialect
  /// change that `resolve` named in `read`; `None` only when `change` was not
  /// read with `read` (no row of it has the change's mount) or no recipe
  /// reads its edition.
  #[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#PIN-COMMAND-FOR-OPENSPEC")]
  pub fn plan_dialect_pins(
      read: &DialectChanges,
      change: &DialectChange,
      refresh: bool,
  ) -> Option<DialectPins> {
      let source = read.source_of(change)?;
      let recipe = vibe_dialect::recipe(&change.dialect, &change.edition)?
          .id()
          .to_string();
      let file = format!("{}/{PINS_FILE}", change.lowered.directory);
      let existing = source
          .tree
          .files
          .iter()
          .find(|candidate| candidate.path == file)
          .map(|candidate| candidate.bytes.as_slice());
      let usable = existing.map(|bytes| {
          std::str::from_utf8(bytes)
              .ok()
              .and_then(|text| ChangePins::parse_str(text).ok())
              .is_some_and(|pins| pins.recipe == recipe)
      });
      let refused = !refresh && usable == Some(false);
      let mut report = pin_report(&change.id, &change.operations, &read.documents, refresh);
      let mut diagnostics = change.diagnostics.clone();
      diagnostics.append(&mut report.diagnostics);
      report.diagnostics = diagnostics;
      let pins = report
          .operations
          .iter()
          .filter_map(|row| {
              let lowered = change.lowered.operations.iter().find(|op| op.id == row.id)?;
              let base = match row.after.as_deref()? {
                  "absent" => BasePin::Absent,
                  digest => BasePin::Digest(digest.to_string()),
              };
              let key = vibe_specdoc::names::decode_title(&lowered.target).ok()?;
              Some(Pin {
                  capability: lowered.document.clone(),
                  class: lowered.class,
                  key,
                  base,
              })
          })
          .collect();
      let rendered = ChangePins { recipe, pins }.render();
      let text = (!refused && existing != Some(rendered.as_bytes())).then_some(rendered);
      Some(DialectPins {
          report,
          path: format!("{}/{PINS_FILE}", change.directory),
          text,
          refused,
      })
  }
  ```
  (The key of a pin is `decode_title` of the operation's target id, which gives back the requirement name, the FROM name for a rename, exactly as PIN-MATCHING matches it with `encode_title`. A pin that belongs to no operation is dropped because only operations give pins. When the file was refused or computed by another recipe, the recipe left every operation unpinned, so `refresh` decides alone.)
- Gates: vibe-requirements is gated: no `unwrap` or `expect` in production code; the new file starts with `specmark::scope!`; the new items are not in `lib.rs`, so no doctest is required. File budget 600: `model/dialect.rs` grows by about 30 lines, `freshness.rs` by about 5, `pin_dialect.rs` ends near 90 (`wc -l` each before finishing). clippy `-D warnings`.

**Tests and steps.**
1. Extend `model/dialect.rs` and `model.rs` as decided; move the body of `plan_pins` into `pin_report`; run `cargo test -p vibe-requirements --lib change::` and see it stay green.
2. Create `pin_dialect.rs` and its two lines in `change/mod.rs`, and add `#[cfg(test)]` and `mod dialect_pin_cases;` there.
3. Create `crates/vibe-requirements/src/change/dialect_pin_cases.rs` with `use super::*;`, `use std::fs;`, `use std::path::Path;` and exactly these items:
   ```rust
   const MANIFEST: &str = concat!(
       "[project]\n", "group = \"org.acme\"\n", "name = \"auth\"\n", "version = \"1.0.0\"\n", "\n",
       "[[project.sources]]\n", "directory = \"openspec\"\n", "media = \"text/markdown\"\n",
       "interpretation = \"dialect\"\n", "role = \"spec\"\n", "loading = \"scan\"\n",
       "dialect = \"openspec\"\n", "edition = \"2.2\"\n", "mount = \"openspec\"\n",
   );
   const SESSION: &str = concat!(
       "# Session\n", "\n", "## Purpose\n", "\n",
       "Sessions keep a user signed in between requests and end when the user is away.\n", "\n",
       "## Requirements\n", "\n", "### Requirement: Idle timeout\n", "\n",
       "The system SHALL end a session after 15 minutes without activity.\n", "\n",
       "#### Scenario: Active session is kept\n", "\n",
       "- **WHEN** a request arrives within 15 minutes\n", "- **THEN** the session stays open\n", "\n",
       "#### Scenario: Session ends when idle\n", "\n",
       "- **WHEN** no request arrives for 15 minutes\n", "- **THEN** the session is closed\n",
   );
   const DELTA: &str = concat!(
       "## ADDED Requirements\n", "\n", "### Requirement: Remember me\n", "\n",
       "The system SHALL remember a signed-in user for 30 days.\n", "\n",
       "#### Scenario: Returning user\n", "\n",
       "- **WHEN** the user returns within 30 days\n", "- **THEN** the user is still signed in\n", "\n",
       "## MODIFIED Requirements\n", "\n", "### Requirement: Idle timeout\n", "\n",
       "The system SHALL end a session after 10 minutes without activity.\n", "\n",
       "#### Scenario: Active session is kept\n", "\n",
       "- **WHEN** a request arrives within 10 minutes\n", "- **THEN** the session stays open\n", "\n",
       "#### Scenario: Session ends when idle\n", "\n",
       "- **WHEN** no request arrives for 10 minutes\n", "- **THEN** the session is closed\n",
   );
   const DOC: &str = "spec://org.acme/auth/openspec/session";
   const PINS_PATH: &str = "openspec/changes/shorten/vibe-change.toml";

   fn write(root: &Path, path: &str, text: &str) {
       let file = root.join(path);
       fs::create_dir_all(file.parent().unwrap()).unwrap();
       fs::write(file, text).unwrap();
   }

   fn project() -> tempfile::TempDir {
       let root = tempfile::tempdir().unwrap();
       write(root.path(), "vibe.toml", MANIFEST);
       write(root.path(), "openspec/specs/session/spec.md", SESSION);
       write(root.path(), "openspec/changes/shorten/specs/session/spec.md", DELTA);
       root
   }

   fn read(root: &tempfile::TempDir) -> DialectChanges {
       read_dialect_changes(&vibe_workspace::Workspace::discover_selected(root.path()).unwrap()).unwrap()
   }

   fn plan(root: &tempfile::TempDir, refresh: bool) -> DialectPins {
       let read = read(root);
       let Ok(Named::Dialect(change)) = resolve(&read, "openspec:shorten") else {
           panic!("openspec:shorten names no dialect change");
       };
       plan_dialect_pins(&read, change, refresh).unwrap()
   }

   fn idle(root: &tempfile::TempDir) -> String {
       vibe_specdoc::unit_digest(read(root).documents.live_unit(&format!("{DOC}#Idle_timeout")).unwrap())
   }

   fn current() -> String {
       vibe_dialect::recipe("openspec", "2.2").unwrap().id().to_string()
   }

   fn canonical(recipe: &str, replace_base: &str) -> String {
       format!(
           "schema = 1\nrecipe = \"{recipe}\"\n\n[[pin]]\ncapability = \"session\"\nclass = \"add\"\nkey = \"Remember me\"\nbase = \"absent\"\n\n[[pin]]\ncapability = \"session\"\nclass = \"replace\"\nkey = \"Idle timeout\"\nbase = \"{replace_base}\"\n"
       )
   }

   fn rows(pins: &DialectPins) -> Vec<(String, Option<String>, Option<String>)> {
       pins.report
           .operations
           .iter()
           .map(|row| (row.id.clone(), row.before.clone(), row.after.clone()))
           .collect()
   }
   ```
4. Tests, each with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-082#PIN-COMMAND-FOR-OPENSPEC")]`:
   - `pins_are_computed_and_written_in_canonical_form`: `let root = project(); let digest = idle(&root); let pins = plan(&root, false);` then `pins.path == PINS_PATH`, `!pins.refused`, `pins.report.protocol == "vibe-change-pin/1"`, `pins.report.change == "shorten"`, `pins.report.diagnostics.is_empty()`, `rows(&pins) == vec![("op-add-a141df1ee0b8".to_string(), None, Some("absent".to_string())), ("op-replace-617b4267f15a".to_string(), None, Some(digest.clone()))]` and `pins.text == Some(canonical(&current(), &digest))`. Then `write(root.path(), PINS_PATH, &canonical(&current(), &digest))` and `let again = plan(&root, false);`: `again.text == None` and `rows(&again)[1] == ("op-replace-617b4267f15a".to_string(), Some(digest.clone()), Some(digest.clone()))`.
   - `kept_pins_stay_and_refresh_recomputes`: `let root = project(); let digest = idle(&root); let old = format!("sha256:{}", "a".repeat(64));` and `write(root.path(), PINS_PATH, &format!("{}\n[[pin]]\ncapability = \"session\"\nclass = \"remove\"\nkey = \"Gone\"\nbase = \"sha256:{}\"\n", canonical(&current(), &old), "b".repeat(64)))`. `let kept = plan(&root, false);`: `rows(&kept)[1] == ("op-replace-617b4267f15a".to_string(), Some(old.clone()), Some(old.clone()))`, `kept.text == Some(canonical(&current(), &old))` (the pin of no operation is dropped), and `kept.report.diagnostics.iter().any(|d| d.code == "unsupported-construct" && d.file.as_deref() == Some(PINS_PATH))` (the Info of PIN-MATCHING comes first, from the change). `plan(&root, true).text == Some(canonical(&current(), &digest))`.
   - `a_foreign_or_refused_file_needs_refresh`: `let root = project(); let digest = idle(&root);` For each `text` in `[canonical("openspec/2.1#1", &digest), "schema = 7\n".to_string()]`: `write(root.path(), PINS_PATH, &text)`; `let refused = plan(&root, false);` gives `refused.refused` and `refused.text == None`; `let refreshed = plan(&root, true);` gives `!refreshed.refused` and `refreshed.text == Some(canonical(&current(), &digest))`.
   - `a_change_is_planned_against_its_own_read`: `let read = read(&project());` then `resolve(&read, "openspec:missing")` matches `Err(ModelError::NoChange { .. })`; with `let Ok(Named::Dialect(change)) = resolve(&read, "openspec:shorten") else { panic!("openspec:shorten names no dialect change") };`, `plan_dialect_pins(&DialectChanges::default(), change, false).is_none()` (no source row of that mount there); and `read.sources` has exactly one element with `directory == "openspec"`, `mount == "openspec"`, `coordinate == "org.acme/auth"` and a tree that holds `specs/session/spec.md`.
5. Run the check (4 passed), then `cargo test -p vibe-requirements --lib change::` (every module stays green), `cargo fmt -p vibe-requirements` and `cargo clippy -p vibe-requirements --all-targets -- -D warnings`. Commit the Write list together.

**Not in this entry.** Writing the file and the command (POLY-WRITEBACK-PINS-3), a pin for a Spec Kit feature (it has no operation), any change to the native `plan_pins` result, and a second reader of the source tree.

Entries that write `crates/vibe-requirements/src/change/mod.rs`, `crates/vibe-requirements/src/change/model/dialect.rs`, `crates/vibe-requirements/src/change/model.rs` or `crates/vibe-requirements/src/change/freshness.rs` run one after another.
