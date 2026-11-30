# POLY-DIALECT-CRATE-1

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** The workspace has the gated crate `vibe-dialect` whose `Diagnostic` serialises to the eight-member JSON object of PROP-081 (`severity`, `code`, `message`, `file`, `start_line`, `end_line`, `address`, `fix`, absent values as `null`), whose `Severity` spells `error`, `warning`, `info`, whose `ALL_CODES` holds the 28 codes of the closed list in byte order, and whose `sort_diagnostics` orders by file, lines, code and message and drops repeats.

**Write.** `Cargo.toml`, `Cargo.lock`, `conform.toml`, `crates/vibe-dialect/Cargo.toml` (new), `crates/vibe-dialect/src/lib.rs` (new), `crates/vibe-dialect/src/diagnostic.rs` (new), `crates/vibe-dialect/src/diagnostic/tests.rs` (new), `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-dialect --lib diagnostic::tests`

**Depends on.** none

**Read first.**
- `Cargo.toml` (workspace root): the `members` and `default-members` lists (each has the line `"crates/vibe-core",`) and `[workspace.dependencies]` (the line `vibe-core = { path = "crates/vibe-core", version = "1.0.13" }`; the line `progress-core = { path = "crates/progress-core", version = "1.0.13" }`; the pins `pulldown-cmark = { version = "=0.13.6", default-features = false }`, `serde`, `thiserror`, `toml`, `sha2`, `regex = "1"`, `serde_json`).
- `conform.toml`: the `gated = [ … ]` list (it holds `"vibe-core",`) and `[[rust.exempt]]`; every workspace crate must be in exactly one of them (`xtask/src/conform.rs` test `every_crate_is_gated_or_exempt`).
- `crates/vibe-facts/Cargo.toml`: the `[package]` block with `*.workspace = true` keys, copied for the new crate.
- `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml`: section `<diagnostics>` (DIAGNOSTIC-ENVELOPE, DIAGNOSTIC-FIELDS, DIAGNOSTIC-JSON, DIAGNOSTIC-ORDER, DIAGNOSTIC-CODES-ARE-A-CLOSED-LIST and its table of 28 codes, `short-purpose` included) and DIALECT-CRATE.
- `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml`: RULE-PURPOSE-LENGTH (the meaning of `short-purpose`, Warning). PROP-082 has no AMEND fact: its additions to PROP-081 are already in the PROP-081 text.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-081#DIAGNOSTIC-ENVELOPE`, `spec://org.vibevm.core/vibevm/common/PROP-081#DIAGNOSTIC-JSON`, `spec://org.vibevm.core/vibevm/common/PROP-081#DIAGNOSTIC-CODES-ARE-A-CLOSED-LIST` (its table holds all 28 codes, `short-purpose` included), and in part `#DIAGNOSTIC-ORDER` (the sorting function; recipes call it) and `#DIALECT-CRATE` (the crate exists; its other files come with later entries). Status: DIAGNOSTIC-ENVELOPE, DIAGNOSTIC-JSON and DIAGNOSTIC-CODES-ARE-A-CLOSED-LIST become impl/done in this entry (step 5).

