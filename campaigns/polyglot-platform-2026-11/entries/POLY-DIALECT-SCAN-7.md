# POLY-DIALECT-SCAN-7

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe_requirements::units::units_query` writes, for a unit read from a dialect file, the member `origin` (`dialect`, `edition`, `file`, `start_line`, `end_line`) of the host's lowering or of the slot's `LOWERED.toml`, and fills `diagnostics` in one pass over the sources in their order: the recipe diagnostics of the selected node (files as node paths), the `lowered-stale` warning of each slot tree of another recipe, and the `source-unavailable` warning of each source that is not available; the lowering diagnostics of a dependency are not repeated.

**Write.** `crates/vibe-requirements/src/sources.rs`, `crates/vibe-requirements/src/units/query.rs`, `crates/vibe-requirements/src/units/query/dialect_tests.rs` (new), `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml`, `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-requirements --lib units::query::dialect_tests::`

**Depends on.** POLY-DIALECT-SCAN-6, POLY-DIALECT-SLOT-2, POLY-MODEL-UNITS

**Read first.**
- `crates/vibe-requirements/src/sources.rs`: `SourceOutcome` (fields `result`, `facts`, and `units` since POLY-MODEL-UNITS-7), the `Available` arm of `observe` and the five other `SourceOutcome { … }` literals.
- `crates/vibe-requirements/src/units/query.rs`: `units_query` as POLY-MODEL-UNITS-7 wrote it (the `UnitEntry` it builds with `origin: None`, the `source-unavailable` diagnostics added per outcome that is not available, in the order of the outcomes), `UnitsContext`, and the line `#[cfg(test)] mod tests;`.
- `crates/vibe-requirements/src/units/report.rs`: `UnitsReport`, `UnitEntry`, `UnitOrigin { dialect, edition, file, start_line, end_line }`.
- `crates/vibe-requirements/src/tests_query.rs`: `project`, `write_lock` (a one-package lock for `org.example/pkg@1.0.0`, kind `feat`, content hash `sha256:` and 64 `a`).
- `crates/vibe-requirements/src/units/query/tests.rs` (POLY-MODEL-UNITS-7): `installed_units_fixture`, the model for the installed fixture below.
- `crates/vibe-facts/src/units.rs`: `AuthoredUnit::origin`, `DialectOrigin` (POLY-DIALECT-SCAN-5); `crates/vibe-facts/src/scan.rs`: `Available { diagnostics, .. }`.
- `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml`: UNITS-FROM-DIALECT-SOURCES, LOWERED-MANIFEST; `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml`: UNITS-REPORT-ROOT-MEMBERS, UNITS-REPORT-ORIGIN, UNITS-SOURCES.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-081#UNITS-FROM-DIALECT-SOURCES`, `spec://org.vibevm.core/vibevm/common/PROP-081#LOWERED-MANIFEST`, `spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-REPORT-ORIGIN` and `spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-REPORT-ROOT-MEMBERS`. Status: all four become impl/done in this entry (step 5): POLY-MODEL-UNITS-7 left the two PROP-078 facts open for exactly the dialect origins and lowering diagnostics this entry adds; the reader and writer of `LOWERED.toml` exist since POLY-DIALECT-MANIFEST-1 and a dependency's units now take their origin from it.

**Decisions already made.**
- The check before and after the work: no module `units::query::dialect_tests` exists today, so the wrapper exits 1. After the work two tests run and pass.
- `sources.rs`: `SourceOutcome` gains `pub diagnostics: Vec<vibe_dialect::Diagnostic>` (doc: `/// What the observation reported for its dialect sources (PROP-081 #UNITS-FROM-DIALECT-SOURCES); empty unless available.`). The `Available` arm of `observe` binds `diagnostics` from the observation; the five other literals set `diagnostics: Vec::new()`. The requirements query ignores the field.
- `units/query.rs`, in `units_query`: the `UnitEntry` of a unit takes
  ```rust
  origin: unit.origin.as_ref().map(|origin| UnitOrigin {
      dialect: origin.dialect.clone(),
      edition: origin.edition.clone(),
      file: origin.file.clone(),
      start_line: origin.start_line,
      end_line: origin.end_line,
  }),
  ```
  instead of `origin: None`, and the report's `diagnostics` are built in one pass over the outcomes in their order: an outcome whose state is `available` contributes its `diagnostics` (cloned, in their order), every other outcome its `source-unavailable` warning exactly as before. Recipe 4 of `digest.rs` already frames `origin` and every diagnostic, so `observation_id` follows without an edit. `units/query.rs` gains `#[cfg(test)] mod dialect_tests;` after `#[cfg(test)] mod tests;`.
