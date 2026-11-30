# POLY-DIALECT-SLOT-2

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** Materialising a package with a dialect row writes the lowered tree into its slot on all three routes (mixed copy, transformed walk, declared walk): the slot holds `vibevm/vibespecs/<mount>/LOWERED.toml` and one `<document path>.xml` per lowered document, byte-equal to `render_tree`, recorded as rows with `disposition = "converted"` and a `source` (the dialect file, or the declared directory for `LOWERED.toml`) in mixed and transformed records alike, while the dialect files stay copied files, a carried mirror is never copied, and a `markdown` slot refuses before anything is written.

**Write.** `crates/vibe-workspace/src/vibedeps/derived.rs`, `crates/vibe-workspace/src/vibedeps/derived/declared.rs`, `crates/vibe-workspace/src/vibedeps/derived/materialise.rs`, `crates/vibe-workspace/src/vibedeps.rs`, `crates/vibe-workspace/src/vibedeps/source_policy.rs`, `crates/vibe-workspace/src/vibedeps/slot_record.rs`, `crates/vibe-workspace/src/vibedeps/tests_dialect.rs` (new), `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml`, `vibevm/vibespecs/common/PROP-072-boot-observability.xml`, `vibevm/vibespecs/common/PROP-054-lifecycle-and-extensions.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-workspace --lib vibedeps::tests_dialect`

**Depends on.** POLY-DIALECT-SLOT-1

**Read first.**
- `crates/vibe-workspace/src/vibedeps/derived/dialect.rs` (POLY-DIALECT-SLOT-1): `lower_slot`, `SlotLowering { carried, outputs }`, `LoweredOutput { path, bytes, source }`; and in `crates/vibe-workspace/src/vibedeps/derived.rs` the lines `mod dialect;` (with its `cfg_attr` attribute) and `mod dialect_tests;`.
- `crates/vibe-workspace/src/vibedeps/derived/declared.rs`: `prepare` (the loop `for (original, observation) in policy.inventory()`, the maps `outputs` and `addresses`, `reserve`, the `boot_snippet` check after the loop, the ancestor check, the final sorts).
- `crates/vibe-workspace/src/vibedeps/derived/materialise.rs`: the transformed walk after `collect_files(content_src, content_src, view.as_ref(), &mut sources)?;` (the `outputs` set, the loop over `sources`, `files.push(SlotFile { … })`).
- `crates/vibe-workspace/src/vibedeps.rs`: `materialise_observed_report` (`let incoming = slot_diff::prepare_source_tree(…)?;` and the `files` rows with `source: None, disposition: None`).
- `crates/vibe-workspace/src/vibedeps/source_policy.rs`: `SourcePolicy` (`observed`, `refused`, `manifest`, `root`).
- `crates/vibe-workspace/src/vibedeps/slot_record.rs`: `validate_mixed_shape`, `SlotFileDisposition` (derives `PartialEq`), `read_slot_record`.
- `crates/vibe-workspace/src/vibedeps/slot_diff.rs`: `PreparedSlotFile::from_bytes`, `path_wire`, `sha256`, `sort_prepared_files` (this file has 603 lines and is not edited).
- `crates/vibe-workspace/src/vibedeps/tests_transformed.rs`: test helpers (`group`, `version`, `source_hash`, `write`, `materialise_with_spec_format`, `slot_abs_path`).

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-081#SLOT-LOWERING`, `#SLOT-RECORD-ROWS`, `#CARRIED-MIRROR-UNTRUSTED`, `#MARKDOWN-TARGET-REFUSES`, `#AMEND-PROP-072-SOURCE-DECLARED-MATERIALIZATION-LAW`, `#AMEND-PROP-054-SLOT-RECORD`. Status: all six become impl/done in this entry (step 6).

