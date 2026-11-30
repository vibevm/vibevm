# POLY-WRITEBACK-PATCH-1

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe_dialect::apply_edits` applies text edits to an in-memory source tree or refuses a set that breaks a rule of PROP-081 TEXT-EDIT-RULES with one `invalid-text-edit` diagnostic per broken rule and nothing applied, and `vibe_dialect::verify_patch` lowers the edited tree and reports, as `post-verify-mismatch`, every planned unit without its planned digest, every removed or renamed id that is still live and every unaffected unit whose digest changed.

**Write.** `crates/vibe-dialect/src/patch.rs` (new), `crates/vibe-dialect/src/registry.rs`, `crates/vibe-dialect/src/lib.rs`, `crates/vibe-dialect/tests/patch_edits.rs` (new)

**Check.** `bash tools/cargo-test-ran.sh -p vibe-dialect --test patch_edits`

**Depends on.** POLY-DIALECT-CRATE, POLY-OVERLAY-DELTA, POLY-MODEL-DIGEST

**Read first.**
- `crates/vibe-dialect/src/lib.rs` (exists once POLY-DIALECT-CRATE is done): its `pub mod` lines and the line `pub use registry::{area, recipe, recipes};`.
- `crates/vibe-dialect/src/recipe.rs` (POLY-DIALECT-CRATE): `SourceTree { files }`, `SourceFile { path, bytes }`, `Lowered { documents, changes, diagnostics }` (derives `Default`), `LoweredDocument { path, space, change, source, doc, units }`, `LoweringRecipe`, `RecipeId`, `Space`.
- `crates/vibe-dialect/src/registry.rs` (POLY-DIALECT-CRATE): its `use` lines, `fn editions()`, `recipe`, `recipes`, `area`.
- `crates/vibe-dialect/src/diagnostic.rs` (POLY-DIALECT-CRATE): `Diagnostic` (eight public fields), `Severity`, the constants `INVALID_TEXT_EDIT` and `POST_VERIFY_MISMATCH`, `sort_diagnostics`.
- `crates/vibe-core/src/manifest/change/delta.rs` (exists once POLY-OVERLAY-DELTA is done): `OperationClass` (`Add`, `Replace`, `Retext`, `Remove`, `Rename`, `Move`; derives `Copy` and `PartialEq`; `as_str`), re-exported as `vibe_core::manifest::change::OperationClass`.
- `crates/vibe-specdoc/src/unit_digest.rs` (exists once POLY-MODEL-DIGEST is done): `vibe_specdoc::unit_digest(section: &Section) -> String`.
- `crates/vibe-specdoc/src/doc.rs`: `SpecDoc { sections }`, `Section { id, status, sections }`, `StatusEl { state }`; `state.as_str()` is `void` for a tombstone (`progress_core::model::State` is `Copy`, so the method needs no import).
- `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml` section `<patching>`: PATCH-BACKEND, PLANNED-OPERATION, TEXT-EDIT-RULES, PATCH-POST-VERIFY; RECIPE-REGISTRY (the function `patch_backend`).

**Spec.** In part `spec://org.vibevm.core/vibevm/common/PROP-081#PATCH-BACKEND`, `spec://org.vibevm.core/vibevm/common/PROP-081#PLANNED-OPERATION`, `spec://org.vibevm.core/vibevm/common/PROP-081#TEXT-EDIT-RULES`, `spec://org.vibevm.core/vibevm/common/PROP-081#PATCH-POST-VERIFY` and `spec://org.vibevm.core/vibevm/common/PROP-081#RECIPE-REGISTRY` (the function `patch_backend`). No status changes in this entry: each of the first four facts also states what the fold does with the edits (POLY-WRITEBACK-APPLY), and RECIPE-REGISTRY also names the edition entries of PROP-082 and PROP-083.

