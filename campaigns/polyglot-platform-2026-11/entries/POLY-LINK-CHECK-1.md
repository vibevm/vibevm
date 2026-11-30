# POLY-LINK-CHECK-1

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe_requirements::units::unit_links(selected_root, materialized_format)` lists, without a limit, every relation stated by a unit of the selected project that is not in space `closed` (kinded units and plain units alike), each with the unit's address, the file that holds the unit (for a unit of a dialect source its dialect file and first line), the verb, the target and the state `resolved`, `missing` or `void` with its heir, resolved over the project and every package its lock selects; relations stated by units of packages are not listed.

**Write.** `crates/vibe-requirements/src/units/links.rs`, `crates/vibe-requirements/src/units/mod.rs`, `crates/vibe-requirements/src/units/unit_links_tests.rs` (new)

**Check.** `bash tools/cargo-test-ran.sh -p vibe-requirements --lib units::unit_links_tests::`

**Depends on.** POLY-LINK-STATE-2, POLY-OPENSPEC-BASELINE (the second test lowers an OpenSpec capability spec of the host)

**Read first.**
- `crates/vibe-requirements/src/units/links.rs` (POLY-LINK-STATE-2): `LinkIndex::{from_outcomes, state}`
- `crates/vibe-requirements/src/units/query.rs` (POLY-MODEL-UNITS-3): `units_query` (the discovery, registry and source loop this function repeats), `UnitsQueryError` (`Query(#[from] QueryError)`)
- `crates/vibe-requirements/src/query.rs`: `query` (the same loop: `Workspace::discover_selected`, `Registry::load_with_witnesses`, `sources::enumerate`, `sources::observe` / `sources::orphan_or_unavailable`)
- `crates/vibe-requirements/src/sources.rs`: `SourceOutcome { result, facts, units }`, `enumerate`, `observe`, `orphan_or_unavailable`
- `crates/vibe-requirements/src/error.rs`: `QueryError::Workspace { source }`, `QueryError::Registry { source }`
- `crates/vibe-facts/src/units.rs`: `AuthoredUnit { address, document, space, relations, origin, .. }`, `UnitSpace`, `DialectOrigin { dialect, edition, file, start_line, end_line }` (POLY-DIALECT-SCAN-5: `file` is the node path of the dialect file, `start_line` a 1-based `u32`). For a unit of a dialect source, `document` is the lowered path `vibevm/vibespecs/<mount>/<document>.xml`, the mirror, which nobody edits; its `origin` names the file the author writes.
- `crates/vibe-requirements/src/units/links_tests.rs` (POLY-LINK-STATE-2): the helpers `write`, `slot`, the use of `tests_query::{project, write_lock}`

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-REPORT-RELATION-STATE (the states, now for the project's own relations without the report's limit). No status changes in this entry.

**Decisions already made.**
- The list serves `vibe check` (POLY-LINK-CHECK-2), which reports the project's own relations: only units of the source whose kind is `host` count; a package's relations are its author's matter. Every unit with relations counts, with or without a kind, because a relation is a statement of the unit (PROP-078 ##UNIT-RELATIONS). Units in space `closed` do not count: they are history (PROP-078 ##UNIT-SPACES), as every diagnostic of an archived OpenSpec change is only Info (PROP-082 ##ARCHIVE-DIAGNOSTICS). There is no limit and no truncation.
- Order: the host units in the order of the host outcome (sorted by address, POLY-MODEL-UNITS-2), and inside one unit its relations in stored order.
- Where a link is shown: a unit of a dialect source is shown at the file the author writes, its `origin.file`, with `line: Some(origin.start_line)` (PROP-081 ##DIAGNOSTIC-FIELDS: a check shows a dialect file by its node path; DESIGN L-6: in the host the mirror is never what a query names); a native unit at its `document`, with `line: None` (a native document records no line).
- Added to `units/links.rs`, below `LinkIndex`, exactly:
  ```rust
  /// One relation that a unit of the selected project states, with the
  /// state of its target (PROP-078 ##UNITS-REPORT-RELATION-STATE).
  #[derive(Debug, Clone, PartialEq, Eq)]
  pub struct UnitLink {
      /// The address of the unit that states the relation.
      pub unit: String,
      /// The file that holds the unit, relative to the project root,
      /// `/`-separated: the dialect file of its origin for a unit of a dialect
      /// source (PROP-081 ##DIAGNOSTIC-FIELDS), else the document it was read from.
      pub document: String,
      /// The first line of the unit in `document` for a unit of a dialect
      /// source; `None` for a native document, which records no line.
      pub line: Option<u32>,
      /// The verb in its wire spelling.
      pub verb: &'static str,
      /// The target, as written.
      pub target: String,
      /// `resolved`, `missing` or `void`.
      pub state: &'static str,
      /// The tombstone's status `ref`, present only when `state` is `void` and the status has one.
      pub heir: Option<String>,
  }

  /// Every relation stated by a unit of the selected project that is not in
  /// space `closed`, resolved over the project and every package its lock
  /// selects, without a limit.
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-REPORT-RELATION-STATE")]
  pub fn unit_links(
      selected_root: &Path,
      materialized_format: Option<SpecFormat>,
  ) -> Result<Vec<UnitLink>, UnitsQueryError> {
      let selected = vibe_workspace::Workspace::discover_selected(selected_root)
          .map_err(|source| QueryError::Workspace { source })?;
      let snapshot = vibe_facts::Registry::load_with_witnesses(&selected.selected_root)
          .map_err(|source| QueryError::Registry { source })?;
      let workspace_root = selected.workspace.root.clone();
      let coords = crate::sources::enumerate(&workspace_root, &selected, &snapshot.registry)?;
      let mut outcomes = Vec::new();
      for coord in &coords {
          outcomes.push(match coord.root.as_deref() {
              Some(_) => crate::sources::observe(coord, &workspace_root, &coords, materialized_format)?,
              None => crate::sources::orphan_or_unavailable(coord, &snapshot.registry)?,
          });
      }
      let index = LinkIndex::from_outcomes(&outcomes);
      let mut links = Vec::new();
      for outcome in &outcomes {
          if outcome.result.source.kind != RequirementSourceKind::Host
              || outcome.result.state != SourceResultState::Available
          {
              continue;
          }
          for unit in &outcome.units {
              if unit.space == UnitSpace::Closed {
                  continue;
              }
              let (document, line) = match &unit.origin {
                  Some(origin) => (origin.file.clone(), Some(origin.start_line)),
                  None => (unit.document.clone(), None),
              };
              for relation in &unit.relations {
                  let (state, heir) = index.state(&relation.target);
                  links.push(UnitLink {
                      unit: unit.address.clone(),
                      document: document.clone(),
                      line,
                      verb: relation.verb.as_str(),
                      target: relation.target.clone(),
                      state,
                      heir,
                  });
              }
          }
      }
      Ok(links)
  }
  ```
  with the imports `use std::path::Path;`, `use vibe_core::manifest::SpecFormat;`, `use vibe_facts::UnitSpace;`, `use vibe_wire::generated::requirements_report::RequirementSourceKind;` (beside the existing `SourceResultState`), `use super::UnitsQueryError;` and `use crate::QueryError;`. `?` on a `QueryError` converts through `UnitsQueryError::Query`.
- `units/mod.rs` gains `pub use links::{UnitLink, unit_links};` and `#[cfg(test)] mod unit_links_tests;`.
- Gates: vibe-requirements is gated: no `unwrap` or `expect` in production code; `UnitLink` and `unit_links` are declared in `units/links.rs`, not in `lib.rs`, so no doctest is required; the error type is the existing `UnitsQueryError`. File budget: `links.rs` ends near 150 lines. `cargo clippy -p vibe-requirements --all-targets -- -D warnings` must pass. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Add `UnitLink` and `unit_links` to `units/links.rs`; extend `units/mod.rs`.
2. Create `units/unit_links_tests.rs`:
   ```rust
   //! The project's own relations with their states, for `vibe check` (PROP-078 ##UNITS-REPORT-RELATION-STATE).

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-REPORT-RELATION-STATE");

   use std::fs;
   use std::path::{Path, PathBuf};

   use crate::tests_query::{project, write_lock};
   use crate::units::{UnitLink, UnitsQueryError, unit_links};

   const SESSION: &str = concat!(
       "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
       "  <title id=\"session\">Session</title>\n",
       "  <Remember title=\"Remember\" kind=\"req\" key=\"Remember me\">\n",
       "    <relates verb=\"refines\" ref=\"spec://org.example/demo/common/SESSION#Live\"/>\n",
       "    <relates verb=\"refines\" ref=\"spec://org.example/demo/common/SESSION#Renamed\"/>\n",
       "    <relates verb=\"references\" ref=\"spec://org.example/demo/common/SESSION#Absent\"/>\n",
       "    <relates verb=\"refines\" ref=\"spec://org.example/pkg/common/POLICY#Session_timeout\"/>\n",
       "    <p>The system SHALL remember a session.</p>\n",
       "  </Remember>\n",
       "  <Live title=\"Live\" kind=\"req\" key=\"Live\">\n",
       "    <p>The system SHALL keep a session live.</p>\n",
       "  </Live>\n",
       "  <Renamed title=\"Renamed\" key=\"Renamed\">\n",
       "    <status stage=\"spec\" state=\"void\" ref=\"spec://org.example/demo/common/SESSION#Live\"/>\n",
       "  </Renamed>\n",
       "</spec>\n",
   );

   const OPENED: &str = concat!(
       "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
       "  <Opened title=\"Opened\">\n",
       "    <relates verb=\"serves\" ref=\"spec://org.example/demo/common/SESSION#Renamed\"/>\n",
       "    <p>Plain text of an open change.</p>\n",
       "  </Opened>\n",
       "</spec>\n",
   );

   const FOLDED: &str = concat!(
       "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
       "  <Folded title=\"Folded\" kind=\"req\">\n",
       "    <relates verb=\"references\" ref=\"spec://org.example/demo/common/SESSION#Absent\"/>\n",
       "    <p>The system SHALL fold a session.</p>\n",
       "  </Folded>\n",
       "</spec>\n",
   );

   const POLICY: &str = concat!(
       "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
       "  <Session_timeout title=\"Session timeout\" kind=\"req\" key=\"Session timeout\">\n",
       "    <relates verb=\"refines\" ref=\"spec://org.example/pkg/common/POLICY#Gone\"/>\n",
       "    <p>The system SHALL end a session after 15 minutes without activity.</p>\n",
       "  </Session_timeout>\n",
       "</spec>\n",
   );

   const HOST: &str = "spec://org.example/demo/common/SESSION#";
   const OPEN: &str = "chg-0123456789abcdef0123456789abcdef";
   const CLOSED: &str = "chg-ffffffffffffffffffffffffffffffff";

   fn write(base: &Path, rel: &str, body: &str) {
       let path = base.join(vibe_core::layout::current_specs_root()).join(rel);
       fs::create_dir_all(path.parent().unwrap()).unwrap();
       fs::write(path, body).unwrap();
   }

   fn slot(root: &Path) -> PathBuf {
       let group = vibe_core::Group::parse("org.example").unwrap();
       vibe_workspace::vibedeps::slot_abs_path(root, &group, "pkg", &"1.0.0".parse().unwrap())
   }

   fn document(rel: &str) -> String {
       vibe_core::machine_json_path(&vibe_core::layout::current_specs_root().join(rel))
   }

   fn link(unit: String, rel: &str, verb: &'static str, target: String, state: &'static str, heir: Option<String>) -> UnitLink {
       UnitLink { unit, document: document(rel), line: None, verb, target, state, heir }
   }

   const OPENSPEC_MANIFEST: &str = concat!(
       "[project]\n", "group = \"org.example\"\n", "name = \"demo\"\n", "version = \"0.1.0\"\n", "\n",
       "[[project.sources]]\n", "directory = \"openspec\"\n", "media = \"text/markdown\"\n",
       "interpretation = \"dialect\"\n", "role = \"spec\"\n", "loading = \"scan\"\n",
       "dialect = \"openspec\"\n", "edition = \"2.2\"\n", "mount = \"openspec\"\n",
   );

   /// A capability spec whose requirement (header on line 9) states one relation.
   const CAPABILITY: &str = concat!(
       "# Session\n", "\n", "## Purpose\n", "\n",
       "Sessions keep a user signed in between requests and end when the user is away.\n", "\n",
       "## Requirements\n", "\n", "### Requirement: Idle timeout\n", "\n",
       "The system SHALL end a session after 15 minutes without activity.\n",
       "**References**: spec://org.example/demo/common/SESSION#Gone\n", "\n",
       "#### Scenario: Session ends when idle\n", "\n",
       "- **WHEN** no request arrives for 15 minutes\n", "- **THEN** the session is closed\n",
   );

   fn fixture() -> tempfile::TempDir {
       let root = project("# Rules\n\n@fact:A a.\n");
       write(root.path(), "common/SESSION.xml", SESSION);
       write(root.path(), &format!("changes/{OPEN}/payload/op-1.xml"), OPENED);
       write(root.path(), &format!("changes/{CLOSED}/payload/op-1.xml"), FOLDED);
       write(root.path(), &format!("changes/{CLOSED}/closure.toml"), "schema = 1\n");
       write_lock(root.path(), false);
       write(&slot(root.path()), "common/POLICY.xml", POLICY);
       root
   }
   ```
3. Tests in that file:
   - `the_project_relations_come_with_their_states`: `unit_links(fixture().path(), None).unwrap()` equals exactly, in this order:
     ```rust
     vec![
         link(format!("spec://org.example/demo/changes/{OPEN}/payload/op-1#Opened"), &format!("changes/{OPEN}/payload/op-1.xml"), "serves", format!("{HOST}Renamed"), "void", Some(format!("{HOST}Live"))),
         link(format!("{HOST}Remember"), "common/SESSION.xml", "refines", format!("{HOST}Live"), "resolved", None),
         link(format!("{HOST}Remember"), "common/SESSION.xml", "refines", format!("{HOST}Renamed"), "void", Some(format!("{HOST}Live"))),
         link(format!("{HOST}Remember"), "common/SESSION.xml", "references", format!("{HOST}Absent"), "missing", None),
         link(format!("{HOST}Remember"), "common/SESSION.xml", "refines", "spec://org.example/pkg/common/POLICY#Session_timeout".to_string(), "resolved", None),
     ]
     ```
     (the closed change's `Folded` and the package's `Session_timeout` also state relations; neither is listed).
   - `a_dialect_unit_is_shown_at_its_file_and_first_line`: `let root = project("# Rules\n\n@fact:A a.\n");`, then `fs::write(root.path().join("vibe.toml"), OPENSPEC_MANIFEST).unwrap();` and the file `root.path().join("openspec/specs/session/spec.md")` (create its parent directories) = `CAPABILITY`. `unit_links(root.path(), None).unwrap()` equals exactly `vec![UnitLink { unit: "spec://org.example/demo/openspec/session#Idle_timeout".to_string(), document: "openspec/specs/session/spec.md".to_string(), line: Some(9), verb: "references", target: "spec://org.example/demo/common/SESSION#Gone".to_string(), state: "missing", heir: None }]` (the lowered document of the mount `openspec` is never named).
   - `a_project_without_a_group_is_refused`: a tempdir whose only file is `vibe.toml` = `[project]\nname = "demo"\nversion = "0.0.1"\n` gives `Err(UnitsQueryError::Query(_))`.
4. Run the check, then `cargo test -p vibe-requirements --lib units::`, `cargo fmt -p vibe-requirements` and `cargo clippy -p vibe-requirements --all-targets -- -D warnings`.

**Not in this entry.** The `vibe check` cell (POLY-LINK-CHECK-2), skipping relations whose ref does not parse (the cell decides that), a CLI or MCP surface for this list, a limit, an end line or a dialect name on `UnitLink`, and any change to `units_query`.

Entries that write `crates/vibe-requirements/src/units/mod.rs` or `crates/vibe-requirements/src/units/links.rs` run one after another.
