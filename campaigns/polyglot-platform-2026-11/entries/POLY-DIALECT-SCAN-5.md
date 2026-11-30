# POLY-DIALECT-SCAN-5

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe_facts::observe_authored_source(root, coordinate, SourceKind::Host)` gives every unit of a lowered document an `origin` (`DialectOrigin { dialect, edition, file, start_line, end_line }`, `file` the node path of the dialect file, the lines of its `UnitOrigin`), and its `Available` observation carries `diagnostics`: the recipe diagnostics of the node's dialect rows, each `file` made a node path, row after row in manifest order and in the recipe's order inside a row; a unit of a native document has no origin and every other observation has no diagnostics.

**Write.** `crates/vibe-facts/src/units.rs`, `crates/vibe-facts/src/lib.rs`, `crates/vibe-facts/src/scan.rs`, `crates/vibe-facts/src/scan/declared_capture.rs`, `crates/vibe-facts/src/scan/host.rs`, `crates/vibe-facts/src/scan/installed.rs`, `crates/vibe-facts/src/scan/dialect.rs`, `crates/vibe-facts/tests/dialect_scan.rs`, `crates/vibe-facts/tests/dialect_origins.rs` (new), `crates/vibe-requirements/src/sources.rs` (only when its pattern on the variant Available is exhaustive, see the decisions)

**Check.** `bash tools/cargo-test-ran.sh -p vibe-facts --test dialect_origins`

**Depends on.** POLY-DIALECT-SCAN-2, POLY-MODEL-UNITS, POLY-OPENSPEC-BASELINE, POLY-OPENSPEC-RULES

**Read first.**
- `crates/vibe-facts/src/units.rs` (POLY-MODEL-UNITS-1): `AuthoredUnit`, `collect_section` (the one `AuthoredUnit { … }` literal), `UnitSpace`.
- `crates/vibe-facts/src/scan.rs`: `enum AuthoredSourceObservation` (variant `Available { facts, documents, units }` since POLY-MODEL-UNITS-2), its constructor at the end of the legacy route, `observe_with_policy` and the `match source_kind` of POLY-DIALECT-SCAN-2.
- `crates/vibe-facts/src/scan/dialect.rs`: `capture_dialect_tree` (POLY-DIALECT-SCAN-1; `Walk::node_path`) and `with_dialect_sources` (POLY-DIALECT-SCAN-2: steps 1 to 5, the space of each lowered unit, the node path of a tree file).
- `crates/vibe-facts/src/scan/declared_capture.rs`, `scan/host.rs`, `scan/installed.rs`: their one `AuthoredSourceObservation::Available { … }` constructor each.
- `crates/vibe-dialect/src/recipe.rs`: `LoweredDocument { path, space, change, source, doc, units }`, `UnitOrigin { id, start_line, end_line, attrs }`, `Lowered { documents, changes, diagnostics }`; `src/diagnostic.rs`: `Diagnostic` (field `file: Option<String>`), `SHORT_PURPOSE`, `NO_SCENARIO`.
- `crates/vibe-facts/tests/dialect_scan.rs` (POLY-DIALECT-SCAN-2): the pattern `let AuthoredSourceObservation::Available { facts, documents, units } = observed else`.
- `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml`: UNITS-FROM-DIALECT-SOURCES, UNIT-ORIGIN, DIAGNOSTIC-ORDER; `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml`: UNITS-REPORT-ORIGIN.

**Spec.** In part `spec://org.vibevm.core/vibevm/common/PROP-081#UNITS-FROM-DIALECT-SOURCES` (the host half of the observation; the slot half is POLY-DIALECT-SCAN-6 and the report and the status edit are POLY-DIALECT-SCAN-7) and `spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-REPORT-ORIGIN` (the origin a unit carries). No status changes here.

