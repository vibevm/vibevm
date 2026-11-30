# POLY-WRITEBACK-OPENSPEC-1

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe_dialect::patch_backend("openspec", "2.2")` returns the backend of the edition, whose `plan` rewrites each existing capability spec that has operations as one whole-file `TextEdit` (a replace puts the raw MODIFIED block in place, a rename changes only the header line, a remove drops the block, adds are appended after the last requirement block in the order of their entries, and the whole file is normalised as PROP-082 PATCH-NORMALISATION says, CR LF kept), and refuses `retext` and `move` with `unsupported-target-format`.

**Write.** `crates/vibe-dialect/src/openspec/patch.rs` (new), `crates/vibe-dialect/src/openspec/mod.rs`, `crates/vibe-dialect/src/registry.rs`, `crates/vibe-dialect/tests/openspec_patch.rs` (new)

**Check.** `bash tools/cargo-test-ran.sh -p vibe-dialect --test openspec_patch`

**Depends on.** POLY-WRITEBACK-PATCH-1, POLY-OPENSPEC-BASELINE, POLY-NAMES-CODEC

**Read first.**
- `crates/vibe-dialect/src/patch.rs` (POLY-WRITEBACK-PATCH-1): `PatchBackend`, `PlannedOperation` (fields `id`, `class`, `document`, `target`, `parent`, `to_key`, `reason`, `heir`, `payload`, `source`, `start_line`, `end_line`), `TextEdit`, `apply_edits`.
- `crates/vibe-dialect/src/registry.rs` (POLY-DIALECT-CRATE, POLY-OPENSPEC-BASELINE, POLY-WRITEBACK-PATCH-1): the static `OPENSPEC_2_2` and `fn backends()`, which returns `vec![]`.
- `crates/vibe-dialect/src/openspec/mod.rs` (exists once POLY-OPENSPEC-BASELINE is done): its `pub mod` lines, `pub struct OpenSpec22`, `pub const RECIPE_ID`, `pub fn diagnostic(severity, code, message, file, lines) -> Diagnostic`.
- `crates/vibe-dialect/src/openspec/lex.rs` (POLY-OPENSPEC-LEX-1): `Lexed { lines, masked }` with `len`, `is_boundary(i)`, `requirement_header(i) -> Option<String>`; `lex(bytes) -> Option<Lexed>`; `mask_fences(&[String]) -> Vec<bool>`; `is_blank(&str) -> bool`.
- `crates/vibe-dialect/src/openspec/baseline.rs` (POLY-OPENSPEC-BASELINE-2): `is_named_boundary(line, name) -> bool`.
- `crates/vibe-specdoc/src/names.rs` (exists once POLY-NAMES-CODEC is done): `encode_title(key) -> Result<String, NameError>`.
- `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml` section `<patch>`: PATCH-BACKEND-OUTPUT, PATCH-BLOCK-BOUNDARIES, PATCH-EDITS, PATCH-NORMALISATION; FOLD-PLACEMENT in `<fold>`; LEXING-NORMALISATION and FENCE-MASKING in `<lexing>`.

**Spec.** In part `spec://org.vibevm.core/vibevm/common/PROP-082#PATCH-BACKEND-OUTPUT`, `spec://org.vibevm.core/vibevm/common/PROP-082#PATCH-BLOCK-BOUNDARIES`, `spec://org.vibevm.core/vibevm/common/PROP-082#PATCH-EDITS`, `spec://org.vibevm.core/vibevm/common/PROP-082#PATCH-NORMALISATION` and `spec://org.vibevm.core/vibevm/common/PROP-081#PATCH-BACKEND` (the one edition with a backend). No status changes in this entry: each of these facts also states what the fold does (it passes no already applied operation, refuses a capability spec without a Requirements section earlier, and moves the change directory), so POLY-WRITEBACK-APPLY changes their status; a new capability is POLY-WRITEBACK-OPENSPEC-2.

