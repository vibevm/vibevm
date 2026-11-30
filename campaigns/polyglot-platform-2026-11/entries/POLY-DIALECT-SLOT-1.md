# POLY-DIALECT-SLOT-1

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** The materialiser's dialect step `lower_slot` takes the payload paths of one materialisation route and a reader of their bytes, and returns, for every dialect row of the package in manifest order, the files `render_tree` gives for the row's source tree at `<mount directory>/<path>` with the `source` of their record rows, plus the set of carried paths inside mount directories; it refuses an edition no recipe reads (`unsupported-edition`), a `markdown` slot (`unsupported-target-format`), a carried mount directory without `LOWERED.toml`, and a current carried mirror that differs from the derived tree (`carried-mirror-mismatch`, naming the first differing path).

**Write.** `crates/vibe-workspace/Cargo.toml`, `Cargo.lock`, `crates/vibe-workspace/src/vibedeps/derived/dialect.rs` (new), `crates/vibe-workspace/src/vibedeps/derived/dialect_tests.rs` (new), `crates/vibe-workspace/src/vibedeps/derived.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-workspace --lib vibedeps::derived::dialect_tests`

**Depends on.** POLY-DIALECT-TREE-1, POLY-DIALECT-ROW-2, POLY-OPENSPEC-BASELINE (the tests lower a real OpenSpec file with `vibe_dialect::recipe("openspec", "2.2")`)

**Read first.**
- `crates/vibe-workspace/src/vibedeps/derived.rs`: the module lines `mod materialise;` and `mod declared;`, `CONVERTER_RECIPE`, `is_generated_boot_artifact`.
- `crates/vibe-workspace/src/vibedeps/derived/materialise.rs`: `materialise_with_spec_format_report` and its three routes (the declared route `super::declared::prepare`, the mixed route `materialise_observed_report`, the transformed walk); this entry only adds the step, POLY-DIALECT-SLOT-2 calls it from the routes.
- `crates/vibe-workspace/src/errors.rs`: `WorkspaceError::SpecMaterialization { path, reason }`.
- `crates/vibe-core/src/manifest/source_descriptor/mod.rs` and `mount.rs`: `SourceDescriptor::dialect`, `DialectSource`, `in_mount_directory`, `mount_directory`.
- `crates/vibe-dialect/src/lib.rs`: `recipe`, `area`, `in_area`, `source_tree`, `render_tree`, `LOWERED_MANIFEST_FILE`, `LoweredManifest`, `SourceFile`.
- `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml`: SLOT-LOWERING, SLOT-RECORD-ROWS, CARRIED-MIRROR-UNTRUSTED, UNSUPPORTED-EDITION-REFUSES, MARKDOWN-TARGET-REFUSES, DIALECT-SOURCE-TREE, REFUSALS-CITE-THIS-DOCUMENT.

**Spec.** In part `spec://org.vibevm.core/vibevm/common/PROP-081#SLOT-LOWERING`, `#CARRIED-MIRROR-UNTRUSTED`, `#MARKDOWN-TARGET-REFUSES`, `#UNSUPPORTED-EDITION-REFUSES` (the step; the routes call it in POLY-DIALECT-SLOT-2, which edits the PROP).

**Decisions already made.**
- The check before and after the work: no module `vibedeps::derived::dialect_tests` exists today, so the wrapper exits 1. After the work three tests run and pass.
- `crates/vibe-workspace/Cargo.toml`: add `vibe-dialect.workspace = true` under `[dependencies]` with the comment line `# Dialect editions lowered into slots (PROP-081 #SLOT-LOWERING).` above it; `Cargo.lock` follows; commit it.
- `derived.rs` gains, next to `mod declared;` (538 lines, +6), exactly:
  ```rust
  #[cfg_attr(
      not(test),
      expect(dead_code, reason = "POLY-DIALECT-SLOT-2 calls lower_slot from the routes and removes this attribute")
  )]
  mod dialect;
  #[cfg(test)]
  mod dialect_tests;
  ```
  Until POLY-DIALECT-SLOT-2 wires the routes, only the tests call `lower_slot`, so the library build would warn `dead_code` and `cargo clippy --all-targets -- -D warnings` would fail; the `expect` (the house form, as in `install/bootgen/replay_publish.rs`) silences exactly that and becomes an error once the step is called, which forces its removal. No `use dialect::…` line is added here: POLY-DIALECT-SLOT-2 adds the re-export its routes need.
