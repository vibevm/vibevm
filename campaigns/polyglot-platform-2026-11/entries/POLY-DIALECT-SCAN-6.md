# POLY-DIALECT-SCAN-6

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** The observation of a package slot, on the legacy route (`observe_authored_source(slot, coordinate, SourceKind::Package)`) and on the installed route (`observe_installed_source`), reads the `LOWERED.toml` of every dialect row of the slot manifest once, adds it to the witnesses, gives every unit of a lowered document the space of its `[[document]]` row and the origin of its `[[document.unit]]` row (`file` the node path of `source` under `source_directory`), and adds one `lowered-stale` Warning, with the exact PROP-081 message, for a tree whose `recipe` or `converter_recipe` is not the current one or whose row no recipe reads; the units of such a tree are read as they are.

**Write.** `crates/vibe-facts/src/scan.rs`, `crates/vibe-facts/src/scan/dialect.rs`, `crates/vibe-facts/src/scan/installed.rs`, `crates/vibe-facts/tests/dialect_slot_origins.rs` (new)

**Check.** `bash tools/cargo-test-ran.sh -p vibe-facts --test dialect_slot_origins`

**Depends on.** POLY-DIALECT-SCAN-5, POLY-DIALECT-TREE-1, POLY-DIALECT-SCAN-4

**Read first.**
- `crates/vibe-facts/src/scan.rs`: `observe_authored_source` and its `match source_kind` (POLY-DIALECT-SCAN-2: `SourceKind::Package => Ok(observation)`), `is_plain_file`, `address_prefix`, `SourceFileWitness::of` (field `path`).
- `crates/vibe-facts/src/scan/dialect.rs`: `with_dialect_sources` (POLY-DIALECT-SCAN-2 and -5: the space mapping of step 2, `node_path`, `DialectOrigin`).
- `crates/vibe-facts/src/scan/installed.rs`: `observe_installed_source` (the `binding`, `expected`, `captured`, `documents`, `units` and `diagnostics` values, `resolver.read_installed_source`, `resolver.recheck_installed_package`).
- `crates/vibe-spec/src/resolver/declared.rs`: `PreparedInstalledSource::manifest`, `output_for_source`; the `LOWERED.toml` row of a slot is bound since POLY-DIALECT-SCAN-4 (source path equal to its path, no interpretation).
- `crates/vibe-dialect/src/manifest.rs`: `LoweredManifest::parse`, `ManifestDocument { path, space, change, source, units, .. }`; `src/tree.rs`: `LOWERED_MANIFEST_FILE`, `render_tree`; `src/diagnostic.rs`: `LOWERED_STALE`.
- `crates/vibe-core/src/manifest/source_descriptor/mod.rs`: `dialect_rows`, `DialectSource { dialect, edition, mount }`; `mount.rs`: `mount_directory`.
- `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml`: UNITS-FROM-DIALECT-SOURCES, LOWERED-MANIFEST, SOURCE-SCAN-DIALECT-BRANCH (last sentences: a dependency is never lowered at query time).

**Spec.** In part `spec://org.vibevm.core/vibevm/common/PROP-081#UNITS-FROM-DIALECT-SOURCES` and `#LOWERED-MANIFEST` (the slot half; the units report and both status edits are POLY-DIALECT-SCAN-7). No status changes here.