**Decisions already made.**
- The check before and after the work: no test target `openspec_patch` exists in `vibe-dialect` today, so cargo fails and the wrapper exits non-zero. After the work four tests run and pass.
- The backend reads the raw text of an ADDED or MODIFIED block from `input` through `source`, `start_line` and `end_line` (the public `block_text`, which the fold of POLY-WRITEBACK-APPLY also calls for the delta identity) and never reads `payload` (the payload is the fold's plan, not text). The raw text of a piece or a block is its lines (after `lex`) joined with LF. "Whitespace" in PATCH-NORMALISATION is what Rust's `str::trim_end` removes. Operations are grouped by `document`; each group gives one edit on `specs/<document>/spec.md`. The target block of a replace, rename or remove is the first requirement block whose key `encode_title` turns into the operation's `target` (a later block with the same key is text, as in the lowering). `PlannedOperation`s arrive in fold order; adds are placed in ascending order of `(source, start_line)`, the order of their entries (PROP-082 FOLD-PLACEMENT). A rename without `to_key` cannot occur (the recipe always fills it) and is refused like `retext`.
- Diagnostics, each built with `crate::openspec::diagnostic(Severity::Error, code, message, file, None)` and returned all together, sorted with `sort_diagnostics`, when at least one exists (then no edit is returned):
  - `unsupported-target-format`, file `specs/<document>/spec.md`: ``format!("operation `{}` of class `{}` has no text in the edition openspec/2.2", operation.id, operation.class.as_str())``.
  - `target-missing`, file `specs/<document>/spec.md`, when that file is absent, is not UTF-8 or has no Requirements section: ``format!("operation `{}` finds no Requirements section in `{path}`", operation.id)``.
  - `target-missing`, file `specs/<document>/spec.md`, when no block has the target id: ``format!("operation `{}` finds no requirement with the id `{}` in `{path}`", operation.id, operation.target)``.
  - `target-missing`, file `source`, when the lines of an add or replace do not exist: ``format!("operation `{}` copies the lines {}-{} of `{}`, which do not exist", operation.id, operation.start_line, operation.end_line, operation.source)``.
  (A missing `specs/<document>/spec.md` is a new capability; POLY-WRITEBACK-OPENSPEC-2 replaces that branch.)
- `crates/vibe-dialect/src/openspec/patch.rs`, exactly:
  ````rust
  //! The patch backend of the edition openspec/2.2 (PROP-082 section 10): a
  //! fold rewrites the capability specs a team edits, block by block, and
  //! normalises the whole file.

  specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#PATCH-BACKEND-OUTPUT");

  use std::collections::BTreeMap;
  use std::ops::Range;

  use specmark::spec;
  use vibe_core::manifest::change::OperationClass;
  use vibe_specdoc::names::encode_title;

  use crate::diagnostic::{Diagnostic, Severity, TARGET_MISSING, UNSUPPORTED_TARGET_FORMAT, sort_diagnostics};
  use crate::openspec::baseline::is_named_boundary;
  use crate::openspec::lex::{Lexed, is_blank, lex, mask_fences};
  use crate::openspec::{OpenSpec22, diagnostic};
  use crate::patch::{PatchBackend, PlannedOperation, TextEdit};
  use crate::recipe::SourceTree;

  /// One requirement block of a capability spec: the key of its header and its lines.
  #[derive(Debug, Clone, PartialEq, Eq)]
  pub struct RequirementBlock {
      pub key: String,
      pub lines: Vec<String>,
  }

  /// A capability spec cut into pieces, each as lines of its normalised text.
  #[derive(Debug, Clone, PartialEq, Eq)]
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#PATCH-BLOCK-BOUNDARIES")]
  pub struct Pieces {
      /// Every line before the heading of the Requirements section.
      pub before: Vec<String>,
      /// The heading line of the Requirements section.
      pub header: String,
      /// The lines after the heading up to the first requirement header of the section.
      pub preamble: Vec<String>,
      /// The requirement blocks of the section, in source order.
      pub blocks: Vec<RequirementBlock>,
      /// Every line from the first section boundary after the Requirements section.
      pub after: Vec<String>,
  }

  /// Cut a capability spec into its pieces; `None` when it has no Requirements section.
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#PATCH-BLOCK-BOUNDARIES")]
  pub fn cut(lexed: &Lexed) -> Option<Pieces> {
      let n = lexed.len();
      let header = (0..n).find(|&i| {
          lexed.is_boundary(i)
              && lexed
                  .lines
                  .get(i)
                  .is_some_and(|line| is_named_boundary(line, "Requirements"))
      })?;
      let end = (header + 1..n).find(|&i| lexed.is_boundary(i)).unwrap_or(n);
      let starts: Vec<usize> = (header + 1..end)
          .filter(|&i| lexed.requirement_header(i).is_some())
          .collect();
      let lines = |range: Range<usize>| {
          lexed
              .lines
              .get(range)
              .map(<[String]>::to_vec)
              .unwrap_or_default()
      };
      let blocks = starts
          .iter()
          .enumerate()
          .map(|(k, &start)| RequirementBlock {
              key: lexed.requirement_header(start).unwrap_or_default(),
              lines: lines(start..starts.get(k + 1).copied().unwrap_or(end)),
          })
          .collect();
      Some(Pieces {
          before: lines(0..header),
          header: lexed.lines.get(header).cloned().unwrap_or_default(),
          preamble: lines(header + 1..starts.first().copied().unwrap_or(end)),
          blocks,
          after: lines(end..n),
      })
  }

  /// The new bytes of a capability spec from the raw texts of its pieces:
  /// the whitespace at the end of each piece removed, empty pieces dropped,
  /// one empty line between two pieces, every run of two or more blank lines
  /// outside fences replaced by one empty line, whitespace at the end removed
  /// and one LF appended, and every LF written as CR LF when `crlf`.
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#PATCH-NORMALISATION")]
  pub fn normalise(pieces: &[String], crlf: bool) -> Vec<u8> {
      let joined = pieces
          .iter()
          .map(|piece| piece.trim_end())
          .filter(|piece| !piece.is_empty())
          .collect::<Vec<&str>>()
          .join("\n\n");
      let lines: Vec<String> = joined.split('\n').map(str::to_string).collect();
      let masked = mask_fences(&lines);
      let mut kept: Vec<&str> = Vec::with_capacity(lines.len());
      let mut run: Vec<&str> = Vec::new();
      for (line, masked) in lines.iter().zip(masked) {
          if !masked && is_blank(line) {
              run.push(line);
              continue;
          }
          flush(&mut kept, &mut run);
          kept.push(line);
      }
      flush(&mut kept, &mut run);
      let mut text = kept.join("\n");
      text.truncate(text.trim_end().len());
      text.push('\n');
      if crlf {
          text.replace('\n', "\r\n").into_bytes()
      } else {
          text.into_bytes()
      }
  }

  /// A run of two or more blank lines becomes one empty line; a single blank line stays as it is.
  fn flush<'a>(kept: &mut Vec<&'a str>, run: &mut Vec<&'a str>) {
      if run.len() >= 2 {
          kept.push("");
          run.clear();
      } else {
          kept.append(run);
      }
  }

  impl PatchBackend for OpenSpec22 {
      fn plan(
          &self,
          input: &SourceTree,
          operations: &[PlannedOperation],
      ) -> Result<Vec<TextEdit>, Vec<Diagnostic>> {
          plan_edits(input, operations)
      }
  }

  /// The text edits of the edition openspec/2.2: one whole-file edit per
  /// capability spec that has operations, or every diagnostic that says why not.
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#PATCH-EDITS")]
  pub fn plan_edits(
      input: &SourceTree,
      operations: &[PlannedOperation],
  ) -> Result<Vec<TextEdit>, Vec<Diagnostic>> {
      let mut diagnostics = Vec::new();
      let mut by_document: BTreeMap<&str, Vec<&PlannedOperation>> = BTreeMap::new();
      for operation in operations {
          let expressible = match operation.class {
              OperationClass::Add | OperationClass::Replace | OperationClass::Remove => true,
              OperationClass::Rename => operation.to_key.is_some(),
              OperationClass::Retext | OperationClass::Move => false,
          };
          if expressible {
              by_document
                  .entry(operation.document.as_str())
                  .or_default()
                  .push(operation);
          } else {
              diagnostics.push(error(
                  UNSUPPORTED_TARGET_FORMAT,
                  &spec_path(&operation.document),
                  format!(
                      "operation `{}` of class `{}` has no text in the edition openspec/2.2",
                      operation.id,
                      operation.class.as_str()
                  ),
              ));
          }
      }
      let mut edits = Vec::new();
      for (document, list) in by_document {
          let path = spec_path(document);
          let result = match input.files.iter().find(|file| file.path == path) {
              Some(file) => rewrite(input, &path, &file.bytes, &list),
              None => Err(list.iter().map(|operation| no_section(operation, &path)).collect()),
          };
          match result {
              Ok(edit) => edits.push(edit),
              Err(found) => diagnostics.extend(found),
          }
      }
      if diagnostics.is_empty() {
          Ok(edits)
      } else {
          sort_diagnostics(&mut diagnostics);
          Err(diagnostics)
      }
  }

  /// The whole-file edit of an existing capability spec.
  fn rewrite(
      input: &SourceTree,
      path: &str,
      bytes: &[u8],
      operations: &[&PlannedOperation],
  ) -> Result<TextEdit, Vec<Diagnostic>> {
      let Some(pieces) = lex(bytes).as_ref().and_then(cut) else {
          return Err(operations.iter().map(|operation| no_section(operation, path)).collect());
      };
      let texts = assemble(input, path, &pieces, operations)?;
      let crlf = bytes.windows(2).any(|pair| pair == b"\r\n");
      Ok(TextEdit {
          path: path.to_string(),
          start: 0,
          end: bytes.len(),
          replacement: normalise(&texts, crlf),
      })
  }

  /// The raw texts of the new pieces: `before`, the header, the preamble, the
  /// kept, replaced or renamed blocks in their old order, the added blocks in
  /// the order of their entries, and `after`.
  fn assemble(
      input: &SourceTree,
      path: &str,
      pieces: &Pieces,
      operations: &[&PlannedOperation],
  ) -> Result<Vec<String>, Vec<Diagnostic>> {
      let mut diagnostics = Vec::new();
      let mut blocks: Vec<Option<String>> = pieces
          .blocks
          .iter()
          .map(|block| Some(block.lines.join("\n")))
          .collect();
      let mut added: Vec<(&str, u32, String)> = Vec::new();
      for operation in operations {
          if operation.class == OperationClass::Add {
              match source_lines(input, operation) {
                  Some(text) => added.push((operation.source.as_str(), operation.start_line, text)),
                  None => diagnostics.push(missing_lines(operation)),
              }
              continue;
          }
          let Some((index, block)) = pieces
              .blocks
              .iter()
              .enumerate()
              .find(|(_, block)| encode_title(&block.key).is_ok_and(|id| id == operation.target))
          else {
              diagnostics.push(error(
                  TARGET_MISSING,
                  path,
                  format!(
                      "operation `{}` finds no requirement with the id `{}` in `{path}`",
                      operation.id, operation.target
                  ),
              ));
              continue;
          };
          let text = match operation.class {
              OperationClass::Replace => match source_lines(input, operation) {
                  Some(text) => Some(text),
                  None => {
                      diagnostics.push(missing_lines(operation));
                      continue;
                  }
              },
              OperationClass::Rename => {
                  let mut lines = block.lines.clone();
                  if let (Some(first), Some(to_key)) = (lines.first_mut(), operation.to_key.as_deref()) {
                      *first = format!("### Requirement: {to_key}");
                  }
                  Some(lines.join("\n"))
              }
              OperationClass::Remove => None,
              OperationClass::Add | OperationClass::Retext | OperationClass::Move => continue,
          };
          if let Some(slot) = blocks.get_mut(index) {
              *slot = text;
          }
      }
      if !diagnostics.is_empty() {
          return Err(diagnostics);
      }
      added.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)));
      let mut texts = vec![
          pieces.before.join("\n"),
          pieces.header.clone(),
          pieces.preamble.join("\n"),
      ];
      texts.extend(blocks.into_iter().flatten());
      texts.extend(added.into_iter().map(|(_, _, text)| text));
      texts.push(pieces.after.join("\n"));
      Ok(texts)
  }

  /// The raw text of an entry (PROP-082 #DELTA-REQUIREMENT-BLOCK): the lines
  /// `start_line` to `end_line` of the file `source`, after `lex`, joined
  /// with LF; `None` when the file or a line is missing. The fold frames the
  /// same text into the delta identity of the change.
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#DELTA-REQUIREMENT-BLOCK")]
  pub fn block_text(input: &SourceTree, source: &str, start_line: u32, end_line: u32) -> Option<String> {
      let file = input.files.iter().find(|file| file.path == source)?;
      let lexed = lex(&file.bytes)?;
      let first = usize::try_from(start_line).ok()?.checked_sub(1)?;
      let last = usize::try_from(end_line).ok()?;
      if first >= last {
          return None;
      }
      lexed.lines.get(first..last).map(|lines| lines.join("\n"))
  }

  fn source_lines(input: &SourceTree, operation: &PlannedOperation) -> Option<String> {
      block_text(input, &operation.source, operation.start_line, operation.end_line)
  }

  fn spec_path(document: &str) -> String {
      format!("specs/{document}/spec.md")
  }

  fn error(code: &'static str, file: &str, message: String) -> Diagnostic {
      diagnostic(Severity::Error, code, message, file, None)
  }

  fn no_section(operation: &PlannedOperation, path: &str) -> Diagnostic {
      error(
          TARGET_MISSING,
          path,
          format!("operation `{}` finds no Requirements section in `{path}`", operation.id),
      )
  }

  fn missing_lines(operation: &PlannedOperation) -> Diagnostic {
      error(
          TARGET_MISSING,
          &operation.source,
          format!(
              "operation `{}` copies the lines {}-{} of `{}`, which do not exist",
              operation.id, operation.start_line, operation.end_line, operation.source
          ),
      )
  }
  ````