**Decisions already made.**
- The check before and after the work: no test target `dialect_origins` exists in `vibe-facts` today, so cargo fails and the wrapper exits non-zero. After the work one test runs and passes.
- The test finds a `short-purpose` and a `no-scenario` diagnostic. The edition reports them only once the baseline rules of PROP-082 section 8 exist (capability POLY-OPENSPEC-RULES); the baseline recipe alone reports neither, so this entry waits for that capability.
- `units.rs` gains, after `AuthoredUnit`:
  ```rust
  /// Where a unit read from a dialect file comes from (PROP-078 ##UNITS-REPORT-ORIGIN).
  #[derive(Debug, Clone, PartialEq, Eq)]
  pub struct DialectOrigin {
      /// The dialect of the row, for example `openspec`.
      pub dialect: String,
      /// The edition of the row, for example `2.2`.
      pub edition: String,
      /// The dialect file, relative to the root of its node (its node path).
      pub file: String,
      /// 1-based, inclusive (PROP-081 #UNIT-ORIGIN).
      pub start_line: u32,
      /// 1-based, inclusive (PROP-081 #UNIT-ORIGIN).
      pub end_line: u32,
  }
  ```
  and `AuthoredUnit` gains, as its last field, `/// Where the unit was read from when it comes from a dialect file; `None` for a native document.` `pub origin: Option<DialectOrigin>,`. `collect_section` writes `origin: None`; so does every other `AuthoredUnit { … }` literal that `grep -rn "AuthoredUnit {" crates` lists when this entry starts. `lib.rs` adds `DialectOrigin` to its `pub use units::{ … };` line.
- `scan.rs`: the variant `Available` gains, after `units`,
  ```rust
          /// The diagnostics of the recipes of the node's dialect rows, each
          /// `file` a node path, row after row in manifest order and in the
          /// recipe's order inside a row (PROP-081 #UNITS-FROM-DIALECT-SOURCES).
          /// Empty for a node without a dialect row.
          diagnostics: Vec<vibe_dialect::Diagnostic>,
  ```
  The constructors of the legacy route (`scan.rs`), `declared_capture.rs`, `host.rs` and `installed.rs` add `diagnostics: Vec::new()`. Every exhaustive pattern on `AuthoredSourceObservation::Available` that `grep -rn "Available {" crates --include=*.rs` lists gets `, ..` before its `}` and nothing else: today `crates/vibe-facts/tests/dialect_scan.rs`; `crates/vibe-requirements/src/sources.rs` only if POLY-MODEL-UNITS-7 left its arm without `..` (then it is written by this entry; otherwise it is not touched). Patterns that already end in `..` stay as they are.
