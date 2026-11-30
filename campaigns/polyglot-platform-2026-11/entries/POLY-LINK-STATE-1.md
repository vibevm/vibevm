# POLY-LINK-STATE-1

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe_facts::collect_units` and `vibe_facts::authored_facts` mark every section and every fact whose status state is `void` as a tombstone (`tombstone: Some(Tombstone { heir })`, `heir` being the full address the status `ref` names when it has one: a `#<id>` ref resolved against the document of the tombstone's own address, a `spec://` ref as written), and every other unit and fact with `tombstone: None`.

**Write.** `crates/vibe-facts/src/units.rs`, `crates/vibe-facts/src/report.rs`, `crates/vibe-facts/src/lib.rs`, `crates/vibe-facts/src/scan.rs`, `crates/vibe-facts/src/scan_tests.rs`, `crates/vibe-facts/src/tombstone_tests.rs` (new), plus every other file that `grep -rn "AuthoredFact {" crates` or `grep -rn "AuthoredUnit {" crates` lists when this entry starts

**Check.** `bash tools/cargo-test-ran.sh -p vibe-facts --lib tombstone_tests::`

**Depends on.** POLY-MODEL-UNITS, POLY-MODEL-ROWS, POLY-DIALECT-SCAN (this entry adds a field to two structs; it runs after the dialect branch of the scan so that every literal of them already exists and is fixed here)

**Read first.**
- `crates/vibe-facts/src/units.rs` (exists once POLY-MODEL-UNITS is done): `AuthoredUnit` (its last field is `origin: Option<DialectOrigin>`, added by POLY-DIALECT-SCAN-5), `collect_units`, the private `collect_section` (the one production literal of `AuthoredUnit`; it binds `let address = format!("{prefix}{id}");` before the literal)
- `crates/vibe-facts/src/report.rs`: `AuthoredFact`, `collect_unit`, and `kinded_row` (added by POLY-MODEL-ROWS: a literal built from a `Section`)
- `crates/vibe-facts/src/lib.rs`: the line `pub use units::{AuthoredUnit, UnitSpace, assign_native_spaces, collect_units, native_unit_space};` and the `#[cfg(test)]` module list at the end (`mod scan_tests;`, `mod scan_witness_tests;`, `mod tests;`)
- `crates/vibe-facts/src/scan_tests.rs`: the eight `AuthoredFact {` literals (in the tests near lines 71, 260-283 and 346-360)
- `crates/vibe-facts/src/scan.rs`: the doctest of `join_adoption` (`let authored = [AuthoredFact {`)
- `crates/vibe-specdoc/src/doc.rs`: `StatusEl` (fields `state: progress_core::model::State`, `r#ref: Option<String>`), `Section::status`, `Fact::status`
- `progress_core::model::State` (`State::Void`)

**Spec.** In part spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-REPORT-RELATION-STATE (what a tombstone is, for the relation state), spec://org.vibevm.core/vibevm/common/PROP-079#TOMBSTONE-IS-REPORTED-NOT-FOLLOWED, and the reader's sentence of spec://org.vibevm.core/vibevm/common/PROP-079#TOMBSTONE-RENAME and #TOMBSTONE-REMOVAL ("Every reader resolves `#<id>` against the address of the tombstone's own document"; the writing of tombstones belongs to the editions). No status changes in this entry: the state `void` reaches the units report in POLY-LINK-STATE-2.