**Decisions already made.**
- The check before and after the work: today there is no package `vibe-dialect`, so cargo fails and the wrapper exits non-zero. After the work four unit tests run and pass.
- Workspace `Cargo.toml`: insert `"crates/vibe-dialect",` directly after `"crates/vibe-core",` in both `members` and `default-members`; insert `vibe-dialect = { path = "crates/vibe-dialect", version = "1.0.13" }` directly after the `vibe-core = { path = "crates/vibe-core", version = "1.0.13" }` line of `[workspace.dependencies]`. `conform.toml`: insert `"vibe-dialect",` directly after `"vibe-core",` in `gated` (not in `gated_pub_doctest`).
- `vibe-dialect` depends on three crates of the workspace: `vibe-core`, `vibe-specdoc` and `progress-core` (planner decision of 2026-11-30, DESIGN.md section 18: an edition builds the `Stage` and `State` of a tombstone's status element from `progress_core::model`, which `vibe-specdoc` does not re-export). `vibe-specdoc` already depends on `progress-core`, so the edge adds no cycle and no new crate to the build. PROP-081 #DIALECT-CRATE already names exactly these three crates of the workspace and the external workspace dependencies `pulldown-cmark` and `regex`; this entry does not edit that fact's text.
- `crates/vibe-dialect/Cargo.toml`, exactly (every external crate is an existing workspace dependency; the later entries of this milestone use `pulldown-cmark`, `thiserror`, `toml` and `sha2`, and the edition entries use `progress-core` and `regex` (the Spec Kit edition; planner decision recorded in DESIGN.md section 18), so they are declared now and no later entry edits this file or `Cargo.lock`):
  ```toml
  [package]
  name = "vibe-dialect"
  version.workspace = true
  edition.workspace = true
  rust-version.workspace = true
  authors.workspace = true
  license-file.workspace = true
  publish.workspace = true
  repository.workspace = true
  homepage.workspace = true
  description = "Dialect editions lowered into the vibe spec model: recipes, block lowering, lowered trees and their manifest (PROP-081)"

  [dependencies]
  specmark.workspace = true
  # A lowered document is a pivot document (PROP-081 #RECIPE-CONTRACT).
  vibe-specdoc.workspace = true
  # Source rows, the one mount check and the change vocabulary.
  vibe-core.workspace = true
  # Stage and State of the void status of a tombstone (PROP-079 #TOMBSTONE-FORM).
  progress-core.workspace = true
  # CommonMark body text of a unit, at the workspace pin (PROP-081 #BLOCK-LOWERING).
  pulldown-cmark.workspace = true
  serde.workspace = true
  thiserror.workspace = true
  # The reader of LOWERED.toml (PROP-081 #LOWERED-MANIFEST-READER).
  toml.workspace = true
  # source_sha256 and output_sha256 of a lowered tree (PROP-081 #LOWERED-MANIFEST).
  sha2.workspace = true
  # Line patterns of the Spec Kit edition (PROP-083).
  regex.workspace = true

  [dev-dependencies]
  serde_json.workspace = true
  ```
- `crates/vibe-dialect/src/lib.rs`, exactly (later entries add one `pub mod` and one `pub use` line each):
  ```rust
  //! # vibe-dialect: dialect editions lowered into the vibe spec model (PROP-081)
  //!
  //! A dialect is a way of writing specs that is not the native Vibe form; an
  //! edition is one frozen grammar version of it. A lowering recipe reads the
  //! files of one edition and returns lowered documents, ordinary pivot
  //! documents with kinded units, and diagnostics. This crate has no I/O of its
  //! own: it receives bytes and returns values.

  specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-CRATE");

  pub mod diagnostic;

  pub use diagnostic::{ALL_CODES, Diagnostic, Severity, sort_diagnostics};
  ```
- `crates/vibe-dialect/src/diagnostic.rs` holds, in this order: the module doc `//! The diagnostic envelope (PROP-081 §4): one struct for everything a recipe, a fold, a check and a query report, and the one closed list of codes.`, `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#DIAGNOSTIC-ENVELOPE");`, `use specmark::spec;`, then:
  ````rust
  /// How serious a diagnostic is (PROP-081 `#DIAGNOSTIC-ENVELOPE`).
  ///
  /// ```
  /// use vibe_dialect::Severity;
  /// assert_eq!(Severity::Warning.as_str(), "warning");
  /// assert_eq!(serde_json::to_string(&Severity::Error).unwrap(), "\"error\"");
  /// ```
  #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize)]
  #[serde(rename_all = "lowercase")]
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#DIAGNOSTIC-ENVELOPE")]
  pub enum Severity {
      Error,
      Warning,
      Info,
  }

  impl Severity {
      /// The wire spelling: `error`, `warning` or `info`.
      pub fn as_str(self) -> &'static str {
          match self {
              Severity::Error => "error",
              Severity::Warning => "warning",
              Severity::Info => "info",
          }
      }
  }

  /// One diagnostic of a recipe, a fold, a check or a query (PROP-081
  /// `#DIAGNOSTIC-ENVELOPE`, `#DIAGNOSTIC-FIELDS`). Its serde form is the
  /// eight-member object of `#DIAGNOSTIC-JSON`; it has no `Deserialize`,
  /// because `code` is one of the constants of this module.
  ///
  /// ```
  /// use vibe_dialect::{Diagnostic, Severity, diagnostic::OPAQUE_BLOCK};
  /// let diagnostic = Diagnostic {
  ///     severity: Severity::Info,
  ///     code: OPAQUE_BLOCK,
  ///     message: "an HTML block is kept verbatim as text".to_string(),
  ///     file: None,
  ///     start_line: None,
  ///     end_line: None,
  ///     address: None,
  ///     fix: None,
  /// };
  /// let json = serde_json::to_string(&diagnostic).unwrap();
  /// assert!(json.starts_with("{\"severity\":\"info\",\"code\":\"opaque-block\""));
  /// assert!(json.ends_with("\"address\":null,\"fix\":null}"));
  /// ```
  #[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#DIAGNOSTIC-JSON")]
  pub struct Diagnostic {
      pub severity: Severity,
      /// One of the constants of this module, never a string built at run time.
      pub code: &'static str,
      pub message: String,
      pub file: Option<String>,
      pub start_line: Option<u32>,
      pub end_line: Option<u32>,
      pub address: Option<String>,
      pub fix: Option<String>,
  }
  ````
  then one `pub const NAME: &str = "code";` per code (name = the code in upper case with `-` replaced by `_`), each with a one-line doc comment naming the meaning column of the PROP-081 table, in this byte order: `ALREADY_APPLIED` `already-applied`, `AMBIGUOUS_KEY` `ambiguous-key`, `CARRIED_MIRROR_MISMATCH` `carried-mirror-mismatch`, `CHILD_UNACCOUNTED` `child-unaccounted`, `CONFLICTING_OPERATIONS` `conflicting-operations`, `DUPLICATE_KEY` `duplicate-key`, `FOLD_WOULD_REFORMAT` `fold-would-reformat`, `INVALID_KEY` `invalid-key`, `INVALID_TEXT_EDIT` `invalid-text-edit`, `LINK_MISSING` `link-missing`, `LINK_VOID` `link-void`, `LOWERED_STALE` `lowered-stale`, `NEAR_MISS_KEY` `near-miss-key`, `NO_MODAL_WORD` `no-modal-word`, `NO_SCENARIO` `no-scenario`, `NOT_APPLIED` `not-applied`, `OPAQUE_BLOCK` `opaque-block`, `POST_VERIFY_MISMATCH` `post-verify-mismatch`, `SHORT_PURPOSE` `short-purpose` (doc: `/// The Purpose of an OpenSpec capability spec has fewer than 50 characters (PROP-082 #RULE-PURPOSE-LENGTH).`), `SOURCE_UNAVAILABLE` `source-unavailable`, `STALE_BASE` `stale-base`, `TARGET_EXISTS` `target-exists`, `TARGET_MISSING` `target-missing`, `UNIT_RULE_VIOLATED` `unit-rule-violated`, `UNPINNED_BASE` `unpinned-base`, `UNSUPPORTED_CONSTRUCT` `unsupported-construct`, `UNSUPPORTED_EDITION` `unsupported-edition`, `UNSUPPORTED_TARGET_FORMAT` `unsupported-target-format`; then
  ```rust
  /// Every code of the closed list, in byte order (PROP-081 `#DIAGNOSTIC-CODES-ARE-A-CLOSED-LIST`).
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#DIAGNOSTIC-CODES-ARE-A-CLOSED-LIST")]
  pub const ALL_CODES: [&str; 28] = [
      ALREADY_APPLIED, AMBIGUOUS_KEY, CARRIED_MIRROR_MISMATCH, CHILD_UNACCOUNTED,
      CONFLICTING_OPERATIONS, DUPLICATE_KEY, FOLD_WOULD_REFORMAT, INVALID_KEY, INVALID_TEXT_EDIT,
      LINK_MISSING, LINK_VOID, LOWERED_STALE, NEAR_MISS_KEY, NO_MODAL_WORD, NO_SCENARIO,
      NOT_APPLIED, OPAQUE_BLOCK, POST_VERIFY_MISMATCH, SHORT_PURPOSE, SOURCE_UNAVAILABLE,
      STALE_BASE, TARGET_EXISTS, TARGET_MISSING, UNIT_RULE_VIOLATED, UNPINNED_BASE,
      UNSUPPORTED_CONSTRUCT, UNSUPPORTED_EDITION, UNSUPPORTED_TARGET_FORMAT,
  ];

  /// Order diagnostics as PROP-081 `#DIAGNOSTIC-ORDER` requires and drop repeats:
  /// by `file`, `start_line`, `end_line`, `code`, `message` (an absent value
  /// first, strings by bytes, numbers by value); two equal diagnostics are one.
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#DIAGNOSTIC-ORDER")]
  pub fn sort_diagnostics(diagnostics: &mut Vec<Diagnostic>) {
      diagnostics.sort_by(|a, b| {
          (&a.file, a.start_line, a.end_line, a.code, &a.message, a.severity, &a.address, &a.fix)
              .cmp(&(&b.file, b.start_line, b.end_line, b.code, &b.message, b.severity, &b.address, &b.fix))
      });
      diagnostics.dedup();
  }

  #[cfg(test)]
  mod tests;
  ```
  The last three tuple members only make full repeats adjacent, so `dedup` removes every repeat.
- Gates the focused check does not run: `vibe-dialect` enters `gated`, so production code has no `unwrap`/`expect` (the doctests and tests may use them), every public trait and every public item of `src/lib.rs` needs a compiled doctest (`lib.rs` declares no item of its own here), and every thiserror enum needs a `#[spec]` edge (none yet). Every file starts with `specmark::scope!`. No `std::fs`, `std::env`, `std::net` or `std::process` in production code (DIALECT-CRATE). File budget 600: `diagnostic.rs` ends near 190 lines. Run `cargo test -p vibe-dialect` (unit tests and doctests), `cargo test -p xtask every_crate_is_gated_or_exempt`, `cargo fmt --all`, `cargo clippy -p vibe-dialect --all-targets -- -D warnings`. Building updates `Cargo.lock`; commit it. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Edit the workspace `Cargo.toml` and `conform.toml`; create `crates/vibe-dialect/Cargo.toml` and `src/lib.rs` as given.
2. Create `src/diagnostic.rs` as decided.
3. Create `crates/vibe-dialect/src/diagnostic/tests.rs` exactly:
   ```rust
   //! The envelope, its JSON form, the closed code list and the order.

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#DIAGNOSTIC-CODES-ARE-A-CLOSED-LIST");

   use super::*;

   fn diagnostic(file: Option<&str>, start: Option<u32>, code: &'static str, message: &str) -> Diagnostic {
       Diagnostic {
           severity: Severity::Info,
           code,
           message: message.to_string(),
           file: file.map(str::to_string),
           start_line: start,
           end_line: start,
           address: None,
           fix: None,
       }
   }

   #[test]
   fn all_codes_are_the_closed_list_in_byte_order() {
       let table = [
           "already-applied", "ambiguous-key", "carried-mirror-mismatch", "child-unaccounted",
           "conflicting-operations", "duplicate-key", "fold-would-reformat", "invalid-key",
           "invalid-text-edit", "link-missing", "link-void", "lowered-stale", "near-miss-key",
           "no-modal-word", "no-scenario", "not-applied", "opaque-block", "post-verify-mismatch",
           "short-purpose", "source-unavailable", "stale-base", "target-exists", "target-missing",
           "unit-rule-violated", "unpinned-base", "unsupported-construct", "unsupported-edition",
           "unsupported-target-format",
       ];
       assert_eq!(ALL_CODES, table);
       assert!(ALL_CODES.windows(2).all(|pair| pair[0].as_bytes() < pair[1].as_bytes()));
       assert_eq!(CARRIED_MIRROR_MISMATCH, "carried-mirror-mismatch");
       assert_eq!(UNSUPPORTED_EDITION, "unsupported-edition");
       assert_eq!(SHORT_PURPOSE, "short-purpose");
   }

   #[test]
   fn a_diagnostic_is_the_eight_member_object() {
       let diagnostic = Diagnostic {
           severity: Severity::Info,
           code: OPAQUE_BLOCK,
           message: "an HTML block is kept verbatim as text".to_string(),
           file: Some("openspec/specs/session/spec.md".to_string()),
           start_line: Some(19),
           end_line: Some(21),
           address: None,
           fix: None,
       };
       assert_eq!(
           serde_json::to_string_pretty(&diagnostic).unwrap(),
           "{\n  \"severity\": \"info\",\n  \"code\": \"opaque-block\",\n  \"message\": \"an HTML block is kept verbatim as text\",\n  \"file\": \"openspec/specs/session/spec.md\",\n  \"start_line\": 19,\n  \"end_line\": 21,\n  \"address\": null,\n  \"fix\": null\n}"
       );
   }

   #[test]
   fn severities_spell_lowercase() {
       let spelled: Vec<&str> = [Severity::Error, Severity::Warning, Severity::Info]
           .into_iter()
           .map(Severity::as_str)
           .collect();
       assert_eq!(spelled, ["error", "warning", "info"]);
       assert_eq!(serde_json::to_string(&Severity::Info).unwrap(), "\"info\"");
   }

   #[test]
   fn sort_diagnostics_orders_by_file_lines_code_message_and_drops_repeats() {
       let mut list = vec![
           diagnostic(Some("specs/b/spec.md"), Some(1), NO_SCENARIO, "b"),
           diagnostic(Some("specs/a/spec.md"), Some(9), NO_MODAL_WORD, "a"),
           diagnostic(None, None, UNSUPPORTED_EDITION, "no file"),
           diagnostic(Some("specs/a/spec.md"), Some(3), OPAQUE_BLOCK, "z"),
           diagnostic(Some("specs/a/spec.md"), Some(3), DUPLICATE_KEY, "y"),
           diagnostic(Some("specs/a/spec.md"), None, UNSUPPORTED_CONSTRUCT, "whole file"),
           diagnostic(Some("specs/a/spec.md"), Some(9), NO_MODAL_WORD, "a"),
       ];
       sort_diagnostics(&mut list);
       let order: Vec<(Option<&str>, Option<u32>, &str)> = list
           .iter()
           .map(|d| (d.file.as_deref(), d.start_line, d.code))
           .collect();
       assert_eq!(
           order,
           vec![
               (None, None, UNSUPPORTED_EDITION),
               (Some("specs/a/spec.md"), None, UNSUPPORTED_CONSTRUCT),
               (Some("specs/a/spec.md"), Some(3), DUPLICATE_KEY),
               (Some("specs/a/spec.md"), Some(3), OPAQUE_BLOCK),
               (Some("specs/a/spec.md"), Some(9), NO_MODAL_WORD),
               (Some("specs/b/spec.md"), Some(1), NO_SCENARIO),
           ]
       );
   }
   ```
4. Run the check (4 passed), then `cargo test -p vibe-dialect`, `cargo test -p xtask every_crate_is_gated_or_exempt`, `cargo fmt --all`, `cargo clippy -p vibe-dialect --all-targets -- -D warnings`.
5. In `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml` change `status="spec/done"` to `status="impl/done"` in exactly these opening tags (each occurs once): `<DIAGNOSTIC-ENVELOPE fact="true" status="spec/done">`, `<DIAGNOSTIC-JSON fact="true" status="spec/done">`, `<DIAGNOSTIC-CODES-ARE-A-CLOSED-LIST fact="true" status="spec/done">`. Change no other byte. Commit the Write list together.

**Not in this entry.** The recipe types and the registry (POLY-DIALECT-CRATE-2); a `Deserialize` for `Diagnostic`; any code that produces a diagnostic; `patch.rs`, `process.rs` and the editions (other milestones).

Entries that write `crates/vibe-dialect/src/lib.rs`, `Cargo.toml`, `Cargo.lock`, `conform.toml` or `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml` run one after another.