- Gates: `vibe-requirements` is gated (no `unwrap`/`expect` in production code); file budgets: `units/query.rs` near 300 lines after POLY-MODEL-UNITS-7 (+~12), `sources.rs` near 415 (+4). Run `cargo test -p vibe-requirements` (the requirements query and the units tests of POLY-MODEL-UNITS stay green), `cargo fmt --all`, `cargo clippy -p vibe-requirements --all-targets -- -D warnings`. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. `sources.rs` and `units_query` as decided.
2. Create `crates/vibe-requirements/src/units/query/dialect_tests.rs` exactly:
   ```rust
   //! The units report shows where a dialect unit came from and what lowering
   //! reported (PROP-081 #UNITS-FROM-DIALECT-SOURCES, PROP-078 #UNITS-REPORT-ORIGIN).

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#UNITS-FROM-DIALECT-SOURCES");

   use std::fs;
   use std::path::Path;

   use vibe_core::manifest::SpecFormat;
   use vibe_core::{ContentHash, Group};
   use vibe_dialect::diagnostic::{LOWERED_STALE, NO_SCENARIO, SHORT_PURPOSE};
   use vibe_workspace::vibedeps::{
       CopyMode, materialise_with_spec_format, read_slot_record, sha256_bytes, slot_abs_path,
       write_slot_record,
   };

   use crate::tests_query::{project, write_lock};
   use crate::units::{UnitOrigin, UnitsContext, UnitsQuery, UnitsReport, units_query};

   const SESSION: &str = "# Session\n\n## Purpose\n\nSessions keep a signed-in user recognised between requests for a limited time.\n\n## Requirements\n\n### Requirement: Idle timeout\n\nThe system SHALL end a session after 15 minutes without activity.\n\n#### Scenario: Active session is kept\n\n- **WHEN** a request arrives within 15 minutes\n- **THEN** the session stays open\n";

   const TOKENS: &str = "# Tokens\n\n## Purpose\n\nTokens expire.\n\n## Requirements\n\n### Requirement: Expiry\n\nThe system SHALL expire a token after one hour.\n";

   const HOST: &str = "[project]\ngroup = \"org.example\"\nname = \"demo\"\nversion = \"0.1.0\"\n";

   fn row(table: &str) -> String {
       format!(
           "\n[[{table}.sources]]\ndirectory = 'openspec'\nmedia = 'text/markdown'\ninterpretation = 'dialect'\nrole = 'spec'\nloading = 'scan'\ndialect = 'openspec'\nedition = '2.2'\nmount = 'openspec'\n"
       )
   }

   fn write(root: &Path, rel: &str, body: &str) {
       let path = root.join(rel);
       fs::create_dir_all(path.parent().unwrap()).unwrap();
       fs::write(path, body).unwrap();
   }

   fn dialect_files(root: &Path) {
       write(root, "openspec/specs/session/spec.md", SESSION);
       write(root, "openspec/specs/tokens/spec.md", TOKENS);
   }

   fn report(root: &Path, format: Option<SpecFormat>) -> UnitsReport {
       units_query(
           &UnitsQuery::default(),
           &UnitsContext {
               selected_root: root.to_path_buf(),
               observed_at: "2026-01-01T00:00:00Z".parse().unwrap(),
               materialized_format: format,
           },
       )
       .unwrap()
   }

   fn origin_of(report: &UnitsReport, address: &str) -> Option<UnitOrigin> {
       report
           .units
           .iter()
           .find(|unit| unit.address == address)
           .unwrap_or_else(|| panic!("{address}"))
           .origin
           .clone()
   }

   fn session_origin(start_line: u32, end_line: u32) -> Option<UnitOrigin> {
       Some(UnitOrigin {
           dialect: "openspec".into(),
           edition: "2.2".into(),
           file: "openspec/specs/session/spec.md".into(),
           start_line,
           end_line,
       })
   }

   #[test]
   fn host_units_show_their_origin_and_the_report_shows_the_lowering_diagnostics() {
       let root = project("# Rules\n\n@fact:A a.\n");
       fs::write(root.path().join("vibe.toml"), format!("{HOST}{}", row("project"))).unwrap();
       dialect_files(root.path());
       let report = report(root.path(), None);
       assert_eq!(
           origin_of(&report, "spec://org.example/demo/openspec/session#Idle_timeout"),
           session_origin(9, 16)
       );
       assert_eq!(
           origin_of(&report, "spec://org.example/demo/openspec/session#Idle_timeout-s-Active_session_is_kept"),
           session_origin(13, 16)
       );
       let found: Vec<(&str, Option<&str>)> = report
           .diagnostics
           .iter()
           .map(|diagnostic| (diagnostic.code, diagnostic.file.as_deref()))
           .collect();
       assert!(found.contains(&(SHORT_PURPOSE, Some("openspec/specs/tokens/spec.md"))), "{found:?}");
       assert!(found.contains(&(NO_SCENARIO, Some("openspec/specs/tokens/spec.md"))), "{found:?}");
       let json = serde_json::to_string(&report).unwrap();
       assert!(
           json.contains("\"origin\":{\"dialect\":\"openspec\",\"edition\":\"2.2\",\"file\":\"openspec/specs/session/spec.md\",\"start_line\":9,\"end_line\":16}"),
           "{json}"
       );
   }

   #[test]
   fn an_installed_slot_shows_its_origins_and_a_stale_tree_one_warning() {
       let root = project("# Rules\n\n@fact:A a.\n");
       let source = tempfile::tempdir().unwrap();
       write(
           source.path(),
           "vibe.toml",
           &format!(
               "[package]\nkind = 'feat'\ngroup = 'org.example'\nname = 'pkg'\nversion = '1.0.0'\n{}\n[[package.sources]]\nfile = 'vibevm/vibespecs/common/A.xml'\nmedia = 'application/xml'\ninterpretation = 'vibe-spec'\nrole = 'spec'\nloading = 'scan'\n",
               row("package")
           ),
       );
       write(source.path(), "vibevm/vibespecs/common/A.xml", "<spec xmlns=\"https://vibevm.org/spec/1\"/>\n");
       dialect_files(source.path());
       let group = Group::parse("org.example").unwrap();
       let version = "1.0.0".parse().unwrap();
       materialise_with_spec_format(
           root.path(),
           &group,
           "pkg",
           &version,
           source.path(),
           CopyMode::Copy,
           SpecFormat::Xml,
           &ContentHash::from_validated(format!("sha256:{}", "a".repeat(64))),
       )
       .unwrap();
       write_lock(root.path(), false);
       let address = "spec://org.example/pkg/openspec/session#Idle_timeout";
       let current = report(root.path(), Some(SpecFormat::Xml));
       assert_eq!(origin_of(&current, address), session_origin(9, 16));
       let unit = current.units.iter().find(|unit| unit.address == address).unwrap();
       assert_eq!(unit.source.kind, "package");
       assert_eq!(unit.source.package, "org.example/pkg");
       assert!(current.diagnostics.is_empty(), "{:?}", current.diagnostics);

       let slot = slot_abs_path(root.path(), &group, "pkg", &version);
       let tree = slot.join("vibevm/vibespecs/openspec/LOWERED.toml");
       let id = vibe_dialect::recipe("openspec", "2.2").unwrap().id().to_string();
       let text = fs::read_to_string(&tree).unwrap();
       assert!(text.contains(&format!("recipe = \"{id}\"")), "{text}");
       let stale = text.replace(&format!("recipe = \"{id}\""), "recipe = \"openspec/2.2#99\"");
       fs::write(&tree, &stale).unwrap();
       let mut record = read_slot_record(&slot).unwrap();
       for row in &mut record.files {
           if row.path == "vibevm/vibespecs/openspec/LOWERED.toml" {
               row.sha256 = sha256_bytes(stale.as_bytes());
           }
       }
       write_slot_record(&slot, &record).unwrap();
       let stale_report = report(root.path(), Some(SpecFormat::Xml));
       let warnings: Vec<(&str, &str)> = stale_report
           .diagnostics
           .iter()
           .map(|diagnostic| (diagnostic.code, diagnostic.message.as_str()))
           .collect();
       assert_eq!(
           warnings,
           [(
               LOWERED_STALE,
               "the lowered tree `openspec` of `org.example/pkg` was produced by `openspec/2.2#99`; run `vibe install` to derive it again"
           )]
       );
       assert_eq!(origin_of(&stale_report, address), session_origin(9, 16));
       assert_ne!(stale_report.observation.observation_id, current.observation.observation_id);
   }
   ```
   (The package declares a native file row beside its dialect row, so its slot is read on the installed route through the bound rows of POLY-DIALECT-SCAN-4. The `Tokens` document of the package has the same short Purpose and missing scenario as the host's, and no diagnostic of it appears: the slot does not store them.)
3. Run the check (2 passed), then the commands of the gates.
4. Confirm with `bash tools/cargo-test-ran.sh -p vibe-requirements --lib units::` that the units tests of POLY-MODEL-UNITS still pass.
5. Spec edits. In `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml` change `status="spec/done"` to `status="impl/done"` in `<UNITS-FROM-DIALECT-SOURCES fact="true" status="spec/done">` and `<LOWERED-MANIFEST fact="true" status="spec/done">` (each once). In `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml` do the same in `<UNITS-REPORT-ORIGIN fact="true" status="spec/done">` and `<UNITS-REPORT-ROOT-MEMBERS fact="true" status="spec/done">` (each once). Change no other byte. Commit the Write list together.

**Not in this entry.** The text form of the report (unchanged: it prints no origin and no diagnostic); the command and the MCP tool (they print the document this function returns); relation states (POLY-LINK); repeating a dependency's lowering diagnostics.

Entries that write `crates/vibe-requirements/src/sources.rs`, `crates/vibe-requirements/src/units/query.rs` or the PROP files above run one after another.
