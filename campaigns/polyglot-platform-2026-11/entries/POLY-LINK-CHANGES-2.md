# POLY-LINK-CHANGES-2

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `list_changes` lists every open dialect change after the native ones with its `mount` and `valid` false when the lowering reported an Error for it; `show_change` returns the `vibe-change-report/1` of a native change or the new `vibe-dialect-change-report/1` of a dialect change named by its name, `<mount>:<name>` or `native:<id>`, refusing an unknown or ambiguous name; and `check_changes` checks dialect changes too, with the freshness of their pins, their diagnostics, and failure on `stale` or on an Error diagnostic.

**Write.** `crates/vibe-requirements/src/change/report.rs`, `crates/vibe-requirements/src/change/check.rs`, `crates/vibe-requirements/src/change/model.rs`, `crates/vibe-requirements/src/change/model/dialect.rs`, `crates/vibe-requirements/src/change/mod.rs`, `crates/vibe-requirements/src/change/dialect_list_cases.rs` (new), `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml`, plus every file that `grep -rn "ChangeListRow {" crates` or `grep -rn "ChangeCheckRow {" crates` lists when this entry starts

**Check.** `bash tools/cargo-test-ran.sh -p vibe-requirements --lib change::dialect_list_cases`

**Depends on.** POLY-LINK-CHANGES-1, ADV-SDD-CHANGE-READ-2

**Read first.**
- `crates/vibe-requirements/src/change/report.rs` (ADV-SDD-CHANGE-READ-1/2): `ChangeListRow { id, title, valid }`, `ChangeList`, `list_changes` (its native rows: every name under `<specs root>/changes/` that `ChangeId::parse` accepts, read with `read_saved_change`, sorted by id), `ChangeReport`, `change_report`
- `crates/vibe-requirements/src/change/check.rs` (ADV-SDD-CHANGE-READ-2, POLY-OVERLAY-PINS-4): `ChangeCheck { protocol, passed, changes }`, `ChangeCheckRow { id, passed, problems, freshness, operations }`, `check_changes` and its per-id body (report problems, then `read_change_model`, `read_documents`, `operation_states`, `change_freshness`, the problem `freshness is stale`)
- `crates/vibe-requirements/src/change/model/dialect.rs` (POLY-LINK-CHANGES-1): `DialectChange`, `DialectChanges { changes, documents }`, `read_dialect_changes`, `dialect_operation_states`
- `crates/vibe-requirements/src/change/model.rs`: `ModelError` (the house message form `violates REQ <address>: <text> ; fix: <text>`, the variant `Saved(#[from] SavedChangeError)`), its `mod`/`pub use` lines
- `crates/vibe-requirements/src/change/dialect_change_cases.rs` (POLY-LINK-CHANGES-1): the `pub(super)` fixture `project`, `read`, `write`, `pins`, `DOC`, `REMEMBER`, `SESSION`, `SHORTEN`
- `crates/vibe-core/src/manifest/change/`: `delta.rs` (POLY-OVERLAY-DELTA) `OperationClass::as_str`, `BasePin::as_wire`; `mod.rs` `ChangeId::parse` (it accepts `chg-` and 32 lowercase hex digits, and also any non-empty name of ASCII letters, digits, `-` and `_`), `CHANGES_DIR`, `CHANGE_MANIFEST`
- `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml`: CHANGE-MODEL, CHANGE-CHECK-SHOWS-FRESHNESS, NO-VERDICT, and the one-line fact FOLD-RESULT-REPORT after which step 6 inserts the new fact (PROP-082 CHANGE-ERRORS-STOP-THE-FOLD is quoted in the decisions)

