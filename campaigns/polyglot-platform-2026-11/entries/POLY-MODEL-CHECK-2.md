# POLY-MODEL-CHECK-2

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe check` runs the new cell `unit_model`, which reads every XML spec document of the project's specs root and reports, as Error findings with the project-relative path, no line and no fix, the four structural violations from `vibe_specdoc::unit_rule_violations` and every relation whose ref `vibe_spec::SpecAddress::parse` refuses or leaves without an anchor, ordered by the unit they name and then by condition.

**Write.** `crates/vibe-check/src/checks/unit_model.rs` (new), `crates/vibe-check/src/checks/unit_model/tests.rs` (new), `crates/vibe-check/src/checks/mod.rs`, `crates/vibe-check/src/lib.rs`, `crates/vibe-check/src/lib_tests.rs`, `crates/vibe-check/tests/check_cells_oracle.rs`, `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-check --lib checks::unit_model::tests::`

**Depends on.** POLY-MODEL-CHECK-1, POLY-MODEL-RELATES-1

**Read first.**
- `crates/vibe-check/src/lib.rs`: `enum CheckId`, `CheckId::as_str`, `CheckId::all`, `all_checks` (its doctest asserts the cell count), the `pub use checks::{..};` list
- `crates/vibe-check/src/checks/mod.rs`: the `pub mod` and `pub use` lists
- `crates/vibe-check/src/checks/facts_sync.rs`: a whole small cell (`#[cell(seam = "Check", variant = "facts-sync")]`, `report.err`, the test module)
- `crates/vibe-check/src/report.rs`: `CheckReport::err(check, path, line, msg)` (sets `fix: None`)
- `crates/vibe-check/src/lib_tests.rs`: `registration_matches_the_historical_dispatch_order`
- `crates/vibe-check/tests/check_cells_oracle.rs`: the `use vibe_check::{..}` list, `each_cell_reports_its_own_check_id`, `all_checks_registers_every_cell_in_dispatch_order`, the empty-dir and minimal-project oracles
- `crates/vibe-specdoc/src/unit_model.rs`: `unit_rule_violations`, `UnitRuleViolation` (POLY-MODEL-CHECK-1)
- `crates/vibe-spec/src/address.rs`: `SpecAddress::parse`, field `anchor: Vec<String>` (empty means the whole document)

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-078#UNIT-MODEL-CHECK, #CHECK-SCENARIO-PARENT, #CHECK-SCENARIO-HAS-NO-KINDED-UNIT, #CHECK-PRINCIPLE-NOT-IN-REQ, #CHECK-SIBLING-KEYS-DIFFER, #CHECK-RELATION-REF-PARSES (all under spec://org.vibevm.core/vibevm/common/PROP-078). Status: these six become impl/done in this entry. `UNIT-RULES-FUNCTION` stays `spec/done` until the fold of POLY-OVERLAY also calls the function.

**Decisions already made.**
- `CheckId` gains the variant `UnitModel` (wire name `unit_model`), appended after `SystemPrompt` everywhere a list of check ids is written: the enum, `as_str`, `CheckId::all()`, `all_checks()` (as `Box::new(UnitModelCheck)`), `lib_tests.rs`, and both lists of `tests/check_cells_oracle.rs`. If another milestone appended a cell first, `UnitModel` goes after it. The `all_checks` doctest's `assert_eq!(checks.len(), N);` grows by one from whatever N it holds. Doc comment of the variant:
  ```rust
      /// PROP-078 §10 — the unit model of the project's own XML specs: a
      /// `scenario` sits directly in a `req` and holds no kinded unit, a
      /// `principle` is not inside a `req`, sibling keys differ, and every
      /// relation ref is a `spec://` address with an anchor.
      UnitModel,
  ```
- The cell is `pub struct UnitModelCheck;` with `#[cell(seam = "Check", variant = "unit-model")]` (conform `cell-name-is-computed`: `UnitModel` + `Check`), in `crates/vibe-check/src/checks/unit_model.rs` with `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#UNIT-MODEL-CHECK");`, registered by `pub mod unit_model;` / `pub use unit_model::UnitModelCheck;` in `checks/mod.rs` and in lib.rs's `pub use checks::{..}` list.
- Documents: every regular file (not a symlink: `walkdir` without following links, `file_type().is_file()`) with extension `xml` under `project_root.join(vibe_core::layout::current_specs_root())`, except the generated static lane `project_root.join(vibe_core::layout::current_boot_static_xml())`, as the facts scan skips it. Each is read with `std::fs::read_to_string` and `vibe_specdoc::from_xml_with(&text, Vocabulary::Spec)`; a read or parse failure produces no finding. Documents are visited sorted by their project-relative path. Materialised dependency copies live outside the specs root and are never read. A missing specs root yields nothing.
- Per document: `let violations = vibe_specdoc::unit_rule_violations(&doc);`, then for every unit (section with an id) in pre-order document order: first the messages of the violations whose `section_id` is that id (ids are unique in one document), in their order; then, for each relation of the unit in stored order whose target fails `vibe_spec::SpecAddress::parse(&relation.target).is_ok_and(|address| !address.anchor.is_empty())`, the message
  ```
  unit `{id}` has a `{verb}` relation whose ref `{ref}` is not a spec:// address with an anchor
  ```
  with `{verb}` the wire spelling and `{ref}` the target as written. Every message becomes `report.err(CheckId::UnitModel, Some(<project-relative path>), None, message)`.