**Decisions already made.**
- The check before and after the work: no test target `patch_edits` exists in `vibe-dialect` today, so cargo fails and the wrapper exits non-zero. After the work four tests run and pass.
- `crates/vibe-dialect/src/patch.rs`, exactly:
  ````rust
  //! Writing dialect files (PROP-081 §8): the patch interface an edition
  //! implements, the one function that applies text edits, and the in-memory
  //! half of the post-verify of a fold.

  specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#PATCH-BACKEND");

  use std::collections::{BTreeMap, BTreeSet};

  use specmark::spec;
  use vibe_core::manifest::change::OperationClass;
  use vibe_specdoc::doc::{Section, SpecDoc};

  use crate::diagnostic::{
      Diagnostic, INVALID_TEXT_EDIT, POST_VERIFY_MISMATCH, Severity, sort_diagnostics,
  };
  use crate::recipe::{Lowered, LoweredDocument, LoweringRecipe, SourceFile, SourceTree, Space};

  /// The patch interface of an edition that supports writing: the text edits
  /// that turn a source tree into one whose lowering holds the result of the
  /// operations, or the diagnostics that say why it cannot. `plan` is pure.
  ///
  /// ```
  /// use vibe_dialect::{Diagnostic, PatchBackend, PlannedOperation, SourceTree, TextEdit};
  /// struct Unchanged;
  /// impl PatchBackend for Unchanged {
  ///     fn plan(
  ///         &self,
  ///         _input: &SourceTree,
  ///         _operations: &[PlannedOperation],
  ///     ) -> Result<Vec<TextEdit>, Vec<Diagnostic>> {
  ///         Ok(Vec::new())
  ///     }
  /// }
  /// assert_eq!(Unchanged.plan(&SourceTree::default(), &[]), Ok(Vec::new()));
  /// ```
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#PATCH-BACKEND")]
  pub trait PatchBackend {
      /// The text edits for `operations`, which the fold passes in fold order.
      fn plan(
          &self,
          input: &SourceTree,
          operations: &[PlannedOperation],
      ) -> Result<Vec<TextEdit>, Vec<Diagnostic>>;
  }

  /// One operation a fold will apply, as a patch backend receives it: a
  /// target and a parent are named by document path and unit id, because a
  /// backend knows neither the coordinate nor the mount.
  #[derive(Debug, Clone, PartialEq, Eq)]
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#PLANNED-OPERATION")]
  pub struct PlannedOperation {
      /// The operation id of the change.
      pub id: String,
      /// Add, Replace, Retext, Remove, Rename or Move.
      pub class: OperationClass,
      /// Document path of the target, below the mount.
      pub document: String,
      /// Id of the target unit; for Add, the id of the new unit.
      pub target: String,
      /// Add and Move: id of the parent unit; `None` is the top level.
      pub parent: Option<String>,
      /// Rename: the new key.
      pub to_key: Option<String>,
      /// Remove: the reason.
      pub reason: Option<String>,
      /// Remove: a full `spec://` address.
      pub heir: Option<String>,
      /// Add, Replace, Retext: the unit as the fold planned it.
      pub payload: Option<Section>,
      /// Source file of the entry that produced the operation, relative to the declared directory.
      pub source: String,
      /// First line of that entry.
      pub start_line: u32,
      /// Last line of that entry.
      pub end_line: u32,
  }

  /// One text edit: the bytes `start..end` of the file `path`, relative to the
  /// declared directory, become `replacement`.
  #[derive(Debug, Clone, PartialEq, Eq)]
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#TEXT-EDIT-RULES")]
  pub struct TextEdit {
      pub path: String,
      /// Byte offset of the first replaced byte.
      pub start: usize,
      /// Byte offset after the last replaced byte.
      pub end: usize,
      pub replacement: Vec<u8>,
  }

  /// The digest a fold planned for one unit it touches.
  #[derive(Debug, Clone, PartialEq, Eq)]
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#PATCH-POST-VERIFY")]
  pub struct PlannedDigest {
      /// Document path, below the mount.
      pub document: String,
      /// Unit id.
      pub id: String,
      /// The unit digest planned in step 6 of the fold.
      pub digest: String,
  }

  /// The in-memory half of the post-verify: the edited tree, its lowering and
  /// every difference from the plan.
  #[derive(Debug, Clone, PartialEq, Eq)]
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#PATCH-POST-VERIFY")]
  pub struct PatchVerification {
      pub edited: SourceTree,
      pub lowered: Lowered,
      /// One `post-verify-mismatch` per difference; empty when the edits hold the plan.
      pub mismatches: Vec<Diagnostic>,
  }

  /// Apply `edits` to `input`. Every rule is checked first; when one is broken
  /// nothing is applied and each broken rule gives one `invalid-text-edit`
  /// diagnostic. Offsets are those of the original file, as when the edits of
  /// a file are applied from its end to its start. The new tree is sorted by path.
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#TEXT-EDIT-RULES")]
  pub fn apply_edits(input: &SourceTree, edits: &[TextEdit]) -> Result<SourceTree, Vec<Diagnostic>> {
      let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
      for file in &input.files {
          files.entry(file.path.clone()).or_insert_with(|| file.bytes.clone());
      }
      let mut by_path: BTreeMap<&str, Vec<&TextEdit>> = BTreeMap::new();
      for edit in edits {
          by_path.entry(edit.path.as_str()).or_default().push(edit);
      }
      let mut broken = Vec::new();
      let mut edited = Vec::new();
      for (path, mut list) in by_path {
          list.sort_by_key(|edit| (edit.start, edit.end));
          let bytes = match files.get(path) {
              Some(original) => match edited_bytes(path, original, &list) {
                  Ok(bytes) => bytes,
                  Err(found) => {
                      broken.extend(found);
                      continue;
                  }
              },
              None => match list.as_slice() {
                  [only] if only.start == 0 && only.end == 0 => only.replacement.clone(),
                  _ => {
                      broken.extend(list.iter().map(|edit| {
                          invalid(
                              path,
                              format!(
                                  "the edit {}..{} creates `{path}`, so it must be the only edit of that path and span 0..0",
                                  edit.start, edit.end
                              ),
                          )
                      }));
                      continue;
                  }
              },
          };
          if std::str::from_utf8(&bytes).is_err() {
              broken.push(invalid(path, format!("`{path}` is not valid UTF-8 after the edits")));
              continue;
          }
          edited.push((path.to_string(), bytes));
      }
      if !broken.is_empty() {
          sort_diagnostics(&mut broken);
          return Err(broken);
      }
      files.extend(edited);
      Ok(SourceTree {
          files: files
              .into_iter()
              .map(|(path, bytes)| SourceFile { path, bytes })
              .collect(),
      })
  }

  /// The bytes of an existing file after its edits (sorted by start), or one
  /// diagnostic per broken rule.
  fn edited_bytes(path: &str, original: &[u8], list: &[&TextEdit]) -> Result<Vec<u8>, Vec<Diagnostic>> {
      let mut broken = Vec::new();
      for edit in list {
          if edit.start > edit.end || edit.end > original.len() {
              broken.push(invalid(
                  path,
                  format!(
                      "the edit {}..{} of `{path}` does not lie inside the file of {} bytes",
                      edit.start,
                      edit.end,
                      original.len()
                  ),
              ));
          } else if !on_boundary(original, edit.start) || !on_boundary(original, edit.end) {
              broken.push(invalid(
                  path,
                  format!(
                      "the edit {}..{} of `{path}` does not start and end on UTF-8 character boundaries",
                      edit.start, edit.end
                  ),
              ));
          }
      }
      for (first, second) in list.iter().zip(list.iter().skip(1)) {
          if second.start < first.end || second.start == first.start {
              broken.push(invalid(
                  path,
                  format!(
                      "the edits {}..{} and {}..{} of `{path}` overlap",
                      first.start, first.end, second.start, second.end
                  ),
              ));
          }
      }
      if !broken.is_empty() {
          return Err(broken);
      }
      let mut bytes = Vec::with_capacity(original.len());
      let mut at = 0;
      for edit in list {
          bytes.extend_from_slice(original.get(at..edit.start).unwrap_or_default());
          bytes.extend_from_slice(&edit.replacement);
          at = edit.end;
      }
      bytes.extend_from_slice(original.get(at..).unwrap_or_default());
      Ok(bytes)
  }

  /// True when `offset` lies on a boundary of a UTF-8 character of `bytes`:
  /// the end, or a byte that does not continue a character.
  fn on_boundary(bytes: &[u8], offset: usize) -> bool {
      offset == bytes.len() || bytes.get(offset).is_some_and(|byte| byte & 0xC0 != 0x80)
  }

  fn invalid(path: &str, message: String) -> Diagnostic {
      Diagnostic {
          severity: Severity::Error,
          code: INVALID_TEXT_EDIT,
          message,
          file: Some(path.to_string()),
          start_line: None,
          end_line: None,
          address: None,
          fix: None,
      }
  }

  /// Apply `edits` in memory, lower the edited tree with `recipe` and compare
  /// it with the plan: every planned unit has its planned digest; no removed
  /// or renamed id is still a live unit; every unit of a target document that
  /// no operation affects keeps its digest. `before` is the lowering of
  /// `input`. The affected units are each target and every unit inside it,
  /// the parent of each add and move, the parent a moved unit leaves, and
  /// every section that contains one of these. `Err` holds the
  /// `invalid-text-edit` diagnostics of `apply_edits`.
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#PATCH-POST-VERIFY")]
  pub fn verify_patch(
      recipe: &dyn LoweringRecipe,
      input: &SourceTree,
      before: &Lowered,
      edits: &[TextEdit],
      operations: &[PlannedOperation],
      planned: &[PlannedDigest],
  ) -> Result<PatchVerification, Vec<Diagnostic>> {
      let edited = apply_edits(input, edits)?;
      let lowered = recipe.lower(&edited);
      let mut mismatches = Vec::new();
      for unit in planned {
          let found = baseline(&lowered, &unit.document)
              .and_then(|document| find(&document.doc.sections, &unit.id));
          if found.is_none_or(|section| vibe_specdoc::unit_digest(section) != unit.digest) {
              mismatches.push(mismatch(
                  file_of(&lowered, before, &unit.document),
                  format!(
                      "the unit `{}` of `{}` does not have the planned digest after the edits",
                      unit.id, unit.document
                  ),
              ));
          }
      }
      for operation in operations {
          if !matches!(operation.class, OperationClass::Remove | OperationClass::Rename) {
              continue;
          }
          let live = baseline(&lowered, &operation.document)
              .and_then(|document| find(&document.doc.sections, &operation.target))
              .is_some_and(|section| !is_tombstone(section));
          if live {
              mismatches.push(mismatch(
                  file_of(&lowered, before, &operation.document),
                  format!(
                      "the unit `{}` of `{}` is still live after the edits",
                      operation.target, operation.document
                  ),
              ));
          }
      }
      let documents: BTreeSet<&str> = operations
          .iter()
          .map(|operation| operation.document.as_str())
          .collect();
      for name in documents {
          let Some(old) = baseline(before, name) else {
              continue;
          };
          let touched = affected(
              &old.doc,
              operations.iter().filter(|operation| operation.document == name),
          );
          let new = baseline(&lowered, name);
          for (section, _) in units(&old.doc) {
              let Some(id) = section.id.as_deref() else {
                  continue;
              };
              if touched.contains(id) {
                  continue;
              }
              let kept = new
                  .and_then(|document| find(&document.doc.sections, id))
                  .is_some_and(|now| vibe_specdoc::unit_digest(now) == vibe_specdoc::unit_digest(section));
              if !kept {
                  mismatches.push(mismatch(
                      file_of(&lowered, before, name),
                      format!("the unit `{id}` of `{name}` changed although no operation touches it"),
                  ));
              }
          }
      }
      sort_diagnostics(&mut mismatches);
      Ok(PatchVerification {
          edited,
          lowered,
          mismatches,
      })
  }

  fn mismatch(file: Option<String>, message: String) -> Diagnostic {
      Diagnostic {
          severity: Severity::Error,
          code: POST_VERIFY_MISMATCH,
          message,
          file,
          start_line: None,
          end_line: None,
          address: None,
          fix: None,
      }
  }

  fn baseline<'a>(lowered: &'a Lowered, path: &str) -> Option<&'a LoweredDocument> {
      lowered
          .documents
          .iter()
          .find(|document| document.space == Space::Baseline && document.path == path)
  }

  /// The source file of a document, from the edited lowering or else from the one before.
  fn file_of(lowered: &Lowered, before: &Lowered, path: &str) -> Option<String> {
      baseline(lowered, path)
          .or_else(|| baseline(before, path))
          .map(|document| document.source.clone())
  }

  fn find<'a>(sections: &'a [Section], id: &str) -> Option<&'a Section> {
      sections.iter().find_map(|section| {
          if section.id.as_deref() == Some(id) {
              Some(section)
          } else {
              find(&section.sections, id)
          }
      })
  }

  fn is_tombstone(section: &Section) -> bool {
      section
          .status
          .as_ref()
          .is_some_and(|status| status.state.as_str() == "void")
  }

  /// Every section with an id, in document order, with the ids of the
  /// sections that contain it, outermost first.
  fn units(doc: &SpecDoc) -> Vec<(&Section, Vec<String>)> {
      fn walk<'a>(sections: &'a [Section], ancestors: &mut Vec<String>, out: &mut Vec<(&'a Section, Vec<String>)>) {
          for section in sections {
              match &section.id {
                  Some(id) => {
                      out.push((section, ancestors.clone()));
                      ancestors.push(id.clone());
                      walk(&section.sections, ancestors, out);
                      ancestors.pop();
                  }
                  None => walk(&section.sections, ancestors, out),
              }
          }
      }
      let mut out = Vec::new();
      walk(&doc.sections, &mut Vec::new(), &mut out);
      out
  }

  /// The ids of the units of `doc` that `operations` affect.
  fn affected<'a>(doc: &SpecDoc, operations: impl Iterator<Item = &'a PlannedOperation>) -> BTreeSet<String> {
      let all = units(doc);
      let mut targets = BTreeSet::new();
      let mut anchors = BTreeSet::new();
      for operation in operations {
          targets.insert(operation.target.clone());
          anchors.insert(operation.target.clone());
          if matches!(operation.class, OperationClass::Add | OperationClass::Move) {
              anchors.extend(operation.parent.clone());
          }
          if operation.class == OperationClass::Move {
              let left = all
                  .iter()
                  .find(|(section, _)| section.id.as_deref() == Some(operation.target.as_str()))
                  .and_then(|(_, ancestors)| ancestors.last().cloned());
              anchors.extend(left);
          }
      }
      let mut affected = anchors.clone();
      for (section, ancestors) in &all {
          let Some(id) = section.id.as_deref() else {
              continue;
          };
          if ancestors.iter().any(|ancestor| targets.contains(ancestor)) {
              affected.insert(id.to_string());
          }
          if anchors.contains(id) {
              affected.extend(ancestors.iter().cloned());
          }
      }
      affected
  }
  ````
  (`cargo fmt` may re-wrap these lines; that is fine.)