- `scan/dialect.rs`, in `with_dialect_sources`:
  - Step 1 destructures the incoming `Available` with `diagnostics` too (it is empty).
  - Step 2, for each lowered document, after the units of `collect_units(&document.doc, &prefix, &path)` get the document's space: each unit whose address is `prefix` followed by the `id` of a `UnitOrigin` of `document.units` gets
    ```rust
    unit.origin = Some(DialectOrigin {
        dialect: source.dialect.clone(),
        edition: source.edition.clone(),
        file: node_path(directory, &document.source),
        start_line: origin.start_line,
        end_line: origin.end_line,
    });
    ```
    and every other unit keeps `origin: None` (a lowered unit without a `UnitOrigin` is a tombstone, PROP-081 #UNIT-ORIGIN). Look the origins up by id through a `BTreeMap<&str, &UnitOrigin>` built from `document.units`, not by position.
  - After the documents of a row, the row's `lowered.diagnostics` are appended to the observation's `diagnostics`, each with `file` replaced by `file.map(|file| node_path(directory, &file))`, in the order the recipe returned them (DIAGNOSTIC-ORDER; prefixing one directory keeps that order). Rows are processed in manifest order, so the diagnostics of the first row come first. A diagnostic never makes the observation `Invalid`.
  - Step 5 returns `Available { facts, documents, units, diagnostics }`. An `Invalid` observation carries no diagnostics.
  - `node_path(directory, path)` is `path` when `directory` is `.` and `format!("{directory}/{path}")` otherwise, the rule POLY-DIALECT-SCAN-2 uses for the witnesses. If `dialect.rs` has no free function for it (SCAN-1 has the method `Walk::node_path`), add `fn node_path(directory: &str, path: &str) -> String` and use it for the witnesses as well.
- `SourceKind::Package` observations, the declared host route without dialect rows and the installed route stay without origins and diagnostics here; POLY-DIALECT-SCAN-6 gives a slot its origins.
- Gates: gated crate (no `unwrap`/`expect` in production code); file budgets: `scan.rs` near 570 lines after POLY-DIALECT-SCAN-2 (+6, budget 600), `dialect.rs` about 200 (+~30), `units.rs` about 150 (+~20); no doctest is required (`vibe-facts` is not in `gated_pub_doctest` and nothing new is a trait). Run `cargo test -p vibe-facts`, `cargo test -p vibe-requirements` (it builds against the changed variant), `cargo check -p vibe-cli --tests`, `cargo fmt --all`, `cargo clippy -p vibe-facts -p vibe-requirements --all-targets -- -D warnings`. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. `units.rs`, `lib.rs`, the variant and its constructors and patterns, as decided.
2. `with_dialect_sources` as decided.
3. Create `crates/vibe-facts/tests/dialect_origins.rs` exactly:
   ```rust
   //! Origins and recipe diagnostics of the host's dialect rows
   //! (PROP-081 #UNITS-FROM-DIALECT-SOURCES).

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#UNITS-FROM-DIALECT-SOURCES");

   use std::fs;
   use std::path::Path;

   use vibe_dialect::diagnostic::{NO_SCENARIO, SHORT_PURPOSE};
   use vibe_dialect::{Diagnostic, SourceFile, SourceTree, recipe};
   use vibe_facts::{AuthoredSourceObservation, DialectOrigin, SourceKind, observe_authored_source};

   const SESSION: &str = "# Session\n\n## Purpose\n\nSessions keep a signed-in user recognised between requests for a limited time.\n\n## Requirements\n\n### Requirement: Idle timeout\n\nThe system SHALL end a session after 15 minutes without activity.\n\n#### Scenario: Active session is kept\n\n- **WHEN** a request arrives within 15 minutes\n- **THEN** the session stays open\n";

   const TOKENS: &str = "# Tokens\n\n## Purpose\n\nTokens expire.\n\n## Requirements\n\n### Requirement: Expiry\n\nThe system SHALL expire a token after one hour.\n";

   fn row(directory: &str) -> String {
       format!(
           "\n[[project.sources]]\ndirectory = '{directory}'\nmedia = 'text/markdown'\ninterpretation = 'dialect'\nrole = 'spec'\nloading = 'scan'\ndialect = 'openspec'\nedition = '2.2'\nmount = '{directory}'\n"
       )
   }

   fn write(root: &Path, rel: &str, body: &str) {
       let path = root.join(rel);
       fs::create_dir_all(path.parent().unwrap()).unwrap();
       fs::write(path, body).unwrap();
   }

   /// What `openspec/2.2` reports for one declared directory, each file made a node path.
   fn recipe_diagnostics(directory: &str) -> Vec<Diagnostic> {
       let tree = SourceTree {
           files: vec![
               SourceFile { path: "specs/session/spec.md".into(), bytes: SESSION.as_bytes().to_vec() },
               SourceFile { path: "specs/tokens/spec.md".into(), bytes: TOKENS.as_bytes().to_vec() },
           ],
       };
       recipe("openspec", "2.2")
           .unwrap()
           .lower(&tree)
           .diagnostics
           .into_iter()
           .map(|mut diagnostic| {
               diagnostic.file = diagnostic.file.map(|file| format!("{directory}/{file}"));
               diagnostic
           })
           .collect()
   }

   fn origin(file: &str, start_line: u32, end_line: u32) -> Option<DialectOrigin> {
       Some(DialectOrigin {
           dialect: "openspec".into(),
           edition: "2.2".into(),
           file: file.into(),
           start_line,
           end_line,
       })
   }

   #[test]
   fn lowered_units_carry_their_origin_and_rows_report_their_diagnostics_in_order() {
       let root = tempfile::tempdir().unwrap();
       write(
           root.path(),
           "vibe.toml",
           &format!(
               "[project]\ngroup = 'org.acme'\nname = 'auth'\nversion = '1.0.0'\n{}{}",
               row("zeta"),
               row("alpha")
           ),
       );
       for directory in ["zeta", "alpha"] {
           write(root.path(), &format!("{directory}/specs/session/spec.md"), SESSION);
           write(root.path(), &format!("{directory}/specs/tokens/spec.md"), TOKENS);
       }
       write(
           root.path(),
           "vibevm/vibespecs/common/RULES.xml",
           "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<spec xmlns=\"https://vibevm.org/spec/1\">\n  <title id=\"root\">Rules</title>\n  <section id=\"Plain\" title=\"Plain\">\n    <p>Native text.</p>\n  </section>\n</spec>\n",
       );
       let observed = observe_authored_source(root.path(), "org.acme/auth", SourceKind::Host).unwrap();
       let AuthoredSourceObservation::Available { units, diagnostics, .. } = &observed else {
           panic!("{observed:?}")
       };
       let origin_of = |address: &str| {
           units
               .iter()
               .find(|unit| unit.address == address)
               .unwrap_or_else(|| panic!("{address}"))
               .origin
               .clone()
       };
       assert_eq!(
           origin_of("spec://org.acme/auth/zeta/session#Idle_timeout"),
           origin("zeta/specs/session/spec.md", 9, 16)
       );
       assert_eq!(
           origin_of("spec://org.acme/auth/alpha/session#Idle_timeout-s-Active_session_is_kept"),
           origin("alpha/specs/session/spec.md", 13, 16)
       );
       assert_eq!(origin_of("spec://org.acme/auth/common/RULES#Plain"), None);
       let mut expected = recipe_diagnostics("zeta");
       expected.extend(recipe_diagnostics("alpha"));
       assert_eq!(diagnostics, &expected);
       let found: Vec<(&str, Option<&str>)> = diagnostics
           .iter()
           .map(|diagnostic| (diagnostic.code, diagnostic.file.as_deref()))
           .collect();
       assert!(found.contains(&(SHORT_PURPOSE, Some("zeta/specs/tokens/spec.md"))), "{found:?}");
       assert!(found.contains(&(NO_SCENARIO, Some("alpha/specs/tokens/spec.md"))), "{found:?}");
   }
   ```
   (Lines 9 to 16 and 13 to 16 follow from PROP-081 #UNIT-ORIGIN: a unit starts at its heading line and ends at the last non-blank line of its own or its children's text. The Purpose `Tokens expire.` has 14 characters (PROP-082 RULE-PURPOSE-LENGTH) and the requirement `Expiry` has no scenario (RULE-NO-SCENARIO). The row `zeta` comes first in the manifest although `alpha` sorts first, so the equality with `expected` shows the row order.)
4. Run the check (1 passed), then the commands of the gates. Commit the Write list together.

**Not in this entry.** Origins and `lowered-stale` warnings of a slot (POLY-DIALECT-SCAN-6); the units report (POLY-DIALECT-SCAN-7); any status edit; changing what the recipe reports.

Entries that write `crates/vibe-facts/src/scan.rs`, `crates/vibe-facts/src/scan/dialect.rs`, `crates/vibe-facts/src/units.rs`, `crates/vibe-facts/src/lib.rs` or `crates/vibe-requirements/src/sources.rs` run one after another.