**Decisions already made.**
- The check before and after the work: no test target `dialect_slot_origins` exists in `vibe-facts` today, so cargo fails and the wrapper exits non-zero. After the work three tests run and pass.
- `scan/dialect.rs` gains `fn unit_space(space: vibe_dialect::Space) -> UnitSpace` (the mapping of step 2 of `with_dialect_sources`, which now calls it) and
  ```rust
  /// The lowered trees of a package slot, read as they are (PROP-081
  /// #UNITS-FROM-DIALECT-SOURCES, #LOWERED-MANIFEST): `trees` pairs each dialect
  /// row of the slot manifest, in manifest order, with the bytes of its
  /// `<mount directory>/LOWERED.toml`, `None` when the slot has no such file.
  /// Every unit of a lowered document gets the space of its document and the
  /// origin of its unit row; a tree of another recipe or converter recipe, or of
  /// a row no recipe reads, adds one `lowered-stale` warning.
  pub(super) fn apply_slot_trees(
      coordinate: &str,
      trees: Vec<(&DialectSource, Option<Vec<u8>>)>,
      units: &mut [AuthoredUnit],
      diagnostics: &mut Vec<Diagnostic>,
  ) -> Result<(), RegistryError> {
      for (source, bytes) in trees {
          let Some(tree) = bytes
              .as_deref()
              .and_then(|bytes| std::str::from_utf8(bytes).ok())
              .and_then(|text| LoweredManifest::parse(text).ok())
          else {
              continue;
          };
          let current = vibe_dialect::recipe(&source.dialect, &source.edition)
              .map(|recipe| recipe.id().to_string());
          if current.as_deref() != Some(tree.recipe.as_str())
              || tree.converter_recipe != vibe_specdoc::CONVERTER_RECIPE
          {
              diagnostics.push(Diagnostic {
                  severity: Severity::Warning,
                  code: LOWERED_STALE,
                  message: format!(
                      "the lowered tree `{}` of `{coordinate}` was produced by `{}`; run `vibe install` to derive it again",
                      source.mount, tree.recipe
                  ),
                  file: None,
                  start_line: None,
                  end_line: None,
                  address: None,
                  fix: None,
              });
          }
          for document in &tree.documents {
              let path = format!("{}/{}.xml", mount_directory(&source.mount), document.path);
              let prefix = address_prefix(coordinate, &path)?;
              let file = node_path(&tree.source_directory, &document.source);
              let lines: BTreeMap<&str, &UnitOrigin> = document
                  .units
                  .iter()
                  .map(|origin| (origin.id.as_str(), origin))
                  .collect();
              for unit in units.iter_mut() {
                  let Some(id) = unit.address.strip_prefix(prefix.as_str()) else {
                      continue;
                  };
                  unit.space = unit_space(document.space);
                  unit.origin = lines.get(id).map(|origin| DialectOrigin {
                      dialect: source.dialect.clone(),
                      edition: source.edition.clone(),
                      file: file.clone(),
                      start_line: origin.start_line,
                      end_line: origin.end_line,
                  });
              }
          }
      }
      Ok(())
  }
  ```
  An absent `LOWERED.toml`, or one that is not UTF-8 or does not parse, gives its row no origin and no diagnostic: such a slot is not current (PROP-081 #SLOT-CURRENCY), and the next install derives it again. The message names the mount (`source.mount`) and the coordinate `group/name`, exactly as UNITS-FROM-DIALECT-SOURCES writes it.
- Legacy route: `scan.rs` replaces `SourceKind::Package => Ok(observation)` with `SourceKind::Package => dialect::with_slot_trees(source_root, package_coordinate, &policy, observation)`. `with_slot_trees` (in `dialect.rs`, `pub(super)`, with `#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#UNITS-FROM-DIALECT-SOURCES")]`) returns an `Invalid` observation, or one of a slot without manifest, unchanged. Otherwise, for each `(_, source)` of `dialect_rows(manifest)` in order, with `relative = format!("{}/{LOWERED_MANIFEST_FILE}", mount_directory(&source.mount))`: when `super::is_plain_file(&source_root.join(&relative))`, it reads the file once with `fs::read` (an error is `RegistryError::Io` with that path) and pushes `SourceFileWitness::of(&relative, &bytes)` to `documents`; then it calls `apply_slot_trees`, sorts `documents` by `path` and returns `Available { facts, documents, units, diagnostics }`. The slot is never lowered here.
- Installed route: in `observe_installed_source`, `documents` becomes `let mut documents`; after the units are collected and before `resolver.recheck_installed_package(…)`, for each `(_, source)` of `dialect_rows` of `binding.manifest()` (none when it is `None`), with the same `relative`: when `binding.output_for_source(&relative).is_some()`, `let bytes = resolver.read_installed_source(expected.group.as_str(), &expected.name, &relative, None)?;` pushes its witness and keeps the bytes. Then, with `let mut diagnostics = Vec::new();` declared before it,
  ```rust
      super::dialect::apply_slot_trees(&coordinate, trees, &mut units, &mut diagnostics).map_err(
          |error| ResolveError::SourceObservation {
              path: coordinate.clone(),
              reason: error.to_string(),
          },
      )?;
  ```
  (`observe_installed_source` returns `Result<_, ResolveError>` and no `From<RegistryError>` exists for `ResolveError`, so a bare `?` does not compile; `apply_slot_trees` fails only when `address_prefix` refuses the coordinate, which the binding already validated, and `ResolveError::SourceObservation { path, reason }` is the existing public variant for an unreadable source), then `documents.sort_by(|a, b| a.path.cmp(&b.path))`, and the observation returns `diagnostics` instead of the `Vec::new()` of POLY-DIALECT-SCAN-5. The read goes through the binding, so the record digest checks it, and the final recheck covers it.
- Gates: gated crate (no `unwrap`/`expect` in production code); file budgets: `dialect.rs` near 300 lines after this entry (budget 600), `installed.rs` about 145, `scan.rs` +0. Run `cargo test -p vibe-facts`, `cargo test -p vibe-requirements` (its installed-source tests read through this route), `cargo fmt --all`, `cargo clippy -p vibe-facts --all-targets -- -D warnings`. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Add `unit_space`, `apply_slot_trees` and `with_slot_trees` to `dialect.rs`; change the `Package` arm of `scan.rs`; extend `observe_installed_source`.
2. Create `crates/vibe-facts/tests/dialect_slot_origins.rs` exactly:
   ```rust
   //! A slot's lowered trees give their units the space and origin of their
   //! LOWERED.toml (PROP-081 #UNITS-FROM-DIALECT-SOURCES, #LOWERED-MANIFEST).

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#UNITS-FROM-DIALECT-SOURCES");

   use std::fs;
   use std::path::Path;

   use vibe_dialect::diagnostic::LOWERED_STALE;
   use vibe_dialect::{Diagnostic, Severity, SourceFile, SourceTree, recipe, render_tree};
   use vibe_facts::{
       AuthoredSourceObservation, AuthoredUnit, DialectOrigin, SourceKind, UnitSpace,
       observe_authored_source,
   };

   const SPEC: &str = "# Session\n\n## Purpose\n\nSessions keep a signed-in user recognised between requests for a limited time.\n\n## Requirements\n\n### Requirement: Idle timeout\n\nThe system SHALL end a session after 15 minutes without activity.\n\n#### Scenario: Active session is kept\n\n- **WHEN** a request arrives within 15 minutes\n- **THEN** the session stays open\n";

   const MANIFEST: &str = "[package]\nname = 'session-policy'\ngroup = 'org.acme'\nkind = 'flow'\nversion = '1.0.0'\n\n[[package.sources]]\ndirectory = 'openspec'\nmedia = 'text/markdown'\ninterpretation = 'dialect'\nrole = 'spec'\nloading = 'scan'\ndialect = 'openspec'\nedition = '2.2'\nmount = 'openspec'\n";

   const TREE: &str = "vibevm/vibespecs/openspec/LOWERED.toml";
   const SCENARIO: &str =
       "spec://org.acme/session-policy/openspec/session#Idle_timeout-s-Active_session_is_kept";

   fn write(root: &Path, rel: &str, body: &[u8]) {
       let path = root.join(rel);
       fs::create_dir_all(path.parent().unwrap()).unwrap();
       fs::write(path, body).unwrap();
   }

   /// A slot as materialisation leaves it: the dialect file and the lowered tree
   /// that `render_tree` gives for it.
   fn slot() -> tempfile::TempDir {
       let slot = tempfile::tempdir().unwrap();
       write(slot.path(), "vibe.toml", MANIFEST.as_bytes());
       write(slot.path(), "openspec/specs/session/spec.md", SPEC.as_bytes());
       let input = SourceTree {
           files: vec![SourceFile {
               path: "specs/session/spec.md".into(),
               bytes: SPEC.as_bytes().to_vec(),
           }],
       };
       let recipe = recipe("openspec", "2.2").unwrap();
       let lowered = recipe.lower(&input);
       for file in render_tree(recipe.id(), "openspec", &input, &lowered) {
           write(slot.path(), &format!("vibevm/vibespecs/openspec/{}", file.path), &file.bytes);
       }
       slot
   }

   fn edit_tree(slot: &Path, from: &str, to: &str) {
       let path = slot.join(TREE);
       let text = fs::read_to_string(&path).unwrap();
       assert!(text.contains(from), "{text}");
       fs::write(path, text.replace(from, to)).unwrap();
   }

   fn observe(slot: &Path) -> (Vec<AuthoredUnit>, Vec<Diagnostic>, Vec<String>) {
       match observe_authored_source(slot, "org.acme/session-policy", SourceKind::Package).unwrap() {
           AuthoredSourceObservation::Available { units, diagnostics, documents, .. } => (
               units,
               diagnostics,
               documents.into_iter().map(|witness| witness.path).collect(),
           ),
           other => panic!("{other:?}"),
       }
   }

   fn unit<'a>(units: &'a [AuthoredUnit], address: &str) -> &'a AuthoredUnit {
       units.iter().find(|unit| unit.address == address).unwrap_or_else(|| panic!("{address}"))
   }

   #[test]
   fn a_slot_tree_gives_its_units_their_origin_and_is_witnessed() {
       let slot = slot();
       let (units, diagnostics, witnessed) = observe(slot.path());
       let scenario = unit(&units, SCENARIO);
       assert_eq!(
           scenario.origin,
           Some(DialectOrigin {
               dialect: "openspec".into(),
               edition: "2.2".into(),
               file: "openspec/specs/session/spec.md".into(),
               start_line: 13,
               end_line: 16,
           })
       );
       assert_eq!(scenario.space, UnitSpace::Baseline);
       assert!(diagnostics.is_empty(), "{diagnostics:?}");
       assert!(witnessed.iter().any(|path| path == TREE), "{witnessed:?}");
   }

   #[test]
   fn the_space_of_a_slot_unit_is_the_space_of_its_document_row() {
       let slot = slot();
       edit_tree(slot.path(), "space = \"baseline\"", "space = \"change\"\nchange = \"add-remember-me\"");
       let (units, diagnostics, _) = observe(slot.path());
       assert_eq!(unit(&units, SCENARIO).space, UnitSpace::Change);
       assert!(diagnostics.is_empty(), "{diagnostics:?}");
   }

   #[test]
   fn a_tree_of_another_recipe_is_read_as_it_is_with_one_warning() {
       let slot = slot();
       let current = recipe("openspec", "2.2").unwrap().id().to_string();
       edit_tree(
           slot.path(),
           &format!("recipe = \"{current}\""),
           "recipe = \"openspec/2.2#99\"",
       );
       let (units, diagnostics, _) = observe(slot.path());
       assert_eq!(
           diagnostics,
           vec![Diagnostic {
               severity: Severity::Warning,
               code: LOWERED_STALE,
               message: "the lowered tree `openspec` of `org.acme/session-policy` was produced by `openspec/2.2#99`; run `vibe install` to derive it again".to_string(),
               file: None,
               start_line: None,
               end_line: None,
               address: None,
               fix: None,
           }]
       );
       assert!(unit(&units, SCENARIO).origin.is_some());
   }
   ```
   (`render_tree` writes `space = "baseline"` on its own line and no `change` key for a baseline document (PROP-081 #LOWERED-MANIFEST-LAYOUT); the reader accepts `change` directly after it.)
3. Run the check (3 passed), then the commands of the gates. Commit the Write list together.

**Not in this entry.** The units report (POLY-DIALECT-SCAN-7); lowering a dependency at query time (never); repeating the recipe diagnostics of a dependency (they are not stored in the slot); a test of the installed route (POLY-DIALECT-SCAN-7 reads a declared slot through it).

Entries that write `crates/vibe-facts/src/scan.rs`, `crates/vibe-facts/src/scan/dialect.rs` or `crates/vibe-facts/src/scan/installed.rs` run one after another.