- Decisions this entry adds where PROP-081 is silent, applied in the code above: (1) a unit inside a target counts as affected, because a replace, remove or rename touches the whole unit with its children, so a scenario of a replaced requirement is never compared on its own; (2) "every file is valid UTF-8 after the edits" is checked for every file an edit touches or creates, never for a file no edit names, so a binary file elsewhere in the tree does not refuse a fold; (3) a UTF-8 character boundary is tested on the bytes (the end of the file, or a byte that is not `0b10xx_xxxx`), so the rule needs no decoding of the original file; (4) the messages are exactly the texts of the `format!` calls above; a diagnostic of this file carries no lines, no address and no fix, and its `file` is the edited path or the source file of the document.
- `crates/vibe-dialect/src/registry.rs` gains, after `area`, exactly this (add `use crate::patch::PatchBackend;` to its `use` lines; POLY-WRITEBACK-OPENSPEC-1 adds the edition `openspec/2.2` to `backends`):
  ````rust
  /// The patch backend of every edition that has one.
  fn backends() -> Vec<(RecipeId, &'static dyn PatchBackend)> {
      vec![]
  }

  /// The patch backend of an edition (PROP-081 #PATCH-BACKEND), or `None` for
  /// a pair without one.
  ///
  /// ```
  /// assert!(vibe_dialect::patch_backend("speckit", "1.4").is_none());
  /// ```
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#RECIPE-REGISTRY")]
  pub fn patch_backend(dialect: &str, edition: &str) -> Option<&'static dyn PatchBackend> {
      backends()
          .into_iter()
          .find(|(id, _)| id.dialect == dialect && id.edition == edition)
          .map(|(_, backend)| backend)
  }
  ````