**Decisions already made.**
- The check before and after the work: no module `vibedeps::tests_dialect` exists today, so the wrapper exits 1. After the work four tests run and pass.
- `derived.rs`: delete the whole `cfg_attr` attribute with `expect(dead_code, reason = "POLY-DIALECT-SLOT-2 calls lower_slot from the routes and removes this attribute")` that POLY-DIALECT-SLOT-1 put above `mod dialect;` (however rustfmt wrapped its lines) (the routes below call the step, so the expectation would now be unfulfilled and fail `-D warnings`), and add directly after `mod dialect;` the line `pub(in crate::vibedeps) use dialect::lower_slot;` (the routes reach it as `super::lower_slot` from `derived/declared.rs` and `derived/materialise.rs` and as `derived::lower_slot` from `vibedeps.rs`; no route names `SlotLowering` or `LoweredOutput`, so they are not re-exported).
- `source_policy.rs`: new method on `SourcePolicy`, the held read of the mixed and transformed routes:
  ```rust
      /// One file of the source through the held policy observation (PROP-081 #SLOT-LOWERING).
      pub(super) fn read_source_bytes(&self, relative: &str) -> Result<Vec<u8>, WorkspaceError> {
          self.observed
              .read_source_bytes(relative)
              .map_err(|error| refused(&self.root.join(relative), error))?
              .ok_or_else(|| refused(&self.root.join(relative), "dialect input is missing"))
      }
  ```
- Declared route, `declared.rs::prepare`: directly after `let package = …;` add
  ```rust
      let payload: Vec<String> = policy.inventory().map(|(path, _)| path.to_owned()).collect();
      let lowering = super::lower_slot(policy.root(), package, format, &payload, &|path| {
          policy
              .inventory()
              .find(|(captured, _)| *captured == path)
              .map(|(_, observation)| observation.bytes().to_vec())
              .ok_or_else(|| refused(&policy.root().join(path), "dialect input is not part of the captured payload"))
      })?;
  ```
  make the first statement of the inventory loop `if lowering.carried.contains(original) { continue; }`, and directly before `if let Some(snippet) = policy` add
  ```rust
      for output in lowering.outputs {
          if output.path.ends_with(".xml") {
              let address = vibe_spec::canonical_doc_path(&output.path);
              reserve(&mut addresses, &address, &output.path, "native address", policy.root())?;
          }
          reserve(&mut outputs, &output.path, &output.path, "output path", policy.root())?;
          let file = PreparedSlotFile::from_bytes(PathBuf::from(&output.path), output.bytes);
          rows.push(SlotFile {
              path: output.path,
              sha256: file.sha256().to_owned(),
              source: Some(output.source),
              disposition: Some(SlotFileDisposition::Converted),
          });
          incoming.push(file);
      }
  ```
  (the existing ancestor check and sorts then cover these rows; `validate_source_inputs` and `preflight_declared_derivation` call `prepare` and so see the same lowered tree).
- Mixed route, `vibedeps.rs::materialise_observed_report`: `incoming` and `files` become `mut` (`files` typed `Vec<SlotFile>`), and between building `files` and building `record` add
  ```rust
      if let Some(package) = policy.manifest().and_then(|manifest| manifest.package.as_ref()) {
          let payload: Vec<String> = incoming.iter().map(slot_diff::PreparedSlotFile::path_wire).collect();
          let lowering = derived::lower_slot(
              content_src,
              package,
              vibe_core::manifest::SpecFormat::Mixed,
              &payload,
              &|path| policy.read_source_bytes(path),
          )?;
          incoming.retain(|file| !lowering.carried.contains(&file.path_wire()));
          files.retain(|row| !lowering.carried.contains(&row.path));
          for output in lowering.outputs {
              let file = slot_diff::PreparedSlotFile::from_bytes(PathBuf::from(&output.path), output.bytes);
              files.push(SlotFile {
                  path: output.path,
                  sha256: file.sha256().to_string(),
                  source: Some(output.source),
                  disposition: Some(SlotFileDisposition::Converted),
              });
              incoming.push(file);
          }
          slot_diff::sort_prepared_files(&mut incoming);
          files.sort_by(|a, b| a.path.cmp(&b.path));
      }
  ```
