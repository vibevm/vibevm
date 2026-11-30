# POLY-DIALECT-SCAN-2

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe_facts::observe_authored_source(root, coordinate, SourceKind::Host)` lowers every dialect row of the selected node in memory, on the legacy and on the declared host route: the requirement rows and units of the lowered documents appear at `spec://<group>/<name>/<mount>/<document path>#<id>` (units in their lowered space), the dialect files join the witnesses, no file inside a mount directory is read, an edition no recipe reads fails the observation with an `unsupported-edition` refusal, and a lowered address that repeats an existing address makes the observation `Invalid`; a `SourceKind::Package` root is never lowered and reads a slot's lowered documents as the XML documents they are.

**Write.** `crates/vibe-facts/src/scan.rs`, `crates/vibe-facts/src/scan/dialect.rs`, `crates/vibe-facts/tests/dialect_scan.rs` (new), `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml`, `vibevm/vibespecs/common/PROP-072-boot-observability.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-facts --test dialect_scan`

**Depends on.** POLY-DIALECT-SCAN-1, POLY-DIALECT-ROW-3, POLY-MODEL-ROWS, POLY-MODEL-UNITS, POLY-OPENSPEC-BASELINE

**Read first.**
- `crates/vibe-facts/src/scan.rs`: `observe_authored_source` (as POLY-MODEL-ROWS-1 and POLY-MODEL-UNITS-2 leave it: `split_coordinate`, `observe_package_policy`, the `Explicit`/`ExplicitEmpty` branch to `declared_capture::observe`, `collect_spec_documents`, the read/witness pass, `Available { facts, documents, units }`), `address_prefix`, `SourceFileWitness::of`, `SourceIssue`.
- `crates/vibe-facts/src/scan/dialect.rs` (POLY-DIALECT-SCAN-1): `capture_dialect_tree` and the private `hold` (holds the node root for no-follow reads) and `capture_in` (captures one row's tree through a held root).
- `crates/vibe-facts/src/units.rs` (POLY-MODEL-UNITS-1): `AuthoredUnit` (field `space: UnitSpace`), `UnitSpace { Baseline, Change, Closed }`, `collect_units(doc, address_prefix, document)`.
- `crates/vibe-facts/src/report.rs`: `authored_facts(doc, prefix)` (emits the rows of `req`/`principle` sections since POLY-MODEL-ROWS-1).
- `crates/vibe-spec/src/source_policy.rs`: `PackagePolicyObservation::manifest`, `recheck_unchanged`, `SourcePolicyError { kind, root, reason }`, `SourcePolicyErrorKind::{Unsupported, Changed}`; `crates/vibe-facts/src/lib.rs`: `RegistryError::SourcePolicy` (a `?` converts a `SourcePolicyError`).
- `crates/vibe-core/src/manifest/source_descriptor/mod.rs`: `dialect_rows`, `in_mount_directory`; `mount.rs`: `mount_directory`.
- `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml`: SOURCE-SCAN-DIALECT-BRANCH, HOST-QUERIES-READ-SOURCES, MOUNT-IS-NOT-A-SOURCE, UNSUPPORTED-EDITION-REFUSES, AMEND-PROP-072-SOURCE-OBSERVATION-LAW.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-081#MOUNT-IS-NOT-A-SOURCE` (rule 3 for the legacy walk; with POLY-DIALECT-ROW-1 to -3 and the walkers all four rules hold), `spec://org.vibevm.core/vibevm/common/PROP-081#AMEND-PROP-072-SOURCE-OBSERVATION-LAW`, and in part `#SOURCE-SCAN-DIALECT-BRANCH` (the installed route of a declared slot comes with POLY-DIALECT-SCAN-4) and `#HOST-QUERIES-READ-SOURCES` (the `vibe change` queries come with POLY-LINK). Status: MOUNT-IS-NOT-A-SOURCE and AMEND-PROP-072-SOURCE-OBSERVATION-LAW become impl/done in this entry (step 5).

**Decisions already made.**
- The check before and after the work: no test target `dialect_scan` exists in `vibe-facts` today, so cargo fails and the wrapper exits non-zero. After the work four tests run and pass.
- `scan.rs`: the public `observe_authored_source` keeps its signature, doc comment and edge, and becomes: `split_coordinate(package_coordinate)?; let policy = vibe_spec::source_policy::observe_package_policy(source_root)?; let observation = observe_with_policy(source_root, package_coordinate, source_kind, &policy)?;` then `match source_kind { SourceKind::Host => dialect::with_dialect_sources(source_root, package_coordinate, &policy, observation), SourceKind::Package => Ok(observation) }`. The new private `fn observe_with_policy(source_root: &Path, package_coordinate: &str, source_kind: SourceKind, policy: &PackagePolicyObservation) -> Result<AuthoredSourceObservation, RegistryError>` holds the former body after those two statements, unchanged except: directly after `collect_spec_documents(source_root, &specs_root, &mut documents)?;` it adds, for `SourceKind::Host` only, `documents.retain(|document| !vibe_core::manifest::in_mount_directory(rows, document));` where `rows` is the node's source rows (`[[package.sources]]` of a package manifest, else `[[project.sources]]`, else none, taken from `policy.manifest()`). A package root (a slot) keeps every document: its lowered tree is the consumer's own output. `scan.rs` grows by about 12 lines (budget 600; it stands near 557 after POLY-MODEL-ROWS-1 and -UNITS-2).
- `scan/dialect.rs` gains `pub(super) fn with_dialect_sources(root: &Path, coordinate: &str, policy: &PackagePolicyObservation, observation: AuthoredSourceObservation) -> Result<AuthoredSourceObservation, RegistryError>` with `#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#SOURCE-SCAN-DIALECT-BRANCH")]`, doing in order:
  1. No manifest, no dialect row, or an `Invalid` observation: return the observation unchanged.
  2. For each `(row, source)` of `dialect_rows(manifest)` in order, `directory = row.selector().path()`: when `vibe_dialect::recipe` or `vibe_dialect::area` is `None`, return `Err(SourcePolicyError { kind: SourcePolicyErrorKind::Unsupported, root: root.to_path_buf(), reason: format!("unsupported-edition: the source row for `{directory}` names the dialect edition `{}/{}`, which this vibe does not read; `vibe dialect list` shows the editions it reads", source.dialect, source.edition) }.into())`. Otherwise `tree = capture_in(&project, directory, area, node_rows)?`, where `let project = hold(root)?;` is called once, before the first row, so the capture and the recheck of step 4 go through one held source read of the node (PROP-081 #DIALECT-SOURCE-TREE: never plain `std::fs`); `lowered = recipe.lower(&tree)`; each tree file adds `SourceFileWitness::of(node_path, &bytes)` to `documents` (node path: the tree path, or `directory/path` when `directory != "."`); for each lowered document, with `path = format!("{}/{}.xml", mount_directory(&source.mount), document.path)` and `prefix = address_prefix(coordinate, &path)?`: its rows are `authored_facts(&document.doc, &prefix)` and its units are `collect_units(&document.doc, &prefix, &path)` with every unit's `space` set to the document's space (`Space::Baseline` → `UnitSpace::Baseline`, `Change` → `Change`, `Closed` → `Closed`). Diagnostics of the recipe never make the observation `Invalid` (POLY-DIALECT-SCAN-5 carries them).
  3. A row whose address equals an address already among `facts` (native or lowered) gives `Ok(AuthoredSourceObservation::Invalid { documents, issue: SourceIssue { path: root.join(<node path of the document's source>), line: 1, message: format!("duplicate full fact address `{address}`") } })`.
  4. Before answering, recheck: capture every row's tree again with `capture_in(&project, directory, area, node_rows)` (the same held root) and compare the `(path, digest)` pairs of `SourceFileWitness::of(<node path>, &bytes)` over its files with those of the first capture of that row; the recaptured bytes are only hashed, never lowered. A row whose pairs differ returns `Err(SourcePolicyError { kind: SourcePolicyErrorKind::Changed, root: root.to_path_buf(), reason: format!("the files of dialect source `{directory}` changed while they were observed") }.into())`; then `policy.recheck_unchanged()?`.
  5. Sort `facts`, `units` by address and `documents` by path, and return `Available { facts, documents, units }`.
  The refusal reasons start with the PROP code and message; `SourcePolicyError`'s own `Display` adds the `violates REQ …PROP-072#SOURCE-ADMISSION-BOUNDARY` citation, so the message of the observation contains both.
- `SourceKind::Package` is never lowered at query time: a slot's lowered documents are native XML under the specs root and the legacy walk reads them (this entry adds no code for it; test 4 shows it).
- Gates: gated crate (no `unwrap`/`expect` in production code); `dialect.rs` grows to about 200 lines; no new public item. Run `cargo test -p vibe-facts` (the existing scan, witness and unit tests stay green), `cargo fmt --all`, `cargo clippy -p vibe-facts --all-targets -- -D warnings`. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Split `observe_authored_source` as decided and add the legacy-walk filter.
2. Add `with_dialect_sources` to `scan/dialect.rs`.
3. Create `crates/vibe-facts/tests/dialect_scan.rs` exactly:
   ```rust
   //! The dialect branch of the source scan (PROP-081 #SOURCE-SCAN-DIALECT-BRANCH).

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#SOURCE-SCAN-DIALECT-BRANCH");

   use std::fs;
   use std::path::Path;

   use vibe_facts::{AuthoredSourceObservation, SourceKind, UnitSpace, observe_authored_source};

   const SPEC: &str = "# Session\n\n## Purpose\n\nSessions keep a signed-in user recognised between requests for a limited time.\n\n## Requirements\n\n### Requirement: Idle timeout\n\nThe system SHALL end a session after 15 minutes without activity.\n\n#### Scenario: Active session is kept\n\n- **WHEN** a request arrives within 15 minutes\n- **THEN** the session stays open\n";

   const ROW: &str = "\n[[project.sources]]\ndirectory = 'openspec'\nmedia = 'text/markdown'\ninterpretation = 'dialect'\nrole = 'spec'\nloading = 'scan'\ndialect = 'openspec'\nedition = '2.2'\nmount = 'openspec'\n";

   const NATIVE: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<spec xmlns=\"https://vibevm.org/spec/1\">\n  <title id=\"root\">Rules</title>\n  <p><RULE fact=\"true\" status=\"spec/done\">One native rule.</RULE></p>\n</spec>\n";

   const STALE: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<spec xmlns=\"https://vibevm.org/spec/1\">\n  <title id=\"root\">Stale</title>\n  <section id=\"Stale\" title=\"Stale\" kind=\"req\" key=\"Stale\">\n    <p>The system SHALL be stale.</p>\n  </section>\n</spec>\n";

   fn write(root: &Path, rel: &str, body: &str) {
       let path = root.join(rel);
       fs::create_dir_all(path.parent().unwrap()).unwrap();
       fs::write(path, body).unwrap();
   }

   fn project(manifest_extra: &str) -> tempfile::TempDir {
       let root = tempfile::tempdir().unwrap();
       write(
           root.path(),
           "vibe.toml",
           &format!("[project]\ngroup = 'org.acme'\nname = 'auth'\nversion = '1.0.0'\n{manifest_extra}"),
       );
       write(root.path(), "openspec/specs/session/spec.md", SPEC);
       write(root.path(), "vibevm/vibespecs/common/RULES.xml", NATIVE);
       write(root.path(), "vibevm/vibespecs/openspec/session.xml", STALE);
       write(
           root.path(),
           "vibevm/vibespecs/openspec/LOWERED.toml",
           "schema = 1\nrecipe = \"openspec/2.2#1\"\nconverter_recipe = \"specdoc/4\"\nsource_directory = \"openspec\"\n",
       );
       root
   }

   fn available(root: &Path, kind: SourceKind) -> AuthoredSourceObservation {
       let observed = observe_authored_source(root, "org.acme/auth", kind).unwrap();
       assert!(matches!(observed, AuthoredSourceObservation::Available { .. }), "{observed:?}");
       observed
   }

   fn assert_lowered(observed: &AuthoredSourceObservation) {
       let AuthoredSourceObservation::Available { facts, documents, units } = observed else {
           unreachable!()
       };
       let addresses: Vec<&str> = facts.iter().map(|fact| fact.address.as_str()).collect();
       assert!(addresses.contains(&"spec://org.acme/auth/openspec/session#Idle_timeout"), "{addresses:?}");
       assert!(addresses.contains(&"spec://org.acme/auth/common/RULES#RULE"), "{addresses:?}");
       assert!(!addresses.iter().any(|address| address.ends_with("#Stale")), "{addresses:?}");
       let witnessed: Vec<&str> = documents.iter().map(|witness| witness.path.as_str()).collect();
       assert!(witnessed.contains(&"openspec/specs/session/spec.md"), "{witnessed:?}");
       assert!(!witnessed.iter().any(|path| path.starts_with("vibevm/vibespecs/openspec/")), "{witnessed:?}");
       let scenario = units
           .iter()
           .find(|unit| unit.address == "spec://org.acme/auth/openspec/session#Idle_timeout-s-Active_session_is_kept")
           .unwrap();
       assert_eq!(scenario.space, UnitSpace::Baseline);
   }

   #[test]
   fn the_legacy_route_lowers_the_dialect_row_and_skips_the_mirror() {
       let root = project(ROW);
       assert_lowered(&available(root.path(), SourceKind::Host));
   }

   #[test]
   fn the_declared_host_route_lowers_the_dialect_row_too() {
       let declared = format!(
           "{ROW}\n[[project.sources]]\ndirectory = 'vibevm/vibespecs/common'\nmedia = 'application/xml'\ninterpretation = 'vibe-spec'\nrole = 'spec'\nloading = 'scan'\n"
       );
       let root = project(&declared);
       assert_lowered(&available(root.path(), SourceKind::Host));
   }

   #[test]
   fn an_edition_no_recipe_reads_fails_the_observation() {
       let root = project(&ROW.replace("'2.2'", "'9.9'"));
       let error = observe_authored_source(root.path(), "org.acme/auth", SourceKind::Host)
           .unwrap_err()
           .to_string();
       assert!(
           error.contains("unsupported-edition: the source row for `openspec` names the dialect edition `openspec/9.9`, which this vibe does not read"),
           "{error}"
       );
   }

   #[test]
   fn a_package_root_reads_its_lowered_documents_without_lowering() {
       let root = tempfile::tempdir().unwrap();
       write(
           root.path(),
           "vibe.toml",
           &format!(
               "[package]\nname = 'auth'\ngroup = 'org.acme'\nkind = 'flow'\nversion = '1.0.0'\n{}",
               ROW.replace("[[project.sources]]", "[[package.sources]]")
           ),
       );
       write(root.path(), "vibevm/vibespecs/openspec/session.xml", STALE);
       let AuthoredSourceObservation::Available { facts, .. } = available(root.path(), SourceKind::Package)
       else {
           unreachable!()
       };
       let addresses: Vec<&str> = facts.iter().map(|fact| fact.address.as_str()).collect();
       assert_eq!(addresses, ["spec://org.acme/auth/openspec/session#Stale"]);
   }
   ```
   (`UnitSpace` and the `units` field come from POLY-MODEL-UNITS; `AuthoredSourceObservation` derives `Debug`.)
4. Run the check (4 passed), then `cargo test -p vibe-facts`, `cargo fmt --all`, `cargo clippy -p vibe-facts --all-targets -- -D warnings`.
5. Spec edits. In `vibevm/vibespecs/common/PROP-072-boot-observability.xml` replace `Whole-change atomicity, hostile ABA and uncooperating writers remain outside this finite observation guarantee.</SOURCE-OBSERVATION-LAW>` (once) with:
   ```
   Whole-change atomicity, hostile ABA and uncooperating writers remain outside this finite observation guarantee. A registered dialect edition is a supported interpretation that may produce units and requirement rows, but only through the lowered documents of a declared dialect directory (PROP-081#SOURCE-SCAN-DIALECT-BRANCH); a dialect row classifies no file, so every file keeps the reader it has without that row, and ordinary Markdown stays inert.</SOURCE-OBSERVATION-LAW>
   ```
   In `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml` change `status="spec/done"` to `status="impl/done"` in `<MOUNT-IS-NOT-A-SOURCE fact="true" status="spec/done">` and `<AMEND-PROP-072-SOURCE-OBSERVATION-LAW fact="true" status="spec/done">` (each once). Change no other byte. Commit the Write list together.

**Not in this entry.** Unit origins and lowering diagnostics on the observation (POLY-DIALECT-SCAN-5); the installed route of a declared slot (POLY-DIALECT-SCAN-3, -4); the `vibe change` queries (POLY-LINK); writing the mirror (POLY-DIALECT-MIRROR-1).

Entries that write `crates/vibe-facts/src/scan.rs`, `crates/vibe-facts/src/scan/dialect.rs` or the PROP files above run one after another.