**Spec.** New fact spec://org.vibevm.core/vibevm/common/PROP-080#DIALECT-CHANGE-REPORT (the document this entry introduces); in part spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-MODEL (the id of a dialect change is its change name), spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-CHECK-SHOWS-FRESHNESS (for dialect changes), spec://org.vibevm.core/vibevm/common/PROP-081#HOST-QUERIES-READ-SOURCES (`list`, `show`, `check`), spec://org.vibevm.core/vibevm/common/PROP-082#CHANGE-ERRORS-STOP-THE-FOLD and #FOLD-CURRENT-DOCUMENTS (the `check` half). Status: DIALECT-CHANGE-REPORT is added with status impl/done in this entry (step 6; planner decision of 2026-11-30: the entry that introduces the document defines it in PROP-080; the sentences of PROP-071 CHANGE-COMMANDS and CHANGE-MCP-QUERY come with the CLI and the MCP tool, POLY-LINK-CHANGES-3 and -4). No other status changes: each fact above also speaks of `pin`, `apply` or `close` of a dialect change (POLY-WRITEBACK).

**Decisions already made.**
- Naming a change (the candidates and messages of PROP-084 STATUS-CHANGE-SELECTION; PROP-080 is silent; planner decision of 2026-11-30: change names on the command line follow this `resolve` everywhere): `native:<id>` names the native change `<id>`; `<mount>:<name>` names the open change `<name>` of the dialect row with that mount, else the refusal `NoChange`. A bare id has these candidates, in this order: the native change `<id>` when `read.native` holds `<id>`, then every open dialect change named `<id>` in the order of `read.changes`. Exactly one candidate is named. More than one refuses with `AmbiguousChange`, whose `candidates` are the word `native` and the mounts, in that order, joined by `, `. None goes to the native reader, whose refusal is the one users get today. `ChangeId::parse` cannot make this decision: it accepts `chg-` and 32 lowercase hex digits and also every non-empty name of ASCII letters, digits, `-` and `_` (an immutable bootstrap id), so `remember-me`, `007-remember-me` and every other dialect change name pass it. The native candidate is therefore decided by the directory `<specs root>/changes/<id>/` holding a regular file `change.toml`, as PROP-084 says. A dialect change id never contains `:` (PROP-082 CHANGE-NAME, PROP-083 FEATURE-NAME), so the first `:` splits the qualifier.
- `DialectChanges` (POLY-LINK-CHANGES-1) gains, as its last field:
  ```rust
      /// The ids of the native changes of the selected node: the directory
      /// names below `<specs root>/changes/` that `ChangeId::parse` accepts and
      /// that hold a file `change.toml` the held read returns, sorted. A bare id that is one
      /// of them has the native change as a candidate (PROP-084
      /// ##STATUS-CHANGE-SELECTION).
      pub native: Vec<String>,
  ```
  `read_dialect_changes` fills it in its first statement, which becomes `let mut read = DialectChanges { native: native_ids(&selected.selected_root), ..DialectChanges::default() };` in place of `let mut read = DialectChanges::default();` (so it is set before the early return for a node without a manifest; assigning the field on the line after a `default()` would trip clippy's `field_reassign_with_default` under `-D warnings`), and `model/dialect.rs` gains:
  ```rust
  /// The ids of the native changes below the node at `root` (see
  /// `DialectChanges::native`), listed and probed through the held no-follow
  /// source read, as `list_changes` lists them (PROP-071
  /// ##CHANGE-SAVED-READ); an absent or unreadable directory gives none.
  fn native_ids(root: &std::path::Path) -> Vec<String> {
      use vibe_core::manifest::change::{CHANGE_MANIFEST, CHANGES_DIR, ChangeId};
      let Ok(project) = vibe_safefs::Project::open(root) else {
          return Vec::new();
      };
      let changes = vibe_core::layout::current_specs_root().join(CHANGES_DIR);
      let owned: Vec<String> = changes
          .components()
          .map(|component| component.as_os_str().to_string_lossy().into_owned())
          .collect();
      let parts: Vec<&str> = owned.iter().map(String::as_str).collect();
      let Ok(Some(directory)) = project.dir_if_present(&parts) else {
          return Vec::new();
      };
      let Ok(names) = project.child_names(&directory) else {
          return Vec::new();
      };
      let changes = vibe_core::machine_json_path(&changes);
      let mut ids: Vec<String> = names
          .into_iter()
          .filter(|name| ChangeId::parse(name).is_ok())
          .filter(|name| {
              matches!(
                  project.read_source_bytes(&format!("{changes}/{name}/{CHANGE_MANIFEST}")),
                  Ok(Some(_))
              )
          })
          .collect();
      ids.sort();
      ids
  }
  ```
  That literal is the only one of `DialectChanges` (`grep -rn "DialectChanges {" crates` lists only it and the struct itself); it ends with `..DialectChanges::default()`, so a field added later (POLY-WRITEBACK-PINS-2 adds `sources`) needs no edit there, and no other code changes. A closed native change (one with `closure.toml`) stays a candidate, because `vibe change show` and `check` read closed native changes as before.
- `ModelError` gains, after `UnsupportedEdition`:
  ```rust
      #[error(
          "violates REQ spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-MODEL: no change `{id}` in this project ; fix: name a change that `vibe change list` shows"
      )]
      NoChange { id: String },
      #[error(
          "violates REQ spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-MODEL: change `{id}` is ambiguous: {candidates}; write `native:{id}` or `<mount>:{id}` ; fix: qualify the change id with `native:` or with the mount of its dialect source"
      )]
      AmbiguousChange { id: String, candidates: String },
  ```
  `grep -rn "ModelError::" crates` first: a `match` without a wildcard arm gets the new arms (none is expected).
- `model/dialect.rs` gains, and `model.rs` re-exports with `pub(crate) use dialect::{Named, resolve};`:
  ```rust
  /// What an id given to `vibe change show` or `vibe change check` names.
  pub(crate) enum Named<'a> {
      Native(&'a str),
      Dialect(&'a DialectChange),
  }

  /// Resolves an id: `native:<id>` names a native change, `<mount>:<name>`
  /// the open change `<name>` of the dialect row with that mount; a bare id
  /// names its one candidate (the native change of that id, when its
  /// directory holds `change.toml`, and the open dialect changes of that
  /// name), and an id without a candidate goes to the native reader
  /// (PROP-084 ##STATUS-CHANGE-SELECTION).
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-MODEL")]
  pub(crate) fn resolve<'a>(read: &'a DialectChanges, id: &'a str) -> Result<Named<'a>, ModelError> {
      if let Some(native) = id.strip_prefix("native:") {
          return Ok(Named::Native(native));
      }
      if let Some((mount, name)) = id.split_once(':') {
          return read
              .changes
              .iter()
              .find(|change| change.mount == mount && change.id == name)
              .map(Named::Dialect)
              .ok_or_else(|| ModelError::NoChange { id: id.to_string() });
      }
      let native = read.native.iter().any(|native| native == id);
      let named: Vec<&DialectChange> = read.changes.iter().filter(|change| change.id == id).collect();
      match (native, named.as_slice()) {
          (_, []) => Ok(Named::Native(id)),
          (false, [change]) => Ok(Named::Dialect(*change)),
          _ => Err(ModelError::AmbiguousChange {
              id: id.to_string(),
              candidates: native
                  .then_some("native")
                  .into_iter()
                  .chain(named.iter().map(|change| change.mount.as_str()))
                  .collect::<Vec<_>>()
                  .join(", "),
          }),
      }
  }
  ```
- `report.rs`. `ChangeListRow` gains, as its last field, `#[serde(skip_serializing_if = "Option::is_none")] pub mount: Option<String>` (doc line `/// The mount of the dialect source of a dialect change; absent for a native change.`). Every literal of it gets `mount: None` except the dialect rows below. The native part of `list_changes` moves into `pub(crate) fn list_rows(selected: &vibe_workspace::SelectedWorkspace, read: &DialectChanges) -> Result<Vec<ChangeListRow>, ModelError>`: it builds the native rows into a local vector exactly as before, an absent `changes` directory giving no native row and no early return, sorts them by id, then appends one row per change of `read.changes` in its order: `ChangeListRow { id: change.id.clone(), title: None, valid: !change.diagnostics.iter().any(|diagnostic| diagnostic.severity == Severity::Error), mount: Some(change.mount.clone()) }`. `list_changes` keeps its name and becomes `-> Result<ChangeList, ModelError>`: `let read = read_dialect_changes(selected)?;` then `Ok(ChangeList { protocol: CHANGE_LIST_PROTOCOL, changes: list_rows(selected, &read)? })`. Existing `?` on a `SavedChangeError` keeps compiling through `ModelError::Saved`.
- `report.rs` also gains, beside `ChangeReport`, exactly:
  ```rust
  /// The `protocol` member of the report of one dialect change.
  pub const DIALECT_CHANGE_REPORT_PROTOCOL: &str = "vibe-dialect-change-report/1";

  /// One operation of a dialect change as `vibe change show` reports it.
  #[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
  pub struct DialectOperationRow {
      pub id: String,
      pub class: &'static str,
      pub target: String,
      #[serde(skip_serializing_if = "Option::is_none")]
      pub parent: Option<String>,
      /// The pin: `absent`, a unit digest, or null while unpinned.
      pub base: Option<String>,
      #[serde(skip_serializing_if = "Option::is_none")]
      pub to_key: Option<String>,
      #[serde(skip_serializing_if = "Option::is_none")]
      pub reason: Option<String>,
      #[serde(skip_serializing_if = "Option::is_none")]
      pub heir: Option<String>,
  }

  /// The `vibe-dialect-change-report/1` document (PROP-080
  /// ##DIALECT-CHANGE-REPORT): one open change of a dialect source in the
  /// change model (PROP-080 ##CHANGE-MODEL). It holds no verdict; freshness
  /// is the question of `vibe change check`.
  #[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
  #[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#DIALECT-CHANGE-REPORT")]
  pub struct DialectChangeReport {
      pub protocol: &'static str,
      pub id: String,
      pub dialect: String,
      pub edition: String,
      pub mount: String,
      pub directory: String,
      pub operations: Vec<DialectOperationRow>,
      pub diagnostics: Vec<Diagnostic>,
  }

  /// What `vibe change show` prints: the report of a native change or of a
  /// dialect change, each serialised as its own document.
  #[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
  #[serde(untagged)]
  pub enum ShownChange {
      Native(ChangeReport),
      Dialect(DialectChangeReport),
  }

  /// The report of the change that `id` names (see `resolve`).
  #[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-MODEL")]
  pub fn show_change(
      selected: &vibe_workspace::SelectedWorkspace,
      id: &str,
  ) -> Result<ShownChange, ModelError> {
      let read = read_dialect_changes(selected)?;
      match resolve(&read, id)? {
          Named::Native(native) => Ok(ShownChange::Native(change_report(selected, native)?)),
          Named::Dialect(change) => Ok(ShownChange::Dialect(dialect_change_report(change))),
      }
  }

  fn dialect_change_report(change: &DialectChange) -> DialectChangeReport {
      DialectChangeReport {
          protocol: DIALECT_CHANGE_REPORT_PROTOCOL,
          id: change.id.clone(),
          dialect: change.dialect.clone(),
          edition: change.edition.clone(),
          mount: change.mount.clone(),
          directory: change.directory.clone(),
          operations: change
              .operations
              .iter()
              .map(|operation| DialectOperationRow {
                  id: operation.id.clone(),
                  class: operation.class.as_str(),
                  target: operation.target.clone(),
                  parent: operation.parent.clone(),
                  base: operation.base.as_wire().map(str::to_string),
                  to_key: operation.to_key.clone(),
                  reason: operation.reason.clone(),
                  heir: operation.heir.clone(),
              })
              .collect(),
          diagnostics: change.diagnostics.clone(),
      }
  }
  ```
  with the imports `use vibe_dialect::{Diagnostic, Severity};`, `use super::{DialectChange, DialectChanges, ModelError, read_dialect_changes};` and `use super::model::{Named, resolve};` (merged into the file's existing `use` lines). `change/mod.rs` adds `DIALECT_CHANGE_REPORT_PROTOCOL, DialectChangeReport, DialectOperationRow, ShownChange, show_change` to its `pub use report::{..};` line and `#[cfg(test)] mod dialect_list_cases;`. `change_report` stays as it is.
- `check.rs`. `ChangeCheckRow` gains, after `operations`:
  ```rust
      /// The mount of the dialect source of a dialect change; absent for a native change.
      #[serde(skip_serializing_if = "Option::is_none")]
      pub mount: Option<String>,
      /// What the lowering reported for the files of a dialect change (PROP-082
      /// ##CHANGE-ERRORS-STOP-THE-FOLD); an Error fails the row. Absent when empty.
      #[serde(skip_serializing_if = "Vec::is_empty")]
      pub diagnostics: Vec<vibe_dialect::Diagnostic>,
  ```
  `check_changes` keeps its name and parameters and becomes `-> Result<ChangeCheck, ModelError>`. Its existing per-id body moves unchanged into `fn native_row(selected: &vibe_workspace::SelectedWorkspace, id: &str) -> ChangeCheckRow` (adding `mount: None, diagnostics: Vec::new()`). The new body: `let read = read_dialect_changes(selected)?;`; with empty `ids`, for each row of `list_rows(selected, &read)?` in order, the change of `read.changes` whose `mount` and `id` equal the row's gives `dialect_row(change, &read.documents)`, and a row with `mount: None` gives `native_row(selected, &row.id)`; with ids, each id in order through `resolve(&read, id)`: `Named::Native(native)` gives `native_row(selected, native)`, `Named::Dialect(change)` gives `dialect_row(..)`, and `Err(error)` gives `ChangeCheckRow { id: id.clone(), passed: false, problems: vec![error.to_string()], freshness: None, operations: Vec::new(), mount: None, diagnostics: Vec::new() }`. `passed` of the document stays "every row passed".
- The dialect row, exactly:
  ```rust
  fn dialect_row(change: &DialectChange, docs: &DocumentSet) -> ChangeCheckRow {
      let operations = dialect_operation_states(change, docs);
      let freshness = (!operations.is_empty()).then(|| change_freshness(&operations));
      let mut problems = Vec::new();
      if freshness == Some(Freshness::Stale) {
          problems.push("freshness is stale".to_string());
      }
      let passed = problems.is_empty()
          && !change.diagnostics.iter().any(|diagnostic| diagnostic.severity == Severity::Error);
      ChangeCheckRow {
          id: change.id.clone(),
          passed,
          problems,
          freshness,
          operations,
          mount: Some(change.mount.clone()),
          diagnostics: change.diagnostics.clone(),
      }
  }
  ```
  with `use vibe_dialect::Severity;`, `use super::model::{Named, resolve};`, `use super::report::list_rows;` and `DialectChange`, `DocumentSet`, `Freshness`, `ModelError`, `change_freshness`, `dialect_operation_states`, `read_dialect_changes` from `super`. A Warning or Info diagnostic is reported and fails nothing; an Error fails the row as an unreadable delta does (PROP-082 CHANGE-ERRORS-STOP-THE-FOLD); `unknown` fails nothing (PROP-080 CHANGE-CHECK-SHOWS-FRESHNESS). The check writes nothing and never pins.
- The spec edit of step 6 (planner decision of 2026-11-30). In `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml`, directly after the one line that ends with `</FOLD-RESULT-REPORT></p>`, insert this one line (four spaces of indent, like its neighbours; the text holds no `<`, `>` or `&` that would need escaping):
  ```xml
      <p><DIALECT-CHANGE-REPORT fact="true" status="impl/done">The report of one open change that a dialect recipe found is the document `vibe-dialect-change-report/1`. It holds no verdict; freshness is the question of `vibe change check`. Its members, in this order, are: `protocol` with the value `vibe-dialect-change-report/1`; `id`, the change name the edition gives; `dialect`, `edition` and `mount` of the source row whose recipe found the change; `directory`, the change directory relative to the root of the selected node, with `/` as separator; `operations`, an array in the order the edition defines; `diagnostics`, an array of diagnostic envelopes (PROP-081): those of the lowering whose file lies in the change directory, each `file` relative to the root of the node. Each element of `operations` has, in this order: `id`; `class`; `target`, the full address of the target unit; `parent`, the full address of the parent unit or of the document, present only when the operation has one; `base`, the pin: the word `absent`, a digest, or null while unpinned; `to_key`, `reason` and `heir`, each present only when the operation has one.</DIALECT-CHANGE-REPORT></p>
  ```
- Callers of the two changed signatures: `grep -rn "list_changes\|check_changes" crates`. The CLI passes the error on with `?` into `anyhow`, the MCP tool `change_query` maps it with `to_string()`, the tests unwrap; none needs an edit beyond compiling.
- Gates: vibe-requirements is gated: no `unwrap`/`expect` in production code; the new error messages cite `spec://`; the new items are not in `lib.rs`, so no doctest. File budget 600 (`wc -l` each file before and after): `report.rs` grows by about 110 lines, `check.rs` by about 50, `dialect.rs` by about 80 (`Named`, `resolve`, the field `native` and `native_ids`; it ends near 310 lines), `model.rs` by about 10. clippy `-D warnings` (every new item is used or re-exported).

**Tests and steps.**
1. Add the two `ModelError` variants, `Named`, `resolve`, the field `DialectChanges::native` and `native_ids` (filled in `read_dialect_changes`); change `report.rs` and `check.rs` as decided; run both greps of the Write line and give every `ChangeListRow` and `ChangeCheckRow` literal its new fields.
2. Create `change/dialect_list_cases.rs` with `use super::*;`, `use super::dialect_change_cases::{DOC, REMEMBER, SESSION, SHORTEN, pins, project, read, write};` and:
   ```rust
   const NATIVE: &str = "chg-0123456789abcdef0123456789abcdef";

   fn selected(root: &tempfile::TempDir) -> vibe_workspace::SelectedWorkspace {
       vibe_workspace::Workspace::discover_selected(root.path()).unwrap()
   }

   fn fixture() -> tempfile::TempDir {
       let root = project(&[
           ("broken/specs/spec.md", "## ADDED Requirements\n"),
           ("remember-me/specs/session/spec.md", REMEMBER),
           ("shorten-idle-timeout/specs/session/spec.md", SHORTEN),
       ]);
       let native = vibe_core::layout::current_specs_root().join(format!("changes/{NATIVE}/change.toml"));
       write(root.path(), &vibe_core::machine_json_path(&native), "not toml\n");
       root
   }
   ```
3. Test `list_names_dialect_changes_after_native_ones` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-081#HOST-QUERIES-READ-SOURCES")]`: `list_changes(&selected(&fixture())).unwrap()` has rows, as `(id, valid, mount)`, exactly `(NATIVE, false, None)`, `("broken", false, Some("openspec"))`, `("remember-me", true, Some("openspec"))`, `("shorten-idle-timeout", true, Some("openspec"))`, `("007-remember-me", true, Some("speckit"))`, every `title` is `None`, its JSON `["changes"][2]` equals `serde_json::json!({"id": "remember-me", "title": null, "valid": true, "mount": "openspec"})`, and `["changes"][0].get("mount")` is `None`; `read(&fixture()).native == vec![NATIVE.to_string()]`.
4. Test `show_resolves_native_dialect_and_qualified_ids` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-MODEL")]` and `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#DIALECT-CHANGE-REPORT")]`, on `fixture()` and `let sel = selected(&root);`: `show_change(&sel, "remember-me")` is `ShownChange::Dialect(report)` and `serde_json::to_string(&report).unwrap()` equals exactly
   ```
   {"protocol":"vibe-dialect-change-report/1","id":"remember-me","dialect":"openspec","edition":"2.2","mount":"openspec","directory":"openspec/changes/remember-me","operations":[{"id":"op-add-a141df1ee0b8","class":"add","target":"spec://org.acme/auth/openspec/session#Remember_me","parent":"spec://org.acme/auth/openspec/session#Requirements","base":null}],"diagnostics":[]}
   ```
   `show_change(&sel, "speckit:007-remember-me")` is a `Dialect` report with `mount == "speckit"` and no operation; `show_change(&sel, NATIVE)` and `show_change(&sel, &format!("native:{NATIVE}"))` are both `Err(ModelError::Saved(_))` (the native reader refuses its `change.toml`); `show_change(&sel, "openspec:nope")` is an error whose text starts with ``violates REQ spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-MODEL: no change `openspec:nope` in this project``. Then `write(root.path(), "specs/remember-me/spec.md", "# Remember me\n")`: `show_change(&sel, "remember-me")` is `Err(ModelError::AmbiguousChange { .. })` whose text contains ``change `remember-me` is ambiguous: openspec, speckit; write `native:remember-me` or `<mount>:remember-me` ``, and `show_change(&sel, "openspec:remember-me")` is a `Dialect` report with `mount == "openspec"`. Then write the native change directory `remember-me` (a bootstrap id that `ChangeId::parse` accepts): `write(root.path(), &vibe_core::machine_json_path(&vibe_core::layout::current_specs_root().join("changes/remember-me/change.toml")), "not toml\n")`: the text of the error of `show_change(&sel, "remember-me")` now contains ``change `remember-me` is ambiguous: native, openspec, speckit;``, and `show_change(&sel, "native:remember-me")` is `Err(ModelError::Saved(_))`.
5. Test `check_reports_dialect_freshness_and_diagnostics` with `#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-CHECK-SHOWS-FRESHNESS")]`: `let root = project(&[("broken/specs/spec.md", "## ADDED Requirements\n"), ("remember-me/specs/session/spec.md", REMEMBER), ("shorten-idle-timeout/specs/session/spec.md", SHORTEN)]);`, `let digest = vibe_specdoc::unit_digest(read(&root).documents.live_unit(&format!("{DOC}#Idle_timeout")).unwrap());`, write `openspec/changes/shorten-idle-timeout/vibe-change.toml` = `pins(&digest)`, `let sel = selected(&root);`. `check_changes(&sel, &[])` has rows, as `(id, mount, passed, freshness, problems.len(), diagnostics.len())`, exactly `("broken", Some("openspec"), false, None, 0, 1)`, `("remember-me", Some("openspec"), true, Some(Freshness::Unknown), 0, 0)`, `("shorten-idle-timeout", Some("openspec"), true, Some(Freshness::Fresh), 0, 0)`, `("007-remember-me", Some("speckit"), true, None, 0, 0)`, and `passed == false`; its JSON has `["changes"][0]["diagnostics"][0]["file"] == "openspec/changes/broken/specs/spec.md"`, `["changes"][1]["mount"] == "openspec"` and no `diagnostics` key in `["changes"][1]`. Write `openspec/specs/session/spec.md` = `SESSION.replace("after 15 minutes", "after 20 minutes")`: `check_changes(&sel, &["openspec:shorten-idle-timeout".to_string()])` has one row with `id == "shorten-idle-timeout"`, `passed == false`, `freshness == Some(Freshness::Stale)` and `problems == ["freshness is stale"]`. `check_changes(&sel, &["nope:x".to_string(), "remember-me".to_string()])` has two rows: `"nope:x"` with `passed == false`, `mount == None` and one problem starting with ``violates REQ spec://org.vibevm.core/vibevm/common/PROP-080#CHANGE-MODEL: no change `nope:x` in this project``, then `"remember-me"` with `passed == true`.
6. Apply the spec edit of the decisions: the new line in PROP-080; change no other byte of it. Then run the check, then `cargo test -p vibe-requirements --lib change::` (`report_cases`, `drift_cases` and `check_freshness_cases` stay green: a project without dialect rows gives the same documents byte for byte), `cargo check --workspace --tests`, `cargo fmt -p vibe-requirements` and `cargo clippy -p vibe-requirements --all-targets -- -D warnings`. `specmap.json` is regenerated by the lead.

**Not in this entry.** The text forms and the commands (POLY-LINK-CHANGES-3), the MCP tool (POLY-LINK-CHANGES-4), archived changes, `vibe change pin|apply|close` of a dialect change (POLY-WRITEBACK), a work-item or role view of a dialect change, and a title for a dialect change.

Entries that write `crates/vibe-requirements/src/change/report.rs`, `check.rs`, `model.rs`, `model/dialect.rs`, `crates/vibe-requirements/src/change/mod.rs` or `vibevm/vibespecs/common/PROP-080-overlay-operations-and-fold.xml` run one after another.