- Transformed route, `materialise.rs`: after the sources are sorted, add
  ```rust
      let payload: Vec<String> = sources.iter().map(|(rel, _)| path_to_slash(rel)).collect();
      let lowering = match policy.manifest().and_then(|manifest| manifest.package.as_ref()) {
          Some(package) => Some(super::lower_slot(
              content_src,
              package,
              spec_format,
              &payload,
              &|path| policy.read_source_bytes(path),
          )?),
          None => None,
      };
  ```
  make the first statement of `for (rel, source) in sources` `if lowering.as_ref().is_some_and(|lowering| lowering.carried.contains(&path_to_slash(&rel))) { continue; }`, and after that loop, before the sorts, add
  ```rust
      for output in lowering.map(|lowering| lowering.outputs).unwrap_or_default() {
          if !outputs.insert(output.path.clone()) {
              return Err(WorkspaceError::SpecMaterialization {
                  path: slot.join(&output.path),
                  reason: format!(
                      "more than one source maps to `{}` under {} output",
                      output.path,
                      spec_format.as_str()
                  ),
              });
          }
          let file = PreparedSlotFile::from_bytes(PathBuf::from(&output.path), output.bytes);
          files.push(SlotFile {
              path: output.path,
              sha256: file.sha256().to_string(),
              source: Some(output.source),
              disposition: Some(SlotFileDisposition::Converted),
          });
          incoming.push(file);
      }
  ```
  A `markdown` format reaches `lower_slot` here, which refuses for a package with a dialect row before anything is written.
- `slot_record.rs::validate_mixed_shape`: the row loop accepts a row that carries both fields with `disposition = Some(SlotFileDisposition::Converted)`:
  ```rust
      for (index, file) in record.files.iter().enumerate() {
          let lowered =
              file.source.is_some() && file.disposition == Some(SlotFileDisposition::Converted);
          if !lowered && (file.source.is_some() || file.disposition.is_some()) {
              return invariant(format!(
                  "mixed file[{index}] must omit source and disposition, or carry both with disposition = \"converted\""
              ));
          }
      }
  ```
  A mixed record still refuses `converter_recipe`, `derived_hash` and `overlay_hash`; `source_hash` stays the hash of the source form.
