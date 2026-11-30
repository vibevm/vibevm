# POLY-DIALECT-SCAN-4

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe_workspace::vibedeps::prepare_declared_query_read` of a declared slot that holds a lowered tree (mixed or xml) returns a binding whose row for each lowered document has both paths equal to its slot path, interpretation `vibe-spec`, media `application/xml` and the native address `<mount>/<document path>`, and whose row for `LOWERED.toml` has no interpretation, media `application/toml` and no native address; any other record row inside a mount directory is refused with ``invalid source/output disposition for `{source}` `` (its path when it has no source), and so is a row of a mixed record outside the mount directories that carries a `source`.

**Write.** `crates/vibe-workspace/src/vibedeps/declared_read.rs`, `crates/vibe-workspace/src/vibedeps/declared_read/lowered_tests.rs` (new), `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml`, `vibevm/vibespecs/common/PROP-072-boot-observability.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-workspace --lib vibedeps::declared_read::lowered_tests`

**Depends on.** POLY-DIALECT-SCAN-3, POLY-DIALECT-SLOT-2, POLY-DIALECT-SCAN-2 (the status edit of SOURCE-SCAN-DIALECT-BRANCH needs the host branch of SCAN-2 too)

**Read first.**
- `crates/vibe-workspace/src/vibedeps/declared_read.rs`: `prepare` (the loop `for output in &record.files`: the source path, `package.select_source(source)`, the `materialized_format != SpecFormat::Mixed` disposition match with the message ``invalid source/output disposition for `{source}` ``, the byte read and SHA-256 check, the optional `project_declared_native`, `rows.push(PreparedOutputRow { … })`), `prepare_declared_query_read`.
- `crates/vibe-workspace/src/vibedeps/declared_read/tests.rs`: its `Fixture` (577 lines; not edited).
- `crates/vibe-workspace/src/vibedeps/slot_record.rs`: `SlotFile`, `read_slot_record`, `write_slot_record` (paths must be strictly sorted), `validate_mixed_shape` as POLY-DIALECT-SLOT-2 left it (a mixed row may carry `source` with `disposition = "converted"` anywhere).
- `crates/vibe-spec/src/resolver/declared/validate.rs`: `lowered_row` (POLY-DIALECT-SCAN-3), the values this entry must produce.
- `crates/vibe-spec/src/resolver/declared.rs`: `PreparedInstalledSource::outputs`, `InstalledSourceExpectation`.
- `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml`: SLOT-LOWERED-READ, SOURCE-SCAN-DIALECT-BRANCH, AMEND-PROP-072-SOURCE-QUERY-READ-LAW.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-081#SLOT-LOWERED-READ`, `spec://org.vibevm.core/vibevm/common/PROP-081#SOURCE-SCAN-DIALECT-BRANCH`, `spec://org.vibevm.core/vibevm/common/PROP-081#AMEND-PROP-072-SOURCE-QUERY-READ-LAW`. Status: all three become impl/done in this entry (step 4): the host branch (POLY-DIALECT-SCAN-2), the legacy walk of a slot (unchanged: it reads the lowered documents below the specs root like any XML document) and now the installed route all read dialect rows as the PROP states.

