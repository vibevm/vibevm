# POLY-LINK-CHECK-2

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe check` runs the new cell `unit_links`, which reports every relation of the project's own units whose target is `missing` as an Error with a message starting `link-missing: ` and every relation whose target is a tombstone as a Warning with a message starting `link-void: ` that names the heir when there is one, each with the project-relative path of the file that holds the unit (for a unit of a dialect source its dialect file and the unit's first line, for a native unit its document and no line); a ref that does not parse is left to the `unit_model` cell.

**Write.** `crates/vibe-check/Cargo.toml`, `Cargo.lock`, `crates/vibe-check/src/checks/unit_links.rs` (new), `crates/vibe-check/src/checks/unit_links/tests.rs` (new), `crates/vibe-check/src/checks/mod.rs`, `crates/vibe-check/src/lib.rs`, `crates/vibe-check/src/lib_tests.rs`, `crates/vibe-check/tests/check_cells_oracle.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-check --lib checks::unit_links::tests::`

**Depends on.** POLY-LINK-CHECK-1

**Read first.**
- `crates/vibe-check/Cargo.toml`: `[dependencies]` (it has `vibe-facts`, `vibe-specdoc`, `vibe-spec`, `vibe-core`, `vibe-workspace`, and no `vibe-requirements`)
- `crates/vibe-check/src/lib.rs`: `enum CheckId`, `CheckId::as_str`, `CheckId::all`, `all_checks` (its doctest `assert_eq!(checks.len(), N);`), the `pub use checks::{..};` list
- `crates/vibe-check/src/checks/mod.rs`: the `pub mod` and `pub use` lists
- `crates/vibe-check/src/checks/facts_sync.rs`: a whole small cell (`#[cell(seam = "Check", variant = "facts-sync")]`)
- `crates/vibe-check/src/report.rs`: `CheckReport::err` and `CheckReport::warn` `(check, path: Option<PathBuf>, line: Option<usize>, msg)`, both with `fix: None`
- `crates/vibe-check/src/lib_tests.rs`: `registration_matches_the_historical_dispatch_order`; `crates/vibe-check/tests/check_cells_oracle.rs`: the `use vibe_check::{..}` list, `each_cell_reports_its_own_check_id`, `all_checks_registers_every_cell_in_dispatch_order`, `empty_project_yields_exactly_the_manifest_validity_error`, `minimal_project_is_clean_through_the_seam`
- `crates/vibe-requirements/src/units/links.rs` (POLY-LINK-CHECK-1): `UnitLink { unit, document, line, verb, target, state, heir }` (`line: Option<u32>`, present for a unit of a dialect source), `unit_links(selected_root, materialized_format)`
- `crates/vibe-orchestrator/src/install/inputs.rs`: `resolve_spec_format` (the rule this cell follows for the format); `crates/vibe-core/src/user_config.rs`: `UserConfig::load`, `InstallConfig::spec_format`

**Spec.** In part spec://org.vibevm.core/vibevm/common/PROP-081#DIAGNOSTIC-CODES-ARE-A-CLOSED-LIST (the rows `link-missing` and `link-void`, "reported by `vibe check`") and spec://org.vibevm.core/vibevm/common/PROP-079#TOMBSTONE-IS-REPORTED-NOT-FOLLOWED. No status changes: the code list is already done, and the code-edge half of the tombstone fact has no entry in this campaign.

**Decisions already made.**
- A new cell, not a part of `unit_model`: PROP-078 ##UNIT-MODEL-CHECK gives `unit_model` exactly five conditions and ##CHECK-RELATION-REF-PARSES says that whether a target exists is not one of them. Resolving a target needs the units of the project and of every locked package, which the units observation of `vibe-requirements` already gathers, so the cell calls `vibe_requirements::units::unit_links` and resolves nothing itself. `vibe-check` gains the dependency `vibe-requirements`; there is no cycle (`vibe-requirements` depends on `vibe-core`, `vibe-safefs`, `vibe-spec`, `vibe-facts`, `vibe-workspace`, `vibe-wire`, `progress-core`; only `vibe-cli` depends on `vibe-check`).
- Add to `crates/vibe-check/Cargo.toml` under `[dependencies]`, after the `vibe-workspace.workspace = true` line and its comment, unless the line `vibe-requirements.workspace = true` is already there (then change nothing in this file):
  ```toml
  # The project's relations are resolved by the units observation of
  # PROP-078 (`vibe_requirements::units::unit_links`); a second resolver
  # here would be a second answer to the same question.
  vibe-requirements.workspace = true
  ```