- `crates/vibe-workspace/src/vibedeps/derived/dialect.rs`, exactly:
  ````rust
  //! Slot lowering (PROP-081 #SLOT-LOWERING): the lowered trees a consumer derives
  //! for the dialect rows of a dependency, and the carried mirror it never trusts.

  specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#SLOT-LOWERING");

  use std::collections::{BTreeMap, BTreeSet};
  use std::path::Path;

  use specmark::spec;
  use vibe_core::manifest::{PackageMeta, SpecFormat, in_mount_directory, mount_directory};
  use vibe_dialect::{LOWERED_MANIFEST_FILE, LoweredManifest, SourceFile};

  use crate::WorkspaceError;

  /// One rendered file of a lowered tree in a slot.
  pub(in crate::vibedeps) struct LoweredOutput {
      /// The slot path, `<mount directory>/<path>`.
      pub(in crate::vibedeps) path: String,
      pub(in crate::vibedeps) bytes: Vec<u8>,
      /// The `source` of its record row (PROP-081 #SLOT-RECORD-ROWS).
      pub(in crate::vibedeps) source: String,
  }

  /// What the dialect rows of a package change in one materialisation route.
  pub(in crate::vibedeps) struct SlotLowering {
      /// Payload paths inside a mount directory: the carried mirror, never copied.
      pub(in crate::vibedeps) carried: BTreeSet<String>,
      /// The rendered files of every dialect row, row by row in manifest order.
      pub(in crate::vibedeps) outputs: Vec<LoweredOutput>,
  }

  fn refused(root: &Path, reason: String) -> WorkspaceError {
      WorkspaceError::SpecMaterialization {
          path: root.to_path_buf(),
          reason,
      }
  }

  fn inside(path: &str, directory: &str) -> bool {
      path.strip_prefix(directory)
          .is_some_and(|rest| rest.starts_with('/'))
  }

  /// Lower every dialect row of `package` for one route. `payload` holds the
  /// node paths the route would copy without the dialect rows; `read` gives the
  /// bytes of one of them through the route's held source observation.
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#SLOT-LOWERING")]
  pub(in crate::vibedeps) fn lower_slot(
      root: &Path,
      package: &PackageMeta,
      spec_format: SpecFormat,
      payload: &[String],
      read: &dyn Fn(&str) -> Result<Vec<u8>, WorkspaceError>,
  ) -> Result<SlotLowering, WorkspaceError> {
      let node_rows = package.sources.as_deref().unwrap_or(&[]);
      let mut lowering = SlotLowering {
          carried: BTreeSet::new(),
          outputs: Vec::new(),
      };
      let rows: Vec<_> = node_rows
          .iter()
          .filter_map(|row| row.dialect().map(|source| (row, source)))
          .collect();
      if rows.is_empty() {
          return Ok(lowering);
      }
      if spec_format == SpecFormat::Markdown {
          return Err(refused(
              root,
              format!(
                  "unsupported-target-format: the package `{}/{}` declares a dialect source, and a slot with spec_format = \"markdown\" cannot hold a lowered tree; use \"mixed\" or \"xml\"; violates REQ spec://org.vibevm.core/vibevm/common/PROP-081#MARKDOWN-TARGET-REFUSES",
                  package.group, package.name
              ),
          ));
      }
      lowering.carried = payload
          .iter()
          .filter(|path| in_mount_directory(node_rows, path))
          .cloned()
          .collect();
      for (row, source) in rows {
          let directory = row.selector().path();
          let (Some(recipe), Some(area)) = (
              vibe_dialect::recipe(&source.dialect, &source.edition),
              vibe_dialect::area(&source.dialect, &source.edition),
          ) else {
              return Err(refused(
                  root,
                  format!(
                      "unsupported-edition: the source row for `{directory}` names the dialect edition `{}/{}`, which this vibe does not read; `vibe dialect list` shows the editions it reads; violates REQ spec://org.vibevm.core/vibevm/common/PROP-081#UNSUPPORTED-EDITION-REFUSES",
                      source.dialect, source.edition
                  ),
              ));
          };
          let mount = mount_directory(&source.mount);
          let manifest_path = format!("{mount}/{LOWERED_MANIFEST_FILE}");
          let carried: BTreeSet<&str> = lowering
              .carried
              .iter()
              .map(String::as_str)
              .filter(|path| inside(path, &mount))
              .collect();
          if !carried.is_empty() && !carried.contains(manifest_path.as_str()) {
              return Err(refused(
                  root,
                  format!(
                      "the directory `{mount}` exists but holds no LOWERED.toml; vibe writes a lowered tree only into a directory it generated; violates REQ spec://org.vibevm.core/vibevm/common/PROP-081#CARRIED-MIRROR-UNTRUSTED"
                  ),
              ));
          }
          let mut files = Vec::new();
          for path in payload {
              let relative = if directory == "." {
                  Some(path.as_str())
              } else {
                  path.strip_prefix(directory)
                      .and_then(|rest| rest.strip_prefix('/'))
              };
              if relative.is_some_and(|relative| vibe_dialect::in_area(area, relative))
                  && !in_mount_directory(node_rows, path)
              {
                  files.push(SourceFile {
                      path: path.clone(),
                      bytes: read(path)?,
                  });
              }
          }
          let tree = vibe_dialect::source_tree(directory, area, node_rows, files);
          let lowered = recipe.lower(&tree);
          let rendered = vibe_dialect::render_tree(recipe.id(), directory, &tree, &lowered);
          let derived: BTreeMap<String, &[u8]> = rendered
              .iter()
              .map(|file| (format!("{mount}/{}", file.path), file.bytes.as_slice()))
              .collect();
          if carried.contains(manifest_path.as_str()) {
              let bytes = read(&manifest_path)?;
              let parsed = std::str::from_utf8(&bytes)
                  .ok()
                  .and_then(|text| LoweredManifest::parse(text).ok());
              if let Some(parsed) = parsed.filter(|parsed| {
                  parsed.recipe == recipe.id().to_string()
                      && parsed.converter_recipe == vibe_specdoc::CONVERTER_RECIPE
              }) {
                  let paths: BTreeSet<&str> = carried
                      .iter()
                      .copied()
                      .chain(derived.keys().map(String::as_str))
                      .collect();
                  for path in paths {
                      let carried_bytes = if carried.contains(path) {
                          Some(read(path)?)
                      } else {
                          None
                      };
                      if carried_bytes.as_deref() != derived.get(path).copied() {
                          return Err(refused(
                              root,
                              format!(
                                  "carried-mirror-mismatch: the package carries a lowered tree `{mount}` from the recipe `{}` that differs from the tree this vibe derives, first at `{path}`; publish the package with a current mirror or without one; violates REQ spec://org.vibevm.core/vibevm/common/PROP-081#CARRIED-MIRROR-UNTRUSTED",
                                  parsed.recipe
                              ),
                          ));
                      }
                  }
              }
          }
          let node_path = |file: &str| {
              if directory == "." {
                  file.to_string()
              } else {
                  format!("{directory}/{file}")
              }
          };
          for file in rendered {
              let source = if file.path == LOWERED_MANIFEST_FILE {
                  if directory == "." {
                      "vibe.toml".to_string()
                  } else {
                      directory.to_string()
                  }
              } else {
                  let document = file.path.strip_suffix(".xml").unwrap_or(&file.path);
                  lowered
                      .documents
                      .iter()
                      .find(|lowered_document| lowered_document.path == document)
                      .map_or_else(|| directory.to_string(), |found| node_path(&found.source))
              };
              lowering.outputs.push(LoweredOutput {
                  path: format!("{mount}/{}", file.path),
                  bytes: file.bytes,
                  source,
              });
          }
      }
      Ok(lowering)
  }
  ````
  Diagnostics of the lowering never refuse and are not stored. The checks run in the order above: no dialect row (nothing to do, in every format), the markdown target, then per row the recipe, the authored mount directory, the tree, the carried comparison, the outputs. Each refusal reason starts with its code (when PROP-081 gives one) and the exact PROP message, and ends with the `violates REQ spec://…` citation of the fact it enforces.