**Decisions already made.**
- The check before and after the work: no module `vibedeps::declared_read::lowered_tests` exists today, so the wrapper exits 1. After the work three tests run and pass. Without the code change `prepare` hands the validator raw rows inside the mount directory, which the validator of POLY-DIALECT-SCAN-3 refuses with another message, and it accepts a mixed row with a `source`.
- In `prepare`, after `let package = observed_package…;` add `let node_rows = package.sources.as_deref().unwrap_or(&[]);` and `let tree_manifests: Vec<String> = node_rows.iter().filter_map(|row| row.dialect()).map(|source| format!("{}/LOWERED.toml", vibe_core::manifest::mount_directory(&source.mount))).collect();`. The first statements inside `for output in &record.files` become:
  ```rust
          if vibe_core::manifest::in_mount_directory(node_rows, &output.path) {
              let manifest = tree_manifests.contains(&output.path);
              if output.disposition != Some(SlotFileDisposition::Converted)
                  || output.source.is_none()
                  || !(manifest || output.path.ends_with(".xml"))
              {
                  return Err(fail(format!(
                      "invalid source/output disposition for `{}`",
                      output.source.as_deref().unwrap_or(&output.path)
                  )));
              }
              let bytes = project
                  .read_source_bytes_in(slot, &output.path)
                  .map_err(|e| fail(e.to_string()))?
                  .ok_or_else(|| fail(format!("recorded output `{}` is absent", output.path)))?;
              if sha256_bytes(&bytes) != output.sha256 {
                  return Err(fail(format!("recorded output digest changed for `{}`", output.path)));
              }
              let (interpretation, media, native_address) = if manifest {
                  (None, "application/toml", None)
              } else {
                  if parse_native {
                      vibe_spec::project_declared_native(&bytes, "application/xml", SourceInterpretation::VibeSpec)
                          .map_err(&fail)?;
                  }
                  (
                      Some(SourceInterpretation::VibeSpec),
                      "application/xml",
                      Some(vibe_spec::canonical_doc_path(&output.path)),
                  )
              };
              rows.push(PreparedOutputRow {
                  source_path: output.path.clone(),
                  output_path: output.path.clone(),
                  interpretation,
                  media: media.into(),
                  sha256: output.sha256.clone(),
                  native_address,
              });
              continue;
          }
          if materialized_format == SpecFormat::Mixed && output.source.is_some() {
              return Err(fail(format!(
                  "invalid source/output disposition for `{}`",
                  output.path
              )));
          }
  ```
  The rest of the loop is unchanged. A lowered document's address comes from its slot path, never from the dialect file. The `LOWERED.toml` record row carries the row's directory as its `source` (POLY-DIALECT-SLOT-1), so it passes the `source` test.