**Decisions already made.**
- One new public type in `units.rs`, re-exported from `lib.rs` by adding `Tombstone` to the existing `pub use units::{..}` line. Exactly:
  ```rust
  /// What a status in state `void` says about the address that carries it:
  /// the unit or fact is a tombstone (PROP-079 ##TOMBSTONE-FORM), and `heir`
  /// is the full address its status `ref` names (PROP-079 ##TOMBSTONE-RENAME,
  /// PROP-078 ##UNITS-REPORT-RELATION-STATE). vibe never follows it on its own.
  #[derive(Debug, Clone, PartialEq, Eq)]
  pub struct Tombstone {
      /// The status `ref` as a full address: a `#<id>` ref names `<id>` in the
      /// document of the tombstone's own address; a `spec://` ref is kept as written.
      pub heir: Option<String>,
  }

  impl Tombstone {
      /// `Some` exactly when `status` is present and its state is `void`;
      /// `address` is the address of the unit or fact that carries `status`.
      #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-079#TOMBSTONE-IS-REPORTED-NOT-FOLLOWED")]
      #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-079#TOMBSTONE-RENAME")]
      pub fn of(status: Option<&StatusEl>, address: &str) -> Option<Tombstone> {
          status
              .filter(|status| status.state == State::Void)
              .map(|status| Tombstone {
                  heir: status.r#ref.as_deref().map(|heir| match heir.strip_prefix('#') {
                      Some(id) => {
                          let document = address
                              .split_once('#')
                              .map_or(address, |(document, _)| document);
                          format!("{document}#{id}")
                      }
                      None => heir.to_string(),
                  }),
              })
      }
  }
  ```
  with `use progress_core::model::State;` and `StatusEl` added to the existing `use vibe_specdoc::doc::{..}` line of `units.rs`. The two forms are those of the amended PROP-079 TOMBSTONE-RENAME and TOMBSTONE-REMOVAL: `#<id>` for an heir in the tombstone's own document (a lowered document always writes this form, because a recipe does not know the coordinate) and a full `spec://` address otherwise. So every `heir` a report shows is a full address.