- Gates: vibe-check is gated: no `unwrap`/`expect` in production code; the cell is referenced from `tests/check_cells_oracle.rs` (conform `cell-has-oracle`). File budget: lib.rs is 522 lines and grows by about 8. `cargo clippy -p vibe-check --all-targets -- -D warnings` must pass. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Add the `CheckId::UnitModel` variant, its `as_str` arm, its place in `CheckId::all()` and `all_checks()`, the doctest count, and the `pub use` entry in lib.rs; add `pub mod unit_model;` and `pub use unit_model::UnitModelCheck;` to `checks/mod.rs`.
2. Create `checks/unit_model.rs` with the cell (`fn id` returns `CheckId::UnitModel`; `fn run(&self, project_root: &Path, _opts: &CheckOptions, report: &mut CheckReport)`), a private `fn documents(project_root: &Path) -> Vec<(PathBuf, SpecDoc)>` and a private `fn document_findings(doc: &SpecDoc) -> Vec<String>` as decided, and `#[cfg(test)] #[path = "unit_model/tests.rs"] mod tests;`.
3. Append `CheckId::UnitModel` to the list of `registration_matches_the_historical_dispatch_order` in `lib_tests.rs`; in `tests/check_cells_oracle.rs` import `UnitModelCheck`, add `(Box::new(UnitModelCheck), CheckId::UnitModel)` to `each_cell_reports_its_own_check_id` and `CheckId::UnitModel` to the end of `all_checks_registers_every_cell_in_dispatch_order`.
4. Create `checks/unit_model/tests.rs` (header `//! The unit_model cell (PROP-078 ##UNIT-MODEL-CHECK).`, then `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#UNIT-MODEL-CHECK");`; imports `crate::test_support::opts`, `crate::{Check, CheckId, CheckReport, Severity, all_checks}`, `super::UnitModelCheck`) with a project tempdir holding `vibe.toml` = `[project]\nname = "demo"\nversion = "0.0.1"\n`, and below `vibe_core::layout::current_specs_root()`: `common/GOOD.xml` = `GOOD`, `common/BAD.xml` = `BAD`, `common/BROKEN.xml` = `<spec>`, `common/NOTES.md` = `# Notes\n`, plus `LOOSE` written at `vibe_core::layout::current_boot_static_xml()`:
   ```rust
   const GOOD: &str = concat!(
       "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
       "  <Rule title=\"Rule\" kind=\"req\" key=\"Rule\">\n",
       "    <relates verb=\"refines\" ref=\"spec://org.example/demo/common/BAD#Rule\"/>\n",
       "    <Kept title=\"Kept\" kind=\"scenario\" key=\"Kept\"/>\n",
       "  </Rule>\n",
       "  <Least title=\"Least\" kind=\"principle\"/>\n",
       "</spec>\n",
   );

   const BAD: &str = concat!(
       "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
       "  <Loose title=\"Loose\" kind=\"scenario\">\n",
       "    <relates verb=\"refines\" ref=\"spec://org.example/demo#Rule\"/>\n",
       "    <p>A scenario at the top level.</p>\n",
       "  </Loose>\n",
       "  <Rule title=\"Rule\" kind=\"req\" key=\"Rule\">\n",
       "    <relates verb=\"references\" ref=\"spec://org.example/demo/common/GOOD#Rule\"/>\n",
       "    <Nested title=\"Nested\" kind=\"scenario\">\n",
       "      <Inner title=\"Inner\" kind=\"principle\">\n",
       "        <p>A principle inside a scenario inside a requirement.</p>\n",
       "      </Inner>\n",
       "    </Nested>\n",
       "  </Rule>\n",
       "  <Twin title=\"Twin\" kind=\"req\" key=\"Rule\"/>\n",
       "</spec>\n",
   );

   const LOOSE: &str = "<spec xmlns=\"https://vibevm.org/spec/1\">\n  <S title=\"S\" kind=\"scenario\"/>\n</spec>\n";
   ```
   Test `bad_units_are_errors_in_unit_then_condition_order`: `UnitModelCheck.run(project, &opts(), &mut report)` gives exactly five findings, each with `check == CheckId::UnitModel`, `severity == Severity::Error`, `path == Some(vibe_core::layout::current_specs_root().join("common/BAD.xml"))`, `line == None`, `fix == None`, and these messages in this order:
   ```text
   unit `Loose` has kind `scenario`, but the section that contains it is not a unit of kind `req`
   unit `Loose` has a `refines` relation whose ref `spec://org.example/demo#Rule` is not a spec:// address with an anchor
   unit `Inner` has kind `principle` and lies inside the `scenario` unit `Nested`; a scenario contains no kinded unit
   unit `Inner` has kind `principle` and lies inside the `req` unit `Rule`; a principle is not part of a requirement
   units `Rule` and `Twin` are siblings and have the same key `Rule`
   ```
   (GOOD, BROKEN, NOTES.md and the generated static lane add nothing.) Test `a_project_without_xml_specs_is_silent`: a tempdir with only `vibe.toml` gives no finding. Test `the_cell_is_registered_under_its_wire_name` (so the focused check proves that `vibe check` runs the cell, not only that the cell works when called directly); it asserts presence, never a total number of cells:
   ```rust
   #[test]
   fn the_cell_is_registered_under_its_wire_name() {
       assert_eq!(CheckId::UnitModel.as_str(), "unit_model");
       assert_eq!(UnitModelCheck.id(), CheckId::UnitModel);
       assert!(CheckId::all().contains(&CheckId::UnitModel));
       assert!(
           all_checks()
               .iter()
               .any(|check| check.id() == CheckId::UnitModel)
       );
   }
   ```
5. In `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml` change `status="spec/done"` to `status="impl/done"` in exactly these six opening tags: `<UNIT-MODEL-CHECK fact="true" status="spec/done">`, `<CHECK-SCENARIO-PARENT fact="true" status="spec/done">`, `<CHECK-SCENARIO-HAS-NO-KINDED-UNIT fact="true" status="spec/done">`, `<CHECK-PRINCIPLE-NOT-IN-REQ fact="true" status="spec/done">`, `<CHECK-SIBLING-KEYS-DIFFER fact="true" status="spec/done">`, `<CHECK-RELATION-REF-PARSES fact="true" status="spec/done">`.
6. Run the check, then `cargo test -p vibe-check` (the oracle, `lib_tests` and the `all_checks` doctest must pass), `cargo fmt -p vibe-check` and `cargo clippy -p vibe-check --all-targets -- -D warnings`.

**Not in this entry.** A second implementation of the four structural rules (the cell only maps `unit_rule_violations`), resolving whether a relation target exists (the units report shows that), reading materialised dependency copies, link findings (`link-missing`, `link-void` are POLY-LINK-CHECK), and any `--fix`.

Entries that write `crates/vibe-check/src/lib.rs`, `crates/vibe-check/src/lib_tests.rs`, `crates/vibe-check/src/checks/mod.rs`, `crates/vibe-check/tests/check_cells_oracle.rs` or `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml` run one after another, including the entries of POLY-COEXIST, POLY-DIALECT and POLY-LINK that add a `vibe check` cell.