- `declared_read.rs` gains `#[cfg(test)] mod lowered_tests;` beside `#[cfg(test)] mod tests;` (319 lines, +~50).
- Gates: gated crate (no `unwrap`/`expect` in production code). Run `cargo test -p vibe-workspace --lib vibedeps`, `cargo fmt --all`, `cargo clippy -p vibe-workspace --all-targets -- -D warnings`. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Change `prepare` as decided; register `lowered_tests`.
2. Create `crates/vibe-workspace/src/vibedeps/declared_read/lowered_tests.rs` exactly:
   ```rust
   //! A declared slot's lowered rows (PROP-081 #SLOT-LOWERED-READ).

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#SLOT-LOWERED-READ");

   use std::fs;
   use std::path::{Path, PathBuf};

   use vibe_core::manifest::{SourceInterpretation, SpecFormat};
   use vibe_core::{ContentHash, Group, PackageKind};
   use vibe_safefs::Project;
   use vibe_spec::{InstalledSourceExpectation, PreparedInstalledSource, PreparedOutputRow};

   use crate::WorkspaceError;
   use crate::vibedeps::{
       CopyMode, SlotFile, SlotFileDisposition, materialise_with_spec_format,
       prepare_declared_query_read, read_slot_record, sha256_bytes, slot_rel_path,
       write_slot_record,
   };

   const SPEC: &str = "# Session\n\n## Purpose\n\nSessions keep a signed-in user recognised between requests for a limited time.\n\n## Requirements\n\n### Requirement: Idle timeout\n\nThe system SHALL end a session after 15 minutes without activity.\n\n#### Scenario: Active session is kept\n\n- **WHEN** a request arrives within 15 minutes\n- **THEN** the session stays open\n";

   const MANIFEST: &str = "[package]\nname = 'session-policy'\ngroup = 'org.acme'\nkind = 'flow'\nversion = '1.0.0'\n\n[[package.sources]]\ndirectory = 'openspec'\nmedia = 'text/markdown'\ninterpretation = 'dialect'\nrole = 'spec'\nloading = 'scan'\ndialect = 'openspec'\nedition = '2.2'\nmount = 'openspec'\n\n[[package.sources]]\nfile = 'vibevm/vibespecs/common/A.xml'\nmedia = 'application/xml'\ninterpretation = 'vibe-spec'\nrole = 'spec'\nloading = 'scan'\n";

   const NATIVE: &str = "vibevm/vibespecs/common/A.xml";

   fn write(root: &Path, rel: &str, body: &[u8]) {
       let path = root.join(rel);
       fs::create_dir_all(path.parent().unwrap()).unwrap();
       fs::write(path, body).unwrap();
   }

   /// A materialised slot of the fixture package and the expectation of its query read.
   struct Slot {
       workspace: tempfile::TempDir,
       relative: String,
       expected: InstalledSourceExpectation,
   }

   impl Slot {
       fn new(format: SpecFormat) -> Self {
           let workspace = tempfile::tempdir().unwrap();
           let source = tempfile::tempdir().unwrap();
           write(source.path(), "vibe.toml", MANIFEST.as_bytes());
           write(source.path(), "openspec/specs/session/spec.md", SPEC.as_bytes());
           write(source.path(), NATIVE, b"<spec xmlns=\"https://vibevm.org/spec/1\"/>\n");
           let group = Group::parse("org.acme").unwrap();
           let version: semver::Version = "1.0.0".parse().unwrap();
           let hash = ContentHash::parse(&format!("sha256:{}", "a".repeat(64))).unwrap();
           materialise_with_spec_format(
               workspace.path(),
               &group,
               "session-policy",
               &version,
               source.path(),
               CopyMode::Copy,
               format,
               &hash,
           )
           .unwrap();
           let relative = slot_rel_path(&group, "session-policy", &version);
           let expected = InstalledSourceExpectation {
               kind: PackageKind::Flow,
               group,
               name: "session-policy".into(),
               version: "1.0.0".into(),
               source_hash: hash,
               materialized_format: format,
           };
           Slot { workspace, relative, expected }
       }

       fn root(&self) -> PathBuf {
           self.workspace.path().join(&self.relative)
       }

       fn read(&self) -> Result<Option<PreparedInstalledSource>, WorkspaceError> {
           let project = Project::open(self.workspace.path()).unwrap();
           let held = project
               .dir(&self.relative.split('/').collect::<Vec<_>>(), false)
               .unwrap();
           prepare_declared_query_read(&project, &held, &self.relative, &self.expected)
       }

       fn rows(&self) -> Vec<PreparedOutputRow> {
           self.read().unwrap().unwrap().outputs().to_vec()
       }

       /// Rewrite the slot record after `change`, keeping its rows sorted.
       fn edit_record(&self, change: impl FnOnce(&mut Vec<SlotFile>)) {
           let mut record = read_slot_record(&self.root()).unwrap();
           change(&mut record.files);
           record.files.sort_by(|a, b| a.path.cmp(&b.path));
           write_slot_record(&self.root(), &record).unwrap();
       }
   }

   fn assert_lowered(rows: &[PreparedOutputRow]) {
       let document = rows
           .iter()
           .find(|row| row.output_path == "vibevm/vibespecs/openspec/session.xml")
           .unwrap();
       assert_eq!(document.source_path, document.output_path);
       assert_eq!(document.interpretation, Some(SourceInterpretation::VibeSpec));
       assert_eq!(document.media, "application/xml");
       assert_eq!(document.native_address.as_deref(), Some("openspec/session"));
       let tree = rows
           .iter()
           .find(|row| row.output_path == "vibevm/vibespecs/openspec/LOWERED.toml")
           .unwrap();
       assert_eq!(tree.source_path, tree.output_path);
       assert_eq!(tree.interpretation, None);
       assert_eq!(tree.media, "application/toml");
       assert_eq!(tree.native_address, None);
       let dialect_file = rows
           .iter()
           .find(|row| row.source_path == "openspec/specs/session/spec.md")
           .unwrap();
       assert_eq!(dialect_file.interpretation, None);
       assert_eq!(dialect_file.native_address, None);
   }

   #[test]
   fn a_mixed_declared_slot_binds_its_lowered_rows() {
       assert_lowered(&Slot::new(SpecFormat::Mixed).rows());
   }

   #[test]
   fn an_xml_declared_slot_binds_its_lowered_rows() {
       assert_lowered(&Slot::new(SpecFormat::Xml).rows());
   }

   #[test]
   fn other_rows_inside_a_mount_directory_and_mixed_rows_with_a_source_are_refused() {
       let carried = "vibevm/vibespecs/openspec/notes.md";
       let slot = Slot::new(SpecFormat::Mixed);
       write(&slot.root(), carried, b"carried\n");
       slot.edit_record(|files| {
           files.push(SlotFile {
               path: carried.into(),
               sha256: sha256_bytes(b"carried\n"),
               source: None,
               disposition: None,
           })
       });
       let error = slot.read().unwrap_err().to_string();
       assert!(
           error.contains(&format!("invalid source/output disposition for `{carried}`")),
           "{error}"
       );

       let slot = Slot::new(SpecFormat::Mixed);
       slot.edit_record(|files| {
           for file in files.iter_mut().filter(|file| file.path == NATIVE) {
               file.source = Some(NATIVE.into());
               file.disposition = Some(SlotFileDisposition::Converted);
           }
       });
       let error = slot.read().unwrap_err().to_string();
       assert!(
           error.contains(&format!("invalid source/output disposition for `{NATIVE}`")),
           "{error}"
       );
   }
   ```
   (`PreparedInstalledSource::outputs()` returns `&[PreparedOutputRow]`; `PreparedOutputRow` derives `Clone` and `PreparedInstalledSource` derives `Debug`. `vibe-workspace` depends on `semver`, `vibe-safefs` and `vibe-spec`, and has `tempfile` as a dev-dependency. `prepare` walks no directory: it reads the record rows and the bytes each row names, so the file written into the mount directory of the first slot reaches `prepare` only through the record row the test adds.)