- Gates: `vibe-workspace` is gated: no `unwrap`/`expect` in production code (`unwrap_or`, `map_or_else` and `?` only); the file starts with `specmark::scope!`; `lower_slot` has its edge. File budget: `dialect.rs` near 200 lines (POLY-DIALECT-SLOT-3 adds `lowered_trees_are_current` to it), `derived.rs` 538 + 6. Run `cargo test -p vibe-workspace --lib vibedeps`, `cargo fmt --all`, `cargo clippy -p vibe-workspace --all-targets -- -D warnings`. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Add the dependency, create `derived/dialect.rs`, add the module lines to `derived.rs`.
2. Create `crates/vibe-workspace/src/vibedeps/derived/dialect_tests.rs` exactly (the constant `SPEC` is the OpenSpec fixture of this milestone; every entry that uses it writes these same bytes):
   ```rust
   //! The dialect step of slot materialisation (PROP-081 #SLOT-LOWERING, #CARRIED-MIRROR-UNTRUSTED).

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#SLOT-LOWERING");

   use std::collections::BTreeMap;
   use std::path::Path;

   use vibe_core::manifest::{Manifest, PackageMeta, SpecFormat};
   use vibe_dialect::{SourceFile, SourceTree};

   use super::dialect::{SlotLowering, lower_slot};
   use super::*;

   const SPEC: &str = "# Session\n\n## Purpose\n\nSessions keep a signed-in user recognised between requests for a limited time.\n\n## Requirements\n\n### Requirement: Idle timeout\n\nThe system SHALL end a session after 15 minutes without activity.\n\n#### Scenario: Active session is kept\n\n- **WHEN** a request arrives within 15 minutes\n- **THEN** the session stays open\n";

   fn package(directory: &str, edition: &str) -> PackageMeta {
       Manifest::parse_str(&format!(
           "[package]\nname = 'session-policy'\ngroup = 'org.acme'\nkind = 'flow'\nversion = '1.0.0'\n\n[[package.sources]]\ndirectory = '{directory}'\nmedia = 'text/markdown'\ninterpretation = 'dialect'\nrole = 'spec'\nloading = 'scan'\ndialect = 'openspec'\nedition = '{edition}'\nmount = 'openspec'\n"
       ))
       .unwrap()
       .package
       .unwrap()
   }

   /// The files `render_tree` gives for `SPEC` read from `specs/session/spec.md` of `directory`.
   fn derived(directory: &str) -> Vec<vibe_dialect::RenderedFile> {
       let recipe = vibe_dialect::recipe("openspec", "2.2").unwrap();
       let tree = SourceTree {
           files: vec![SourceFile {
               path: "specs/session/spec.md".to_string(),
               bytes: SPEC.as_bytes().to_vec(),
           }],
       };
       vibe_dialect::render_tree(recipe.id(), directory, &tree, &recipe.lower(&tree))
   }

   fn lower(
       package: &PackageMeta,
       format: SpecFormat,
       files: &BTreeMap<String, Vec<u8>>,
   ) -> Result<SlotLowering, crate::WorkspaceError> {
       let payload: Vec<String> = files.keys().cloned().collect();
       let read = |path: &str| {
           files.get(path).cloned().ok_or_else(|| crate::WorkspaceError::SpecMaterialization {
               path: path.into(),
               reason: "absent".to_string(),
           })
       };
       lower_slot(Path::new("/source"), package, format, &payload, &read)
   }

   fn payload(entries: &[(&str, &[u8])]) -> BTreeMap<String, Vec<u8>> {
       entries
           .iter()
           .map(|(path, bytes)| (path.to_string(), bytes.to_vec()))
           .collect()
   }

   #[test]
   fn lower_slot_renders_the_tree_of_each_dialect_row() {
       let files = payload(&[
           ("vibe.toml", b"manifest"),
           ("README.md", b"# Readme\n"),
           ("openspec/specs/session/spec.md", SPEC.as_bytes()),
       ]);
       let lowering = lower(&package("openspec", "2.2"), SpecFormat::Mixed, &files).unwrap();
       assert!(lowering.carried.is_empty());
       let rows: Vec<(&str, &str)> = lowering
           .outputs
           .iter()
           .map(|output| (output.path.as_str(), output.source.as_str()))
           .collect();
       assert_eq!(
           rows,
           [
               ("vibevm/vibespecs/openspec/LOWERED.toml", "openspec"),
               ("vibevm/vibespecs/openspec/session.xml", "openspec/specs/session/spec.md"),
           ]
       );
       let expected = derived("openspec");
       assert_eq!(lowering.outputs[0].bytes, expected[0].bytes);
       assert_eq!(lowering.outputs[1].bytes, expected[1].bytes);
       let xml = String::from_utf8(lowering.outputs[1].bytes.clone()).unwrap();
       assert!(xml.contains("key=\"Idle timeout\""), "{xml}");
       let root = payload(&[("vibe.toml", b"manifest"), ("specs/session/spec.md", SPEC.as_bytes())]);
       let at_root = lower(&package(".", "2.2"), SpecFormat::Xml, &root).unwrap();
       let sources: Vec<&str> = at_root.outputs.iter().map(|output| output.source.as_str()).collect();
       assert_eq!(sources, ["vibe.toml", "specs/session/spec.md"]);
   }

   #[test]
   fn a_carried_mirror_is_never_copied_and_a_current_one_must_match() {
       let derived = derived("openspec");
       let mut files = payload(&[
           ("vibe.toml", b"manifest"),
           ("openspec/specs/session/spec.md", SPEC.as_bytes()),
           ("vibevm/vibespecs/openspec/LOWERED.toml", &derived[0].bytes),
           ("vibevm/vibespecs/openspec/session.xml", &derived[1].bytes),
       ]);
       let lowering = lower(&package("openspec", "2.2"), SpecFormat::Mixed, &files).unwrap();
       assert_eq!(
           lowering.carried.iter().map(String::as_str).collect::<Vec<_>>(),
           ["vibevm/vibespecs/openspec/LOWERED.toml", "vibevm/vibespecs/openspec/session.xml"]
       );
       files.insert("vibevm/vibespecs/openspec/session.xml".to_string(), b"<spec/>".to_vec());
       let error = lower(&package("openspec", "2.2"), SpecFormat::Mixed, &files)
           .err()
           .unwrap()
           .to_string();
       assert!(
           error.contains("carried-mirror-mismatch: the package carries a lowered tree `vibevm/vibespecs/openspec` from the recipe `openspec/2.2#1` that differs from the tree this vibe derives, first at `vibevm/vibespecs/openspec/session.xml`; publish the package with a current mirror or without one"),
           "{error}"
       );
       let other = String::from_utf8(derived[0].bytes.clone())
           .unwrap()
           .replace("openspec/2.2#1", "openspec/2.2#99");
       files.insert("vibevm/vibespecs/openspec/LOWERED.toml".to_string(), other.into_bytes());
       assert!(lower(&package("openspec", "2.2"), SpecFormat::Mixed, &files).is_ok());
       files.remove("vibevm/vibespecs/openspec/LOWERED.toml");
       let error = lower(&package("openspec", "2.2"), SpecFormat::Mixed, &files)
           .err()
           .unwrap()
           .to_string();
       assert!(
           error.contains("the directory `vibevm/vibespecs/openspec` exists but holds no LOWERED.toml; vibe writes a lowered tree only into a directory it generated"),
           "{error}"
       );
   }

   #[test]
   fn an_unread_edition_and_a_markdown_slot_refuse() {
       let files = payload(&[("openspec/specs/session/spec.md", SPEC.as_bytes())]);
       let error = lower(&package("openspec", "9.9"), SpecFormat::Mixed, &files)
           .err()
           .unwrap()
           .to_string();
       assert!(
           error.contains("unsupported-edition: the source row for `openspec` names the dialect edition `openspec/9.9`, which this vibe does not read; `vibe dialect list` shows the editions it reads"),
           "{error}"
       );
       let error = lower(&package("openspec", "2.2"), SpecFormat::Markdown, &files)
           .err()
           .unwrap()
           .to_string();
       assert!(
           error.contains("unsupported-target-format: the package `org.acme/session-policy` declares a dialect source, and a slot with spec_format = \"markdown\" cannot hold a lowered tree; use \"mixed\" or \"xml\""),
           "{error}"
       );
       let plain: PackageMeta = Manifest::parse_str(
           "[package]\nname = 'plain'\ngroup = 'org.acme'\nkind = 'flow'\nversion = '1.0.0'\n",
       )
       .unwrap()
       .package
       .unwrap();
       let none = lower(&plain, SpecFormat::Markdown, &files).unwrap();
       assert!(none.carried.is_empty() && none.outputs.is_empty());
   }
   ```
   (`render_tree` sorts its files, so index 0 is `LOWERED.toml` and index 1 is `session.xml`.)
3. Run the check (3 passed), then `cargo test -p vibe-workspace --lib vibedeps`, `cargo fmt --all`, `cargo clippy -p vibe-workspace --all-targets -- -D warnings`. Commit the Write list together.

**Not in this entry.** Calling the step from the three routes, record rows and the mixed-record validator (POLY-DIALECT-SLOT-2); slot currency (POLY-DIALECT-SLOT-3, -4); storing diagnostics in the slot; applying the adoption overlay to a lowered document (never).

Entries that write `crates/vibe-workspace/Cargo.toml`, `Cargo.lock`, `crates/vibe-workspace/src/vibedeps/derived.rs` or `crates/vibe-workspace/src/vibedeps/derived/dialect.rs` run one after another.