- Gates: gated crate (no `unwrap`/`expect` in production code); file budgets: `declared.rs` 229 (+~30), `materialise.rs` 178 (+~40), `vibedeps.rs` 463 (+~30; also gains `#[cfg(test)] mod tests_dialect;` beside `#[cfg(test)] mod tests_transformed;`), `source_policy.rs` 225 (+8), `slot_record.rs` 547 (+3); `slot_diff.rs` (603) is not touched. Imports: add what each file needs (`PathBuf`, `SlotFileDisposition`) and nothing else. Run `cargo test -p vibe-workspace --lib vibedeps` (the existing slot, transformed and declared tests stay green), `cargo fmt --all`, `cargo clippy -p vibe-workspace --all-targets -- -D warnings`. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Edit `derived.rs` as decided; add `read_source_bytes`; change the three routes and `validate_mixed_shape` as decided; register `tests_dialect`.
2. Create `crates/vibe-workspace/src/vibedeps/tests_dialect.rs` exactly:
   ```rust
   //! A dialect row lowers into the slot on every materialisation route (PROP-081 §6).

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#SLOT-LOWERING");

   use std::fs;
   use std::path::{Path, PathBuf};

   use tempfile::TempDir;
   use vibe_core::manifest::SpecFormat;
   use vibe_core::{ContentHash, Group};
   use vibe_dialect::{SourceFile, SourceTree};

   use super::*;

   const SPEC: &str = "# Session\n\n## Purpose\n\nSessions keep a signed-in user recognised between requests for a limited time.\n\n## Requirements\n\n### Requirement: Idle timeout\n\nThe system SHALL end a session after 15 minutes without activity.\n\n#### Scenario: Active session is kept\n\n- **WHEN** a request arrives within 15 minutes\n- **THEN** the session stays open\n";

   const DIALECT_ROW: &str = "\n[[package.sources]]\ndirectory = 'openspec'\nmedia = 'text/markdown'\ninterpretation = 'dialect'\nrole = 'spec'\nloading = 'scan'\ndialect = 'openspec'\nedition = '2.2'\nmount = 'openspec'\n";

   fn write(root: &Path, rel: &str, body: &[u8]) {
       let path = root.join(rel);
       fs::create_dir_all(path.parent().unwrap()).unwrap();
       fs::write(path, body).unwrap();
   }

   /// A package source with the OpenSpec fixture; `extra` is appended to its manifest.
   fn source(extra: &str) -> TempDir {
       let source = TempDir::new().unwrap();
       write(
           source.path(),
           "vibe.toml",
           format!("[package]\nname = 'session-policy'\ngroup = 'org.acme'\nkind = 'flow'\nversion = '1.0.0'\n{DIALECT_ROW}{extra}").as_bytes(),
       );
       write(source.path(), "openspec/specs/session/spec.md", SPEC.as_bytes());
       source
   }

   fn materialise(workspace: &Path, source: &Path, format: SpecFormat) -> Result<PathBuf, crate::WorkspaceError> {
       let group = Group::parse("org.acme").unwrap();
       let version = semver::Version::parse("1.0.0").unwrap();
       let hash = ContentHash::parse("sha256:1111111111111111111111111111111111111111111111111111111111111111").unwrap();
       materialise_with_spec_format(workspace, &group, "session-policy", &version, source, CopyMode::Copy, format, &hash)?;
       Ok(slot_abs_path(workspace, &group, "session-policy", &version))
   }

   fn derived() -> Vec<vibe_dialect::RenderedFile> {
       let recipe = vibe_dialect::recipe("openspec", "2.2").unwrap();
       let tree = SourceTree {
           files: vec![SourceFile {
               path: "specs/session/spec.md".to_string(),
               bytes: SPEC.as_bytes().to_vec(),
           }],
       };
       vibe_dialect::render_tree(recipe.id(), "openspec", &tree, &recipe.lower(&tree))
   }

   /// (path, source, disposition) of every record row.
   fn rows(slot: &Path) -> Vec<(String, Option<String>, Option<SlotFileDisposition>)> {
       read_slot_record(slot)
           .unwrap()
           .files
           .into_iter()
           .map(|row| (row.path, row.source, row.disposition))
           .collect()
   }

   fn lowered_rows() -> Vec<(String, Option<String>, Option<SlotFileDisposition>)> {
       vec![
           (
               "vibevm/vibespecs/openspec/LOWERED.toml".into(),
               Some("openspec".into()),
               Some(SlotFileDisposition::Converted),
           ),
           (
               "vibevm/vibespecs/openspec/session.xml".into(),
               Some("openspec/specs/session/spec.md".into()),
               Some(SlotFileDisposition::Converted),
           ),
       ]
   }

   fn assert_tree(slot: &Path) {
       let derived = derived();
       assert_eq!(fs::read(slot.join("vibevm/vibespecs/openspec/LOWERED.toml")).unwrap(), derived[0].bytes);
       assert_eq!(fs::read(slot.join("vibevm/vibespecs/openspec/session.xml")).unwrap(), derived[1].bytes);
       assert_eq!(fs::read(slot.join("openspec/specs/session/spec.md")).unwrap(), SPEC.as_bytes());
   }

   #[test]
   fn a_mixed_slot_holds_the_lowered_tree_and_its_rows() {
       let workspace = TempDir::new().unwrap();
       let source = source("");
       let slot = materialise(workspace.path(), source.path(), SpecFormat::Mixed).unwrap();
       assert_tree(&slot);
       // Record rows are sorted by path; `vibe.toml` sorts before `vibevm/…`.
       let mut expected = vec![("openspec/specs/session/spec.md".to_string(), None, None)];
       expected.push(("vibe.toml".to_string(), None, None));
       expected.extend(lowered_rows());
       assert_eq!(rows(&slot), expected);
   }

   #[test]
   fn an_xml_slot_records_the_lowered_tree_as_converted_rows() {
       let workspace = TempDir::new().unwrap();
       let source = source("");
       let slot = materialise(workspace.path(), source.path(), SpecFormat::Xml).unwrap();
       assert_tree(&slot);
       let actual = rows(&slot);
       assert!(actual.contains(&(
           "openspec/specs/session/spec.md".to_string(),
           Some("openspec/specs/session/spec.md".to_string()),
           Some(SlotFileDisposition::Copied)
       )));
       for row in lowered_rows() {
           assert!(actual.contains(&row), "{row:?}");
       }
   }

   #[test]
   fn a_declared_package_lowers_beside_its_native_sources() {
       let workspace = TempDir::new().unwrap();
       let source = source(
           "\n[[package.sources]]\nfile = 'vibevm/vibespecs/common/A.xml'\nmedia = 'application/xml'\ninterpretation = 'vibe-spec'\nrole = 'spec'\nloading = 'scan'\n",
       );
       write(source.path(), "vibevm/vibespecs/common/A.xml", b"<spec xmlns=\"https://vibevm.org/spec/1\"/>\n");
       let slot = materialise(workspace.path(), source.path(), SpecFormat::Mixed).unwrap();
       assert_tree(&slot);
       assert!(slot.join("vibevm/vibespecs/common/A.xml").is_file());
       let actual = rows(&slot);
       for row in lowered_rows() {
           assert!(actual.contains(&row), "{row:?}");
       }
       assert!(actual.contains(&("vibevm/vibespecs/common/A.xml".to_string(), None, None)));
   }

   #[test]
   fn a_carried_mirror_is_never_copied_and_a_markdown_slot_refuses() {
       let workspace = TempDir::new().unwrap();
       let source = source("");
       write(
           source.path(),
           "vibevm/vibespecs/openspec/LOWERED.toml",
           b"schema = 1\nrecipe = \"openspec/2.2#99\"\nconverter_recipe = \"specdoc/4\"\nsource_directory = \"openspec\"\n",
       );
       write(source.path(), "vibevm/vibespecs/openspec/stale.xml", b"<spec/>");
       let slot = materialise(workspace.path(), source.path(), SpecFormat::Mixed).unwrap();
       assert_tree(&slot);
       assert!(!slot.join("vibevm/vibespecs/openspec/stale.xml").exists());
       let other = TempDir::new().unwrap();
       let error = materialise(other.path(), source.path(), SpecFormat::Markdown)
           .unwrap_err()
           .to_string();
       assert!(error.contains("unsupported-target-format: the package `org.acme/session-policy` declares a dialect source"), "{error}");
       assert!(!other.path().join(vibe_core::layout::current_vibedeps_root()).join("org.acme.session-policy").exists());
   }
   ```