- `crates/vibe-dialect/src/lib.rs` gains `pub mod patch;` after its last `pub mod` line, the line `pub use patch::{PatchBackend, PatchVerification, PlannedDigest, PlannedOperation, TextEdit, apply_edits, verify_patch};`, and `patch_backend` in its registry line, which becomes `pub use registry::{area, patch_backend, recipe, recipes};` (keep whatever else that line already lists).
- Name clash to know about: `vibe_requirements::change::PlannedOperation` is a row of the fold plan report (POLY-OVERLAY-PLAN). This crate's type stays `vibe_dialect::PlannedOperation`; callers in `vibe-requirements` name it by that full path.
- Gates the focused check does not run: `vibe-dialect` is gated: no `unwrap` or `expect` in production code (the code above uses `unwrap_or_default`, `get`, `is_some_and`); the public trait `PatchBackend` carries the compiled doctest above; the new file starts with `specmark::scope!`; no `std::fs`, `std::env`, `std::net` or `std::process`. File budget 600: `patch.rs` ends near 380 lines, `registry.rs` grows by about 20 lines (`wc -l` both before finishing). Run `cargo test -p vibe-dialect` (tests and doctests; `recipe_contract` stays green), `cargo fmt --all`, `cargo clippy -p vibe-dialect --all-targets -- -D warnings`. `specmap.json` is regenerated by the lead, never by the executor.