- `AuthoredUnit` gains, as its last field (after `origin`):
  ```rust
      /// `Some` when the section's status state is `void`: the unit is a
      /// tombstone, with the full address of its heir when the status names one.
      pub tombstone: Option<Tombstone>,
  ```
  `collect_section` fills it with `tombstone: Tombstone::of(section.status.as_ref(), &address),`, where `address` is the local that `collect_section` already binds before the literal (the literal's `address` field is `address.clone()`).
- `AuthoredFact` (`report.rs`) gains, as its last field:
  ```rust
      /// `Some` when the status state of the fact, or of the kinded section
      /// the row stands for, is `void`: the address is a tombstone, with the
      /// full address of its heir when the status names one (PROP-078
      /// ##UNITS-REPORT-RELATION-STATE).
      pub tombstone: Option<crate::Tombstone>,
  ```
  `collect_unit` fills it with `tombstone: crate::Tombstone::of(fact.status.as_ref(), &address),` and `kinded_row` with `tombstone: crate::Tombstone::of(section.status.as_ref(), &address),`, `address` being in each the value the same literal gives its `address` field (bound to a local first when it is computed inline).
- Every other literal of the two structs: at planning time the only production literals are `collect_section`, `collect_unit` and `kinded_row` (the dialect branch of the scan calls `collect_units` and `authored_facts` and builds no literal of its own); every literal in a test or a doctest gets `tombstone: None`. At planning time the test and doctest literals are the eight in `scan_tests.rs` and the one in the `join_adoption` doctest of `scan.rs`; run both greps of the Write line before editing and give `tombstone: None` to every literal they find in a test or a doctest. A hit that is not a struct literal (a type in a signature such as `-> &'a AuthoredUnit {`, or a pattern that ends in `..`) needs no edit. Should a grep find a production literal outside the three named functions, stop and report it: it is not planned.
- Facts and units keep every other field and their order; a non-void status (`impl/done`, `spec/plan`, ...) gives `tombstone: None`.
- Gates: vibe-facts is gated: no `unwrap` or `expect` in production code; `Tombstone` lives in `units.rs`, not in `lib.rs`, so no doctest is required. File budget 600: `units.rs` grows by about 40 lines, `report.rs` by about 10, `scan_tests.rs` (405 lines at planning) by 8, `lib.rs` by 2. The new test file starts with `specmark::scope!`. `cargo clippy -p vibe-facts --all-targets -- -D warnings` must pass. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Add `Tombstone` and the `AuthoredUnit` field to `units.rs`, the `AuthoredFact` field and its two fills to `report.rs`, `Tombstone` to the re-export line of `lib.rs`.
2. Run the two greps of the Write line and give every literal its `tombstone` value as decided.
3. Add `#[cfg(test)] mod tombstone_tests;` beside `mod scan_tests;` in `lib.rs`. Create `crates/vibe-facts/src/tombstone_tests.rs`:
   ```rust
   //! Tombstones of units and facts carry their heir (PROP-079 ##TOMBSTONE-IS-REPORTED-NOT-FOLLOWED).

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-079#TOMBSTONE-IS-REPORTED-NOT-FOLLOWED");

   use crate::{Tombstone, authored_facts, collect_units};

   const DOC: &str = concat!(
       "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
       "  <title id=\"doc\">Doc</title>\n",
       "  <Live title=\"Live\" kind=\"req\" key=\"Live\">\n",
       "    <p>The system SHALL stay live.</p>\n",
       "  </Live>\n",
       "  <Renamed title=\"Renamed\" key=\"Renamed\">\n",
       "    <status stage=\"spec\" state=\"void\" ref=\"spec://org.example/demo/common/DOC#Live\"/>\n",
       "  </Renamed>\n",
       "  <Removed title=\"Removed\" key=\"Removed\">\n",
       "    <status stage=\"spec\" state=\"void\" comment=\"No longer needed.\"/>\n",
       "  </Removed>\n",
       "  <Moved title=\"Moved\" key=\"Moved\">\n",
       "    <status stage=\"spec\" state=\"void\" ref=\"#Live\"/>\n",
       "  </Moved>\n",
       "  <Done title=\"Done\" kind=\"req\" key=\"Done\">\n",
       "    <status stage=\"impl\" state=\"done\"/>\n",
       "    <p>The system SHALL finish.</p>\n",
       "  </Done>\n",
       "  <Notes title=\"Notes\">\n",
       "    <p><OLD-LIMIT fact=\"true\" status=\"spec/void\" ref=\"spec://org.example/demo/common/DOC#Live\">Thirty minutes.</OLD-LIMIT></p>\n",
       "    <p><OLD-GRACE fact=\"true\" status=\"spec/void\" ref=\"#Live\">Five minutes.</OLD-GRACE></p>\n",
       "    <p><KEPT fact=\"true\" status=\"spec/done\">Kept.</KEPT></p>\n",
       "  </Notes>\n",
       "</spec>\n",
   );

   const PREFIX: &str = "spec://org.example/demo/common/DOC#";
   const HEIR: &str = "spec://org.example/demo/common/DOC#Live";
   ```
   (`Renamed` and `OLD-LIMIT` write their heir as a full address, `Moved` and `OLD-GRACE` in the short form `#Live`; both forms give the same full `heir`.)
4. Tests in that file, each finding a value by its address `PREFIX + <id>` and failing with the address when it is absent:
   - `a_void_section_is_a_tombstone_with_its_heir`: `let doc = vibe_specdoc::from_xml(DOC).unwrap(); let units = collect_units(&doc, PREFIX, "vibevm/vibespecs/common/DOC.xml");` gives `tombstone == Some(Tombstone { heir: Some(HEIR.to_string()) })` for `Renamed` and for `Moved`, `Some(Tombstone { heir: None })` for `Removed`, and `None` for `Live`, `Done` and `Notes`.
   - `a_void_fact_is_a_tombstone_with_its_heir`: `authored_facts(&doc, PREFIX)` gives `tombstone == Some(Tombstone { heir: Some(HEIR.to_string()) })` for `OLD-LIMIT` and for `OLD-GRACE`, and `None` for `KEPT`, `Live` and `Done` (the rows of the two `req` sections).
   - `only_the_void_state_makes_a_tombstone`: `Tombstone::of(None, HEIR) == None`; `Tombstone::of(doc.sections[4].status.as_ref(), &format!("{PREFIX}Done")) == None` (the `impl/done` status of `Done`); `Tombstone::of(doc.sections[1].status.as_ref(), "spec://org.example/other/common/X#Renamed") == Some(Tombstone { heir: Some(HEIR.to_string()) })` (a full ref is kept whatever the address); `Tombstone::of(doc.sections[3].status.as_ref(), "spec://org.example/other/common/X#Moved") == Some(Tombstone { heir: Some("spec://org.example/other/common/X#Live".to_string()) })` (a short ref takes the document of the given address).
5. Run the check, then `cargo test -p vibe-facts` (every existing test stays green), `cargo check --workspace --tests` (no literal outside vibe-facts is left without the field), `cargo fmt -p vibe-facts` and `cargo clippy -p vibe-facts --all-targets -- -D warnings`.

**Not in this entry.** Using the tombstones in a report (POLY-LINK-STATE-2), following a `ref`, a `comment` field on `Tombstone`, and any change to the requirements report or to the facts registry.

Entries that write `crates/vibe-facts/src/lib.rs`, `crates/vibe-facts/src/units.rs`, `crates/vibe-facts/src/report.rs` or `crates/vibe-facts/src/scan.rs` run one after another.