3. Run the check (3 passed), then `cargo test -p vibe-workspace --lib vibedeps`, `cargo fmt --all`, `cargo clippy -p vibe-workspace --all-targets -- -D warnings`.
4. Spec edits. In `vibevm/vibespecs/common/PROP-072-boot-observability.xml` replace `Host source declarations and other consumer integrations are separate obligations of the same A4 task, not satisfied by this package-query join.</SOURCE-QUERY-READ-LAW>` (once) with:
   ```
   Host source declarations and other consumer integrations are separate obligations of the same A4 task, not satisfied by this package-query join. For a lowered document of a dialect row, the path of the lowered document in the slot, not the path of the dialect file, determines the address (PROP-081#SLOT-LOWERED-READ).</SOURCE-QUERY-READ-LAW>
   ```
   In `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml` change `status="spec/done"` to `status="impl/done"` in `<SLOT-LOWERED-READ fact="true" status="spec/done">`, `<SOURCE-SCAN-DIALECT-BRANCH fact="true" status="spec/done">` and `<AMEND-PROP-072-SOURCE-QUERY-READ-LAW fact="true" status="spec/done">` (each once). Change no other byte. Commit the Write list together.

**Not in this entry.** Unit origins from the slot's `LOWERED.toml` (POLY-DIALECT-SCAN-5); any change to `observe_installed_source` (it already reads every row with an interpretation by its source path); the legacy suffix walk of a slot.

Entries that write `crates/vibe-workspace/src/vibedeps/declared_read.rs` or the PROP files above run one after another.