**Tests and steps.**
1. Create `crates/vibe-dialect/src/patch.rs` exactly as decided.
2. Extend `crates/vibe-dialect/src/registry.rs` and `crates/vibe-dialect/src/lib.rs` as decided.
3. Create `crates/vibe-dialect/tests/patch_edits.rs` exactly:
   ````rust
   //! Text edits and the in-memory post-verify of a fold (PROP-081 §8).

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#TEXT-EDIT-RULES");

   use vibe_core::manifest::change::OperationClass;
   use vibe_dialect::{
       Lowered, LoweredDocument, LoweringRecipe, PlannedDigest, PlannedOperation, RecipeId,
       Severity, SourceFile, SourceTree, Space, TextEdit, apply_edits, patch_backend, verify_patch,
   };
   use vibe_specdoc::doc::Section;
   use vibe_specdoc::{from_xml, unit_digest};

   const A: &[u8] = b"Hello world\n";

   const BASE: &str = concat!(
       "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
       "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
       "  <title>Session</title>\n",
       "  <RULES title=\"Rules\">\n",
       "    <IDLE title=\"Idle\">\n",
       "      <p>Ends after 15 minutes.</p>\n",
       "      <KEPT title=\"Kept\">\n",
       "        <p>A request keeps it.</p>\n",
       "      </KEPT>\n",
       "    </IDLE>\n",
       "    <GRACE title=\"Grace\">\n",
       "      <p>Grace of 5 minutes.</p>\n",
       "    </GRACE>\n",
       "    <LOGOUT title=\"Logout\">\n",
       "      <p>Ends on request.</p>\n",
       "    </LOGOUT>\n",
       "    <OLD title=\"Old\">\n",
       "      <status stage=\"spec\" state=\"void\"/>\n",
       "    </OLD>\n",
       "  </RULES>\n",
       "  <LIMITS title=\"Limits\">\n",
       "    <p>Three sessions at most.</p>\n",
       "  </LIMITS>\n",
       "</spec>\n",
   );

   /// A test edition: every `docs/<name>.xml` file is a native XML document `<name>`.
   struct XmlEdition;

   impl LoweringRecipe for XmlEdition {
       fn id(&self) -> RecipeId {
           RecipeId { dialect: "xml-test", edition: "1.0", revision: 1 }
       }
       fn lower(&self, input: &SourceTree) -> Lowered {
           let mut lowered = Lowered::default();
           for file in &input.files {
               let Some(path) = file.path.strip_prefix("docs/").and_then(|rest| rest.strip_suffix(".xml")) else {
                   continue;
               };
               let Ok(doc) = from_xml(std::str::from_utf8(&file.bytes).unwrap_or_default()) else {
                   continue;
               };
               lowered.documents.push(LoweredDocument {
                   path: path.to_string(),
                   space: Space::Baseline,
                   change: None,
                   source: file.path.clone(),
                   doc,
                   units: Vec::new(),
               });
           }
           lowered
       }
   }

   fn tree(files: &[(&str, &[u8])]) -> SourceTree {
       SourceTree {
           files: files
               .iter()
               .map(|(path, bytes)| SourceFile { path: path.to_string(), bytes: bytes.to_vec() })
               .collect(),
       }
   }

   fn edit(path: &str, start: usize, end: usize, replacement: &[u8]) -> TextEdit {
       TextEdit { path: path.to_string(), start, end, replacement: replacement.to_vec() }
   }

   fn texts(tree: &SourceTree) -> Vec<(&str, &str)> {
       tree.files
           .iter()
           .map(|file| (file.path.as_str(), std::str::from_utf8(&file.bytes).unwrap()))
           .collect()
   }

   /// `file: message` of every refusal; every refusal is an Error `invalid-text-edit` without lines.
   fn refusal(files: &[(&str, &[u8])], edits: &[TextEdit]) -> Vec<String> {
       let diagnostics = apply_edits(&tree(files), edits).unwrap_err();
       for diagnostic in &diagnostics {
           assert_eq!(diagnostic.severity, Severity::Error);
           assert_eq!(diagnostic.code, "invalid-text-edit");
           assert_eq!((diagnostic.start_line, diagnostic.end_line), (None, None));
           assert_eq!((diagnostic.address.as_deref(), diagnostic.fix.as_deref()), (None, None));
       }
       diagnostics
           .into_iter()
           .map(|diagnostic| format!("{}: {}", diagnostic.file.unwrap_or_default(), diagnostic.message))
           .collect()
   }

   fn find<'a>(sections: &'a [Section], id: &str) -> Option<&'a Section> {
       sections.iter().find_map(|section| {
           if section.id.as_deref() == Some(id) { Some(section) } else { find(&section.sections, id) }
       })
   }

   fn digest(xml: &str, id: &str) -> String {
       unit_digest(find(&from_xml(xml).unwrap().sections, id).unwrap())
   }

   fn op(class: OperationClass, target: &str, parent: Option<&str>) -> PlannedOperation {
       PlannedOperation {
           id: format!("op-{}-{}", class.as_str(), target.to_lowercase()),
           class,
           document: "session".to_string(),
           target: target.to_string(),
           parent: parent.map(str::to_string),
           to_key: None,
           reason: None,
           heir: None,
           payload: None,
           source: "docs/session.xml".to_string(),
           start_line: 1,
           end_line: 1,
       }
   }

   /// The messages of the mismatches when `docs/session.xml` changes from `BASE` to `text`.
   fn verify(text: &str, operations: &[PlannedOperation], planned: &[(&str, String)]) -> Vec<String> {
       let input = tree(&[("docs/session.xml", BASE.as_bytes())]);
       let planned: Vec<PlannedDigest> = planned
           .iter()
           .map(|(id, digest)| PlannedDigest {
               document: "session".to_string(),
               id: id.to_string(),
               digest: digest.clone(),
           })
           .collect();
       let verification = verify_patch(
           &XmlEdition,
           &input,
           &XmlEdition.lower(&input),
           &[edit("docs/session.xml", 0, BASE.len(), text.as_bytes())],
           operations,
           &planned,
       )
       .unwrap();
       assert_eq!(verification.edited.files[0].bytes, text.as_bytes());
       assert_eq!(verification.lowered.documents[0].path, "session");
       for mismatch in &verification.mismatches {
           assert_eq!(
               (mismatch.severity, mismatch.code, mismatch.file.as_deref()),
               (Severity::Error, "post-verify-mismatch", Some("docs/session.xml"))
           );
       }
       verification.mismatches.into_iter().map(|mismatch| mismatch.message).collect()
   }

   fn held() -> String {
       BASE.replace("Ends after 15 minutes.", "Ends after 10 minutes.")
           .replace("A request keeps it.", "A request within 10 minutes keeps it.")
           .replace(
               "      <p>Grace of 5 minutes.</p>\n",
               "      <status stage=\"spec\" state=\"void\"/>\n",
           )
           .replace(
               "    <LOGOUT title=\"Logout\">\n      <p>Ends on request.</p>\n    </LOGOUT>\n",
               "    <EXIT title=\"Logout\">\n      <p>Ends on request.</p>\n    </EXIT>\n    <LOGOUT title=\"Logout\">\n      <status stage=\"spec\" state=\"void\"/>\n    </LOGOUT>\n",
           )
   }

   #[test]
   fn edits_apply_from_the_end_and_create_files() {
       let input = tree(&[("b.md", b"Bye\n".as_slice()), ("a.md", A)]);
       let edited = apply_edits(
           &input,
           &[edit("a.md", 6, 11, b"there"), edit("c.md", 0, 0, b"New\n"), edit("a.md", 0, 0, b"Oh. ")],
       )
       .unwrap();
       assert_eq!(texts(&edited), [("a.md", "Oh. Hello there\n"), ("b.md", "Bye\n"), ("c.md", "New\n")]);
       assert_eq!(texts(&apply_edits(&input, &[]).unwrap()), [("a.md", "Hello world\n"), ("b.md", "Bye\n")]);
   }

   #[test]
   fn a_broken_rule_refuses_every_edit() {
       let files: &[(&str, &[u8])] = &[("a.md", A), ("e.md", b"\xC3\xA9\n".as_slice())];
       for (edits, expected) in [
           (vec![edit("a.md", 5, 3, b"")], "a.md: the edit 5..3 of `a.md` does not lie inside the file of 12 bytes"),
           (vec![edit("a.md", 0, 13, b"")], "a.md: the edit 0..13 of `a.md` does not lie inside the file of 12 bytes"),
           (vec![edit("e.md", 1, 2, b"")], "e.md: the edit 1..2 of `e.md` does not start and end on UTF-8 character boundaries"),
           (vec![edit("a.md", 0, 5, b"x"), edit("a.md", 3, 8, b"y")], "a.md: the edits 0..5 and 3..8 of `a.md` overlap"),
           (vec![edit("a.md", 2, 4, b"y"), edit("a.md", 2, 2, b"x")], "a.md: the edits 2..2 and 2..4 of `a.md` overlap"),
           (vec![edit("new.md", 0, 1, b"x")], "new.md: the edit 0..1 creates `new.md`, so it must be the only edit of that path and span 0..0"),
           (vec![edit("a.md", 0, 1, b"\xFF")], "a.md: `a.md` is not valid UTF-8 after the edits"),
       ] {
           assert_eq!(refusal(files, &edits), [expected.to_string()]);
       }
       assert_eq!(
           refusal(files, &[edit("e.md", 1, 2, b""), edit("a.md", 5, 3, b"")]),
           [
               "a.md: the edit 5..3 of `a.md` does not lie inside the file of 12 bytes".to_string(),
               "e.md: the edit 1..2 of `e.md` does not start and end on UTF-8 character boundaries".to_string(),
           ]
       );
   }

   #[test]
   fn verify_patch_holds_the_plan_and_reports_each_difference() {
       let held = held();
       let operations = [
           op(OperationClass::Rename, "LOGOUT", None),
           op(OperationClass::Remove, "GRACE", None),
           op(OperationClass::Replace, "IDLE", None),
       ];
       let planned = [("IDLE", digest(&held, "IDLE")), ("EXIT", digest(&held, "EXIT"))];
       assert!(verify(&held, &operations, &planned).is_empty());
       let wrong = [("IDLE", format!("sha256:{}", "0".repeat(64))), ("EXIT", digest(&held, "EXIT"))];
       assert_eq!(
           verify(&held, &operations, &wrong),
           ["the unit `IDLE` of `session` does not have the planned digest after the edits"]
       );
       let grace_kept = held.replace(
           "    <GRACE title=\"Grace\">\n      <status stage=\"spec\" state=\"void\"/>\n",
           "    <GRACE title=\"Grace\">\n      <p>Grace of 5 minutes.</p>\n",
       );
       assert_eq!(
           verify(&grace_kept, &operations, &planned),
           ["the unit `GRACE` of `session` is still live after the edits"]
       );
       let limits_changed = held.replace("Three sessions at most.", "Four sessions at most.");
       assert_eq!(
           verify(&limits_changed, &operations, &planned),
           ["the unit `LIMITS` of `session` changed although no operation touches it"]
       );
   }

   #[test]
   fn a_move_affects_both_parents_and_a_broken_edit_is_refused() {
       let moved = BASE
           .replace("      <KEPT title=\"Kept\">\n        <p>A request keeps it.</p>\n      </KEPT>\n", "")
           .replace(
               "    <p>Three sessions at most.</p>\n",
               "    <p>Three sessions at most.</p>\n    <KEPT title=\"Kept\">\n      <p>A request keeps it.</p>\n    </KEPT>\n",
           );
       let operations = [op(OperationClass::Move, "KEPT", Some("LIMITS"))];
       assert!(verify(&moved, &operations, &[("KEPT", digest(&moved, "KEPT"))]).is_empty());
       let input = tree(&[("docs/session.xml", BASE.as_bytes())]);
       let refused = verify_patch(
           &XmlEdition,
           &input,
           &XmlEdition.lower(&input),
           &[edit("docs/session.xml", 0, BASE.len() + 1, b"")],
           &operations,
           &[],
       )
       .unwrap_err();
       assert_eq!(refused.len(), 1);
       assert_eq!(refused[0].code, "invalid-text-edit");
       assert!(patch_backend("speckit", "1.4").is_none());
       assert!(patch_backend("openspec", "9.9").is_none());
       assert!(patch_backend("unknown", "1.0").is_none());
   }
   ````
   (In `verify_patch_holds_the_plan_and_reports_each_difference` the scenario `KEPT` changes inside the replaced `IDLE` and is not reported, `OLD` and `LIMITS` keep their digests, and `RULES` contains the targets; in the move test `IDLE` is the parent `KEPT` leaves and `LIMITS` its new parent, so neither is reported.)
4. Run the check (4 passed), then `cargo test -p vibe-dialect`, `cargo fmt --all` and `cargo clippy -p vibe-dialect --all-targets -- -D warnings`.
5. `wc -l crates/vibe-dialect/src/patch.rs crates/vibe-dialect/src/registry.rs` (both under 600) and confirm that no file of `crates/vibe-dialect/src` uses `std::fs`, `std::env`, `std::net` or `std::process`. Commit the Write list together.

**Not in this entry.** The OpenSpec backend (POLY-WRITEBACK-OPENSPEC), any fold code in `vibe-requirements`, writing a file, a status change of a PROP fact, and a second implementation of `unit_digest` or of tombstone detection outside this file.

Entries that write `crates/vibe-dialect/src/lib.rs`, `crates/vibe-dialect/src/registry.rs` or `crates/vibe-dialect/src/patch.rs` run one after another.