- `crates/vibe-dialect/src/openspec/mod.rs` gains `pub mod patch;` after its last `pub mod` line. `crates/vibe-dialect/src/registry.rs`: `backends()` returns `vec![(crate::openspec::RECIPE_ID, &OPENSPEC_2_2 as &'static dyn PatchBackend)]` (the static `OPENSPEC_2_2` of POLY-OPENSPEC-BASELINE-3 implements `PatchBackend` through the `impl` above).
- Gates the focused check does not run: `vibe-dialect` is gated: no `unwrap` or `expect` in production code; the new file starts with `specmark::scope!`; no `std::fs`, `std::env`, `std::net` or `std::process`. No public trait is added, so no doctest is required. File budget 600: `openspec/patch.rs` ends near 300 lines (`wc -l`). Run `cargo test -p vibe-dialect` (the tests of `recipe_contract`, `patch_edits` and the `openspec_*` targets stay green), `cargo fmt --all`, `cargo clippy -p vibe-dialect --all-targets -- -D warnings`. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Create `crates/vibe-dialect/src/openspec/patch.rs` exactly as decided; add `pub mod patch;` to `openspec/mod.rs`; register the backend in `registry.rs`.
2. Create `crates/vibe-dialect/tests/openspec_patch.rs` exactly:
   ````rust
   //! The patch backend of the edition openspec/2.2 on existing capability specs (PROP-082 section 10).

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#PATCH-EDITS");

   use vibe_core::manifest::change::OperationClass;
   use vibe_dialect::{
       Diagnostic, PlannedOperation, SourceFile, SourceTree, TextEdit, apply_edits, patch_backend, recipe,
   };

   /// The opening example of PROP-082 (21 lines).
   const SESSION: &str = concat!(
       "# Session\n",
       "\n",
       "## Purpose\n",
       "\n",
       "Sessions keep a user signed in between requests and end when the user is away.\n",
       "\n",
       "## Requirements\n",
       "\n",
       "### Requirement: Idle timeout\n",
       "\n",
       "The system SHALL end a session after 15 minutes without activity.\n",
       "\n",
       "#### Scenario: Active session is kept\n",
       "\n",
       "- **WHEN** a request arrives within 15 minutes\n",
       "- **THEN** the session stays open\n",
       "\n",
       "#### Scenario: Session ends when idle\n",
       "\n",
       "- **WHEN** no request arrives for 15 minutes\n",
       "- **THEN** the session is closed\n",
   );

   /// The delta spec of the opening example of PROP-082 (15 lines).
   const SHORTEN: &str = concat!(
       "## MODIFIED Requirements\n",
       "\n",
       "### Requirement: Idle timeout\n",
       "\n",
       "The system SHALL end a session after 10 minutes without activity.\n",
       "\n",
       "#### Scenario: Active session is kept\n",
       "\n",
       "- **WHEN** a request arrives within 10 minutes\n",
       "- **THEN** the session stays open\n",
       "\n",
       "#### Scenario: Session ends when idle\n",
       "\n",
       "- **WHEN** no request arrives for 10 minutes\n",
       "- **THEN** the session is closed\n",
   );

   /// A capability spec with layout to normalise (33 lines; line 6 ends in three spaces).
   const AUTH: &str = concat!(
       "# Auth\n",
       "\n",
       "## Purpose\n",
       "\n",
       "\n",
       "Sign-in rules for the product.   \n",
       "\n",
       "## Requirements\n",
       "\n",
       "Shared preface.\n",
       "\n",
       "### Requirement: Login\n",
       "The system SHALL log a user in.\n",
       "#### Scenario: Works\n",
       "- ok\n",
       "\n",
       "\n",
       "### Requirement: Lockout\n",
       "The system SHALL lock an account after 5 failures.\n",
       "#### Scenario: Locked\n",
       "```text\n",
       "\n",
       "\n",
       "kept as is\n",
       "```\n",
       "\n",
       "### Requirement: Legacy grace\n",
       "The system SHALL keep a grace period of 5 minutes.\n",
       "#### Scenario: Grace\n",
       "- ok\n",
       "\n",
       "## Notes\n",
       "Free text.\n",
   );

   /// The delta spec of the change `rework-auth` (23 lines).
   const REWORK: &str = concat!(
       "## ADDED Requirements\n",
       "\n",
       "### Requirement: Remember me\n",
       "The system SHALL remember a user for 30 days.\n",
       "#### Scenario: Returning user\n",
       "- remembered\n",
       "\n",
       "## MODIFIED Requirements\n",
       "\n",
       "### Requirement: Login\n",
       "The system SHALL log a user in with a password.\n",
       "#### Scenario: Works\n",
       "- ok\n",
       "\n",
       "## REMOVED Requirements\n",
       "\n",
       "### Requirement: Legacy grace\n",
       "**Reason**: Not needed.\n",
       "\n",
       "## RENAMED Requirements\n",
       "\n",
       "- FROM: `### Requirement: Lockout`\n",
       "- TO: `### Requirement: Account lockout`\n",
   );

   /// `AUTH` after the four operations of `rework-auth` (31 lines).
   const EXPECTED: &str = concat!(
       "# Auth\n",
       "\n",
       "## Purpose\n",
       "\n",
       "Sign-in rules for the product.\n",
       "\n",
       "## Requirements\n",
       "\n",
       "Shared preface.\n",
       "\n",
       "### Requirement: Login\n",
       "The system SHALL log a user in with a password.\n",
       "#### Scenario: Works\n",
       "- ok\n",
       "\n",
       "### Requirement: Account lockout\n",
       "The system SHALL lock an account after 5 failures.\n",
       "#### Scenario: Locked\n",
       "```text\n",
       "\n",
       "\n",
       "kept as is\n",
       "```\n",
       "\n",
       "### Requirement: Remember me\n",
       "The system SHALL remember a user for 30 days.\n",
       "#### Scenario: Returning user\n",
       "- remembered\n",
       "\n",
       "## Notes\n",
       "Free text.\n",
   );

   const REWORK_PATH: &str = "changes/rework-auth/specs/auth/spec.md";

   fn tree(files: &[(&str, &str)]) -> SourceTree {
       SourceTree {
           files: files
               .iter()
               .map(|(path, text)| SourceFile { path: path.to_string(), bytes: text.as_bytes().to_vec() })
               .collect(),
       }
   }

   fn op(id: &str, class: OperationClass, document: &str, target: &str, source: &str, lines: (u32, u32)) -> PlannedOperation {
       PlannedOperation {
           id: id.to_string(),
           class,
           document: document.to_string(),
           target: target.to_string(),
           parent: None,
           to_key: None,
           reason: None,
           heir: None,
           payload: None,
           source: source.to_string(),
           start_line: lines.0,
           end_line: lines.1,
       }
   }

   fn plan(files: &[(&str, &str)], operations: &[PlannedOperation]) -> Result<Vec<TextEdit>, Vec<Diagnostic>> {
       patch_backend("openspec", "2.2").unwrap().plan(&tree(files), operations)
   }

   /// The operations of `rework-auth` in fold order: rename, remove, replace, add.
   fn rework() -> Vec<PlannedOperation> {
       let mut rename = op("op-rename-lockout", OperationClass::Rename, "auth", "Lockout", REWORK_PATH, (22, 23));
       rename.to_key = Some("Account lockout".to_string());
       let mut remove = op("op-remove-legacy-grace", OperationClass::Remove, "auth", "Legacy_grace", REWORK_PATH, (17, 18));
       remove.reason = Some("Not needed.".to_string());
       let replace = op("op-replace-login", OperationClass::Replace, "auth", "Login", REWORK_PATH, (10, 13));
       let mut add = op("op-add-remember-me", OperationClass::Add, "auth", "Remember_me", REWORK_PATH, (3, 6));
       add.parent = Some("Requirements".to_string());
       vec![rename, remove, replace, add]
   }

   #[test]
   fn four_classes_rewrite_one_capability_spec() {
       let files = [("specs/auth/spec.md", AUTH), (REWORK_PATH, REWORK)];
       let edits = plan(&files, &rework()).unwrap();
       assert_eq!(
           edits,
           [TextEdit {
               path: "specs/auth/spec.md".to_string(),
               start: 0,
               end: AUTH.len(),
               replacement: EXPECTED.as_bytes().to_vec(),
           }]
       );
       let edited = apply_edits(&tree(&files), &edits).unwrap();
       let lowered = recipe("openspec", "2.2").unwrap().lower(&edited);
       let auth = lowered.documents.iter().find(|document| document.path == "auth").unwrap();
       let ids: Vec<&str> = auth.units.iter().map(|unit| unit.id.as_str()).collect();
       assert_eq!(
           ids,
           [
               "Purpose",
               "Requirements",
               "Login",
               "Login-s-Works",
               "Account_lockout",
               "Account_lockout-s-Locked",
               "Remember_me",
               "Remember_me-s-Returning_user",
           ]
       );
   }

   #[test]
   fn line_endings_follow_the_file_and_no_byte_order_mark_is_written() {
       let crlf = format!("\u{feff}{}", AUTH.replace('\n', "\r\n"));
       let edits = plan(&[("specs/auth/spec.md", crlf.as_str()), (REWORK_PATH, REWORK)], &rework()).unwrap();
       assert_eq!(edits.len(), 1);
       assert_eq!(edits[0].end, crlf.len());
       assert_eq!(edits[0].replacement, EXPECTED.replace('\n', "\r\n").into_bytes());
   }

   #[test]
   fn one_operation_rewrites_only_its_block() {
       let shorten = "changes/shorten-idle-timeout/specs/session/spec.md";
       let replace = op("op-replace-617b4267f15a", OperationClass::Replace, "session", "Idle_timeout", shorten, (3, 15));
       let edits = plan(&[("specs/session/spec.md", SESSION), (shorten, SHORTEN)], &[replace]).unwrap();
       assert_eq!(edits[0].replacement, SESSION.replace("15 minutes", "10 minutes").into_bytes());
       let mut rename = op(
           "op-rename-617b4267f15a",
           OperationClass::Rename,
           "session",
           "Idle_timeout",
           "changes/rename-idle-timeout/specs/session/spec.md",
           (3, 4),
       );
       rename.to_key = Some("Session timeout".to_string());
       let edits = plan(&[("specs/session/spec.md", SESSION)], &[rename]).unwrap();
       assert_eq!(
           edits[0].replacement,
           SESSION
               .replace("### Requirement: Idle timeout", "### Requirement: Session timeout")
               .into_bytes()
       );
   }

   #[test]
   fn operations_the_edition_cannot_write_are_refused() {
       let source = "changes/x/specs/session/spec.md";
       let files = [
           ("specs/session/spec.md", SESSION),
           ("specs/plain/spec.md", "# Plain\n\n## Purpose\n\nNo requirements section here.\n"),
       ];
       let found = plan(
           &files,
           &[
               op("op-retext-1", OperationClass::Retext, "session", "Idle_timeout", source, (1, 1)),
               op("op-move-1", OperationClass::Move, "session", "Idle_timeout", source, (1, 1)),
               op("op-replace-1", OperationClass::Replace, "session", "Missing", source, (1, 1)),
               op("op-add-1", OperationClass::Add, "session", "New", source, (5, 9)),
               op("op-remove-1", OperationClass::Remove, "plain", "Anything", source, (1, 1)),
           ],
       )
       .unwrap_err();
       let summary: Vec<(&str, &str, &str)> = found
           .iter()
           .map(|d| (d.code, d.file.as_deref().unwrap_or_default(), d.message.as_str()))
           .collect();
       assert_eq!(
           summary,
           [
               ("target-missing", "changes/x/specs/session/spec.md", "operation `op-add-1` copies the lines 5-9 of `changes/x/specs/session/spec.md`, which do not exist"),
               ("target-missing", "specs/plain/spec.md", "operation `op-remove-1` finds no Requirements section in `specs/plain/spec.md`"),
               ("target-missing", "specs/session/spec.md", "operation `op-replace-1` finds no requirement with the id `Missing` in `specs/session/spec.md`"),
               ("unsupported-target-format", "specs/session/spec.md", "operation `op-move-1` of class `move` has no text in the edition openspec/2.2"),
               ("unsupported-target-format", "specs/session/spec.md", "operation `op-retext-1` of class `retext` has no text in the edition openspec/2.2"),
           ]
       );
       assert!(found.iter().all(|d| d.severity == vibe_dialect::Severity::Error && d.start_line.is_none()));
   }
   ````
   (The vectors were checked with a model of PROP-082 PATCH-BLOCK-BOUNDARIES, PATCH-EDITS and PATCH-NORMALISATION: in `AUTH` the trailing spaces of line 6 and the blank lines at piece ends go, the two blank runs after `## Purpose` and `## Requirements` become one empty line each, and the two blank lines inside the fence stay. If the code gives other bytes, the code is wrong, not the vectors.)
3. Run the check (4 passed), then `cargo test -p vibe-dialect`, `cargo fmt --all` and `cargo clippy -p vibe-dialect --all-targets -- -D warnings`.
4. `wc -l crates/vibe-dialect/src/openspec/patch.rs crates/vibe-dialect/src/registry.rs` (both under 600). Commit the Write list together.

**Not in this entry.** A new capability spec (POLY-WRITEBACK-OPENSPEC-2), any fold code, writing files, reading `payload`, a status change of a PROP fact, and a second lexer or a second `encode_title`.

Entries that write `crates/vibe-dialect/src/openspec/patch.rs`, `crates/vibe-dialect/src/openspec/mod.rs` or `crates/vibe-dialect/src/registry.rs` run one after another.
