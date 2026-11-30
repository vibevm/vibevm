# POLY-LINK-STATE-2

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** In the `vibe-units-report/1` document every relation has the state `resolved` when its target is a live unit or fact of an available source, `void` with the member `heir` (the full address the tombstone's status `ref` names, in either form `#<id>` or `spec://`) when the target is a section or fact whose status state is `void`, `void` without `heir` when that status has no `ref`, and `missing` otherwise, for targets in the project and in installed packages.

**Write.** `crates/vibe-requirements/src/units/links.rs` (new), `crates/vibe-requirements/src/units/links_tests.rs` (new), `crates/vibe-requirements/src/units/mod.rs`, `crates/vibe-requirements/src/units/query.rs`, `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-requirements --lib units::links_tests::`

**Depends on.** POLY-LINK-STATE-1, POLY-MODEL-UNITS

**Read first.**
- `crates/vibe-requirements/src/units/query.rs` (written by POLY-MODEL-UNITS-7, extended by POLY-DIALECT-SCAN-7): `units_query`, in particular the place where it collects the `SourceOutcome`s of every coordinate, builds the set of known addresses (the fact addresses and the unit addresses of every `available` outcome) and gives each `UnitRelation` the state `resolved` or `missing` with `heir: None`; `UnitsContext { selected_root, observed_at, materialized_format }`
- `crates/vibe-requirements/src/units/mod.rs` and `units/report.rs` (POLY-MODEL-UNITS-3): the module list (`mod query;`, `mod report;`, `#[cfg(test)] mod tests;`), the `pub use query::{..}` line (`UnitsContext`, `UnitsQuery`, `UnitsQueryError`, `units_query` and the two limits), `UnitRelation { verb, target, state, heir }` (all `String`, `heir: Option<String>` with `#[serde(skip_serializing_if = "Option::is_none")]`)
- `crates/vibe-requirements/src/sources.rs`: `pub(crate) struct SourceOutcome { result, facts, units }`
- `crates/vibe-facts/src/units.rs` and `report.rs` (POLY-LINK-STATE-1): `Tombstone { heir }`, `AuthoredUnit::tombstone`, `AuthoredFact::tombstone`
- `crates/vibe-requirements/src/tests_query.rs`: `pub(crate) fn project(body: &str) -> TempDir` (host `org.example/demo`) and `pub(crate) fn write_lock(root: &Path, in_place: bool)` (one locked package `org.example/pkg@1.0.0`)
- `crates/vibe-workspace/src/vibedeps.rs`: `slot_abs_path(workspace_root: &Path, group: &Group, name: &str, version: &semver::Version) -> PathBuf`

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-REPORT-RELATION-STATE. Status: UNITS-REPORT-RELATION-STATE becomes impl/done in this entry (step 6).

**Decisions already made.**
- A target resolves by exact string equality with the address of a fact or a unit (a section with an id) of a source whose state is `available`, as POLY-MODEL-UNITS-7 already decided for `resolved`; a version pin, a revision suffix or a dotted anchor in the target is not normalised. Units and facts of every space count; tombstones count as `void`, not as `missing`.
- The `heir` of a `void` relation is always a full address: POLY-LINK-STATE-1 resolves a status `ref` of the form `#<id>` against the document of the tombstone's own address (PROP-079 TOMBSTONE-RENAME, TOMBSTONE-REMOVAL, as amended), and this entry copies `Tombstone::heir` unchanged. The fixture writes both forms: the host tombstone `Renamed` and the package tombstone `Idle_timeout` (in a slot, where a lowered document always uses this form) use `#<id>`, the host fact `OLD-LIMIT` a full `spec://` address.
- New file `units/links.rs`, declared `mod links;` in `units/mod.rs` (its items are `pub(crate)`; POLY-LINK-CHECK-1 adds a public function to the same file). It holds exactly:
  ```rust
  //! What the target of a relation names, over every available source of
  //! one observation (PROP-078 ##UNITS-REPORT-RELATION-STATE): a live unit or
  //! fact, a tombstone with its heir, or nothing.

  specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-REPORT-RELATION-STATE");

  use std::collections::BTreeMap;

  use specmark::spec;
  use vibe_facts::Tombstone;
  use vibe_wire::generated::requirements_report::SourceResultState;

  use crate::sources::SourceOutcome;

  /// The relation state of a target that is a live unit or fact.
  pub(crate) const RESOLVED: &str = "resolved";
  /// The relation state of a target that names nothing observed.
  pub(crate) const MISSING: &str = "missing";
  /// The relation state of a target whose status state is `void`.
  pub(crate) const VOID: &str = "void";

  /// Every fact and unit address of the available sources of one
  /// observation, each with its tombstone when its status state is `void`.
  pub(crate) struct LinkIndex {
      targets: BTreeMap<String, Option<Tombstone>>,
  }

  impl LinkIndex {
      /// The addresses of every outcome whose state is `available`.
      #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-REPORT-RELATION-STATE")]
      pub(crate) fn from_outcomes(outcomes: &[SourceOutcome]) -> LinkIndex {
          let mut targets = BTreeMap::new();
          for outcome in outcomes {
              if outcome.result.state != SourceResultState::Available {
                  continue;
              }
              for fact in &outcome.facts {
                  targets
                      .entry(fact.address.clone())
                      .or_insert_with(|| fact.tombstone.clone());
              }
              for unit in &outcome.units {
                  targets
                      .entry(unit.address.clone())
                      .or_insert_with(|| unit.tombstone.clone());
              }
          }
          LinkIndex { targets }
      }

      /// The state of a relation whose target is written `target`, and the
      /// heir that goes with `void`.
      #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-REPORT-RELATION-STATE")]
      pub(crate) fn state(&self, target: &str) -> (&'static str, Option<String>) {
          match self.targets.get(target) {
              None => (MISSING, None),
              Some(None) => (RESOLVED, None),
              Some(Some(tombstone)) => (VOID, tombstone.heir.clone()),
          }
      }
  }
  ```
- `units_query` keeps its order of work and its sources; only the relation states change: the set of known addresses that POLY-MODEL-UNITS-7 built is removed, `let index = super::links::LinkIndex::from_outcomes(&outcomes);` is built in its place (`outcomes` being the function's list of `SourceOutcome`, whatever its local name), and every relation becomes `let (state, heir) = index.state(&relation.target);` then `UnitRelation { verb: relation.verb.as_str().to_string(), target: relation.target.clone(), state: state.to_string(), heir }`. Recipe 4 of `digest.rs` (`units_observation_id`, POLY-MODEL-UNITS-7) already frames `state` and the optional `heir`, so it needs no edit.
- Gates: vibe-requirements is gated: no `unwrap` or `expect` in production code; no new public item, so no doctest. File budget 600: `links.rs` is about 70 lines, `query.rs` shrinks or grows by under 10 lines. Every new file starts with `specmark::scope!`. `cargo clippy -p vibe-requirements --all-targets -- -D warnings` must pass (the three `pub(crate)` constants are used by `state`). `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Create `units/links.rs` as given; add `mod links;` and `#[cfg(test)] mod links_tests;` to `units/mod.rs`.
2. Change the relation states in `units_query` as decided.
3. Create `units/links_tests.rs`:
   ```rust
   //! Relation states of the units report: resolved, missing, void with the
   //! heir (PROP-078 ##UNITS-REPORT-RELATION-STATE).

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-REPORT-RELATION-STATE");

   use std::fs;
   use std::path::{Path, PathBuf};

   use crate::tests_query::{project, write_lock};
   use crate::units::{UnitRelation, UnitsContext, UnitsQuery, units_query};

   const SESSION: &str = concat!(
       "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
       "  <title id=\"session\">Session</title>\n",
       "  <Remember title=\"Remember\" kind=\"req\" key=\"Remember me\">\n",
       "    <relates verb=\"refines\" ref=\"spec://org.example/demo/common/SESSION#Live\"/>\n",
       "    <relates verb=\"refines\" ref=\"spec://org.example/demo/common/SESSION#Renamed\"/>\n",
       "    <relates verb=\"references\" ref=\"spec://org.example/demo/common/SESSION#Removed\"/>\n",
       "    <relates verb=\"references\" ref=\"spec://org.example/demo/common/SESSION#Absent\"/>\n",
       "    <relates verb=\"supersedes\" ref=\"spec://org.example/demo/common/SESSION#OLD-LIMIT\"/>\n",
       "    <relates verb=\"refines\" ref=\"spec://org.example/pkg/common/POLICY#Idle_timeout\"/>\n",
       "    <relates verb=\"refines\" ref=\"spec://org.example/pkg/common/POLICY#Session_timeout\"/>\n",
       "    <p>The system SHALL remember a session.</p>\n",
       "  </Remember>\n",
       "  <Live title=\"Live\" kind=\"req\" key=\"Live\">\n",
       "    <p>The system SHALL keep a session live.</p>\n",
       "  </Live>\n",
       "  <Renamed title=\"Renamed\" key=\"Renamed\">\n",
       "    <status stage=\"spec\" state=\"void\" ref=\"#Live\"/>\n",
       "  </Renamed>\n",
       "  <Removed title=\"Removed\" key=\"Removed\">\n",
       "    <status stage=\"spec\" state=\"void\" comment=\"No longer needed.\"/>\n",
       "  </Removed>\n",
       "  <Notes title=\"Notes\">\n",
       "    <p><OLD-LIMIT fact=\"true\" status=\"spec/void\" ref=\"spec://org.example/demo/common/SESSION#Live\">Thirty minutes.</OLD-LIMIT></p>\n",
       "  </Notes>\n",
       "</spec>\n",
   );

   const POLICY: &str = concat!(
       "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
       "  <title id=\"policy\">Policy</title>\n",
       "  <Session_timeout title=\"Session timeout\" kind=\"req\" key=\"Session timeout\">\n",
       "    <p>The system SHALL end a session after 15 minutes without activity.</p>\n",
       "  </Session_timeout>\n",
       "  <Idle_timeout title=\"Idle timeout\" key=\"Idle timeout\">\n",
       "    <status stage=\"spec\" state=\"void\" ref=\"#Session_timeout\"/>\n",
       "  </Idle_timeout>\n",
       "</spec>\n",
   );

   const HOST: &str = "spec://org.example/demo/common/SESSION#";
   const PKG: &str = "spec://org.example/pkg/common/POLICY#";

   fn write(base: &Path, rel: &str, body: &str) {
       let path = base.join(vibe_core::layout::current_specs_root()).join(rel);
       fs::create_dir_all(path.parent().unwrap()).unwrap();
       fs::write(path, body).unwrap();
   }

   fn slot(root: &Path) -> PathBuf {
       let group = vibe_core::Group::parse("org.example").unwrap();
       vibe_workspace::vibedeps::slot_abs_path(root, &group, "pkg", &"1.0.0".parse().unwrap())
   }

   fn context(root: &Path) -> UnitsContext {
       UnitsContext {
           selected_root: root.to_path_buf(),
           observed_at: "2026-01-01T00:00:00Z".parse().unwrap(),
           materialized_format: None,
       }
   }

   fn relation(verb: &str, target: String, state: &str, heir: Option<String>) -> UnitRelation {
       UnitRelation {
           verb: verb.to_string(),
           target,
           state: state.to_string(),
           heir,
       }
   }

   fn fixture() -> tempfile::TempDir {
       let root = project("# Rules\n\n@fact:A a.\n");
       write(root.path(), "common/SESSION.xml", SESSION);
       write_lock(root.path(), false);
       write(&slot(root.path()), "common/POLICY.xml", POLICY);
       root
   }

   fn relations_of_remember(root: &Path) -> Vec<UnitRelation> {
       let report = units_query(&UnitsQuery::default(), &context(root)).unwrap();
       report
           .units
           .into_iter()
           .find(|unit| unit.address == format!("{HOST}Remember"))
           .expect("the unit Remember is listed")
           .relations
   }
   ```
4. Tests in that file:
   - `a_relation_to_a_tombstone_is_void_with_its_heir`: `relations_of_remember(fixture().path())` equals, in this order: `relation("refines", format!("{HOST}Live"), "resolved", None)`, `relation("refines", format!("{HOST}Renamed"), "void", Some(format!("{HOST}Live")))`, `relation("references", format!("{HOST}Removed"), "void", None)`, `relation("references", format!("{HOST}Absent"), "missing", None)`, `relation("supersedes", format!("{HOST}OLD-LIMIT"), "void", Some(format!("{HOST}Live")))`, `relation("refines", format!("{PKG}Idle_timeout"), "void", Some(format!("{PKG}Session_timeout")))`, `relation("refines", format!("{PKG}Session_timeout"), "resolved", None)`.
   - `only_a_void_relation_with_a_ref_carries_heir`: with the same relations, `serde_json::to_value(&relations).unwrap()` has `[1]["heir"] == format!("{HOST}Live")` and `[5]["heir"] == format!("{PKG}Session_timeout")`, and `.get("heir").is_none()` for the elements 0, 2, 3 and 6.
   - `the_targets_of_an_unavailable_package_are_missing`: on `fixture()`, `fs::remove_dir_all(slot(root.path())).unwrap()`; the relations 5 and 6 (0-based) now have state `missing` and no heir; the first five are unchanged.
5. Run the check, then `cargo test -p vibe-requirements --lib units::` (the tests `units::query::tests` of POLY-MODEL-UNITS-7 and `units::query::dialect_tests` of POLY-DIALECT-SCAN-7 stay green: their targets are no tombstones, so their relations are `resolved` or `missing` as before), `cargo fmt -p vibe-requirements` and `cargo clippy -p vibe-requirements --all-targets -- -D warnings`.
6. In `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml` change `<UNITS-REPORT-RELATION-STATE fact="true" status="spec/done">` to `<UNITS-REPORT-RELATION-STATE fact="true" status="impl/done">`. Change no other byte.

**Not in this entry.** The `vibe check` findings (POLY-LINK-CHECK), the text form of relations, following a `ref`, normalising a version pin in a target, relation states in the requirements report, and dialect origins or lowering diagnostics in the units report.

Entries that write `crates/vibe-requirements/src/units/mod.rs`, `crates/vibe-requirements/src/units/query.rs`, `crates/vibe-requirements/src/units/links.rs` or `vibevm/vibespecs/common/PROP-078-universal-spec-model.xml` run one after another.