3. Run the check (4 passed), then `cargo test -p vibe-workspace --lib vibedeps`, `cargo fmt --all`, `cargo clippy -p vibe-workspace --all-targets -- -D warnings`.
4. In `vibevm/vibespecs/common/PROP-072-boot-observability.xml` replace `Directory defaults require an honestly scoped payload inventory, not a fabricated global completeness claim or permanent refusal inherited without review.</SOURCE-DECLARED-MATERIALIZATION-LAW>` (once) with:
   ```
   Directory defaults require an honestly scoped payload inventory, not a fabricated global completeness claim or permanent refusal inherited without review. A dialect row selects no file, so every file is copied as it would be without that row; the lowered tree derived from its declared directory is a further set of converted outputs inside the mount directory, and its addresses come from the lowered document paths (PROP-081#SLOT-LOWERING).</SOURCE-DECLARED-MATERIALIZATION-LAW>
   ```
5. In `vibevm/vibespecs/common/PROP-054-lifecycle-and-extensions.xml` replace ``Evidence: `6d606ef2` and `1cf4f189`.</SLOT-RECORD>`` (once) with:
   ```
   Evidence: `6d606ef2` and `1cf4f189`. A slot of a package that declares a dialect source also records its lowered tree: each lowered document and its `LOWERED.toml` is a row with `disposition = "converted"` and a `source`, in a mixed record as in a transformed one, while every other row of a mixed record still omits both fields (PROP-081#SLOT-RECORD-ROWS).</SLOT-RECORD>
   ```
   (The fact stays `impl/done`.)
6. In `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml` change `status="spec/done"` to `status="impl/done"` in these six opening tags (each once): `<SLOT-LOWERING fact="true" status="spec/done">`, `<SLOT-RECORD-ROWS fact="true" status="spec/done">`, `<CARRIED-MIRROR-UNTRUSTED fact="true" status="spec/done">`, `<MARKDOWN-TARGET-REFUSES fact="true" status="spec/done">`, `<AMEND-PROP-072-SOURCE-DECLARED-MATERIALIZATION-LAW fact="true" status="spec/done">`, `<AMEND-PROP-054-SLOT-RECORD fact="true" status="spec/done">`. Change no other byte. Commit the Write list together.

**Not in this entry.** Reading the lowered rows of a declared slot back (POLY-DIALECT-SCAN-3, -4); slot currency (POLY-DIALECT-SLOT-3, -4); in-place slots; storing lowering diagnostics; any change to `slot_diff.rs`.

Entries that write `crates/vibe-workspace/src/vibedeps.rs`, `crates/vibe-workspace/src/vibedeps/derived.rs`, `crates/vibe-workspace/src/vibedeps/derived/declared.rs`, `crates/vibe-workspace/src/vibedeps/slot_record.rs` or the PROP files above run one after another.