- `CheckId` gains the variant `UnitLinks` (wire name `unit_links`), appended as the last variant, the last element of `CheckId::all()`, the last element of `all_checks()` (`Box::new(UnitLinksCheck)`) and the last element of both lists in the tests below, after whatever cell is last when this entry starts. Its doc comment:
  ```rust
      /// PROP-078 ##UNITS-REPORT-RELATION-STATE — a relation of one of the
      /// project's own units (outside space `closed`) whose target names
      /// nothing is an Error `link-missing`; one whose target is a
      /// tombstone is a Warning `link-void` naming the heir. A ref that is
      /// not a `spec://` address with an anchor is `unit_model`'s finding.
      UnitLinks,
  ```
  The `all_checks` doctest line `assert_eq!(checks.len(), N);` grows by one from the `N` it holds when this entry starts; no other number changes.
- `crates/vibe-check/src/checks/unit_links.rs`, exactly:
  ```rust
  //! The relations of the project's own units, resolved against the units of
  //! the project and of every package its lock selects: `link-missing` is an
  //! Error and `link-void` a Warning (PROP-081 table of codes, PROP-078
  //! ##UNITS-REPORT-RELATION-STATE).

  specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-REPORT-RELATION-STATE");

  use std::path::{Path, PathBuf};

  use specmark::{cell, spec};
  use vibe_core::manifest::{Manifest, SpecFormat};

  use crate::{Check, CheckId, CheckOptions, CheckReport};

  /// The [`CheckId::UnitLinks`] cell.
  #[cell(seam = "Check", variant = "unit-links")]
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#DIAGNOSTIC-CODES-ARE-A-CLOSED-LIST")]
  pub struct UnitLinksCheck;

  impl Check for UnitLinksCheck {
      fn id(&self) -> CheckId {
          CheckId::UnitLinks
      }

      fn run(&self, project_root: &Path, _opts: &CheckOptions, report: &mut CheckReport) {
          // A tree that is no workspace node, or a node without a group, has
          // no addressable unit; other cells report what is wrong with it.
          let Ok(selected) = vibe_workspace::Workspace::discover_selected(project_root) else {
              return;
          };
          let format = materialized_format(&selected.workspace.root_manifest);
          let Ok(links) = vibe_requirements::units::unit_links(&selected.selected_root, Some(format))
          else {
              return;
          };
          for link in links {
              if !parses(&link.target) {
                  continue;
              }
              let path = Some(PathBuf::from(&link.document));
              let line = link.line.and_then(|line| usize::try_from(line).ok());
              match (link.state, &link.heir) {
                  ("missing", _) => report.err(
                      CheckId::UnitLinks,
                      path,
                      line,
                      format!(
                          "link-missing: unit `{}` has a `{}` relation to `{}`, which resolves to no unit and no fact",
                          link.unit, link.verb, link.target
                      ),
                  ),
                  ("void", Some(heir)) => report.warn(
                      CheckId::UnitLinks,
                      path,
                      line,
                      format!(
                          "link-void: unit `{}` has a `{}` relation to `{}`, which is a tombstone; its heir is `{}`",
                          link.unit, link.verb, link.target, heir
                      ),
                  ),
                  ("void", None) => report.warn(
                      CheckId::UnitLinks,
                      path,
                      line,
                      format!(
                          "link-void: unit `{}` has a `{}` relation to `{}`, which is a tombstone without an heir",
                          link.unit, link.verb, link.target
                      ),
                  ),
                  _ => {}
              }
          }
      }
  }

  /// Whether a target is a `spec://` address with an anchor; one that is not
  /// is reported once, by `unit_model` (PROP-078 ##CHECK-RELATION-REF-PARSES).
  fn parses(target: &str) -> bool {
      vibe_spec::SpecAddress::parse(target).is_ok_and(|address| !address.anchor.is_empty())
  }

  /// The installed representation `vibe install` used, by the rule of
  /// `vibe_orchestrator::resolve_spec_format`: the project's `spec_format`,
  /// else `[install].spec_format` of the user config, else the default.
  fn materialized_format(manifest: &Manifest) -> SpecFormat {
      manifest
          .consumer_node()
          .and_then(|node| node.spec_format)
          .or_else(|| {
              vibe_core::user_config::UserConfig::load()
                  .ok()
                  .and_then(|config| config.install.spec_format)
          })
          .unwrap_or_default()
  }

  #[cfg(test)]
  #[path = "unit_links/tests.rs"]
  mod tests;
  ```
  The format only decides whether a package with explicit source rows can be read; the tests below have none.
- Registration: `pub mod unit_links;` and `pub use unit_links::UnitLinksCheck;` in `checks/mod.rs` (in alphabetical position); `UnitLinksCheck` in the `pub use checks::{..}` list of `lib.rs`.
- Gates: vibe-check is gated: no `unwrap` or `expect` in production code (the cell uses `let .. else`); the cell is referenced from `tests/check_cells_oracle.rs` (conform `cell-has-oracle`); the struct is not in `lib.rs` and is no trait, so it needs no doctest. File budget 600: `lib.rs` is 522 lines at planning and grows by about 10 here (other milestones add cells too; it must stay at or under 600). `cargo clippy -p vibe-check --all-targets -- -D warnings` must pass. Building updates `Cargo.lock`; commit it. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Edit `Cargo.toml` as decided (only when the dependency line is absent); add the variant, its `as_str` arm (`CheckId::UnitLinks => "unit_links",`), its place in `CheckId::all()` and `all_checks()`, the doctest count and the `pub use` entry in `lib.rs`; register the module in `checks/mod.rs`.
2. Create `checks/unit_links.rs` as given.
3. Append `CheckId::UnitLinks` to the list of `registration_matches_the_historical_dispatch_order` in `lib_tests.rs`; in `tests/check_cells_oracle.rs` import `UnitLinksCheck`, add `(Box::new(UnitLinksCheck), CheckId::UnitLinks),` as the last element of `each_cell_reports_its_own_check_id` and `CheckId::UnitLinks` as the last element of `all_checks_registers_every_cell_in_dispatch_order`.
4. Create `checks/unit_links/tests.rs`:
   ```rust
   //! The `unit_links` cell: link-missing and link-void findings (PROP-078 ##UNITS-REPORT-RELATION-STATE).

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-REPORT-RELATION-STATE");

   use std::fs;
   use std::path::Path;

   use super::UnitLinksCheck;
   use crate::test_support::opts;
   use crate::{Check, CheckId, CheckReport, Severity};

   const SESSION: &str = concat!(
       "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
       "  <title id=\"session\">Session</title>\n",
       "  <Remember title=\"Remember\" kind=\"req\" key=\"Remember me\">\n",
       "    <relates verb=\"refines\" ref=\"spec://org.example/demo/common/SESSION#Live\"/>\n",
       "    <relates verb=\"refines\" ref=\"spec://org.example/demo/common/SESSION#Renamed\"/>\n",
       "    <relates verb=\"references\" ref=\"spec://org.example/demo/common/SESSION#Removed\"/>\n",
       "    <relates verb=\"references\" ref=\"spec://org.example/demo/common/SESSION#Absent\"/>\n",
       "    <relates verb=\"refines\" ref=\"spec://org.example/demo#Rule\"/>\n",
       "    <p>The system SHALL remember a session.</p>\n",
       "  </Remember>\n",
       "  <Live title=\"Live\" kind=\"req\" key=\"Live\">\n",
       "    <p>The system SHALL keep a session live.</p>\n",
       "  </Live>\n",
       "  <Renamed title=\"Renamed\" key=\"Renamed\">\n",
       "    <status stage=\"spec\" state=\"void\" ref=\"#Live\"/>\n",
       "  </Renamed>\n",
       "  <Removed title=\"Removed\" key=\"Removed\">\n",
       "    <status stage=\"spec\" state=\"void\"/>\n",
       "  </Removed>\n",
       "</spec>\n",
   );

   fn write(root: &Path, manifest: &str, session: Option<&str>) {
       fs::write(root.join("vibe.toml"), manifest).unwrap();
       if let Some(text) = session {
           let path = root
               .join(vibe_core::layout::current_specs_root())
               .join("common/SESSION.xml");
           fs::create_dir_all(path.parent().unwrap()).unwrap();
           fs::write(path, text).unwrap();
       }
   }

   const GROUPED: &str = "[project]\ngroup = \"org.example\"\nname = \"demo\"\nversion = \"0.1.0\"\n";
   const UNGROUPED: &str = "[project]\nname = \"demo\"\nversion = \"0.0.1\"\n";
   const A: &str = "spec://org.example/demo/common/SESSION#";
   ```
   Test `missing_and_void_relations_are_findings`: a tempdir with `write(root, GROUPED, Some(SESSION))`; `UnitLinksCheck.run(root, &opts(), &mut report)` gives exactly three findings, each with `check == CheckId::UnitLinks`, `path == Some(vibe_core::layout::current_specs_root().join("common/SESSION.xml"))`, `line == None` and `fix == None`, in this order: a Warning with the message ``format!("link-void: unit `{A}Remember` has a `refines` relation to `{A}Renamed`, which is a tombstone; its heir is `{A}Live`")``, a Warning with ``format!("link-void: unit `{A}Remember` has a `references` relation to `{A}Removed`, which is a tombstone without an heir")``, and an Error with ``format!("link-missing: unit `{A}Remember` has a `references` relation to `{A}Absent`, which resolves to no unit and no fact")``. (`Live` resolves and gives nothing; `spec://org.example/demo#Rule` has no document path, so this cell skips it; the tombstone `Renamed` writes its heir in the short form `#Live`, and the finding names the full address, as POLY-LINK-STATE-1 resolves it.)
   Test `a_tree_without_addressable_units_is_silent`: a tempdir with `write(root, UNGROUPED, Some(SESSION))` and an empty tempdir each give no finding.
5. Run the check, then `cargo test -p vibe-check` (the oracle, `lib_tests` and the `all_checks` doctest stay green), `cargo fmt -p vibe-check` and `cargo clippy -p vibe-check --all-targets -- -D warnings`.

**Not in this entry.** Findings for relations of packages or of space `closed`, a `--fix`, following an heir, a line number for a native unit (a native document records none), a test with a dialect source (POLY-LINK-CHECK-1 tests where a dialect unit is shown), a CLI-side wiring outside `all_checks`, and any change to `unit_model` or to `vibe-requirements`.

Entries that write `crates/vibe-check/src/lib.rs`, `crates/vibe-check/src/checks/mod.rs`, `crates/vibe-check/src/lib_tests.rs`, `crates/vibe-check/tests/check_cells_oracle.rs`, `crates/vibe-check/Cargo.toml` or `Cargo.lock` run one after another.
