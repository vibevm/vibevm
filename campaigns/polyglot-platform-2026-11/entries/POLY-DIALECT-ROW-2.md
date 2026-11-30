# POLY-DIALECT-ROW-2

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `select_source_rows` ignores dialect rows and answers `Unclassified` for every file inside the mount directory of a dialect row; `PackageMeta::has_explicit_source_policy` is false for a package whose `sources` hold dialect rows only; `vibe_core::manifest::dialect_rows` lists the dialect rows of a node manifest in manifest order.

**Write.** `crates/vibe-core/src/manifest/source_descriptor/mod.rs`, `crates/vibe-core/src/manifest/source_descriptor/classify_tests.rs` (new), `crates/vibe-core/src/manifest/package/meta.rs`, `crates/vibe-core/src/manifest/mod.rs`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-core --lib source_descriptor::classify_tests`

**Depends on.** POLY-DIALECT-ROW-1

**Read first.**
- `crates/vibe-core/src/manifest/source_descriptor/mod.rs`: `select_source_rows` (the `best`/`winners` loop), `SourceDescriptor::dialect`, `DialectSource`, `mount_directory` (re-exported from `mount.rs`), `check_dialect_rows`, and `PackageMeta::select_source`.
- `crates/vibe-core/src/manifest/package/meta.rs`: `PackageMeta::has_explicit_source_policy` and its doctest.
- `crates/vibe-core/src/manifest/source_descriptor/dialect_tests.rs`: the helpers `PACKAGE` and `dialect_toml` (copied, not imported, into the new test file).
- `crates/vibe-core/src/manifest/mod.rs`: the `pub use source_descriptor::{...}` list.
- `crates/vibe-core/src/manifest/document.rs`: `Manifest` fields `package` and `project`, `Manifest::parse_str`.

**Spec.** In part `spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-ROW-DOES-NOT-CLASSIFY` (the `vibe-core` half; the `PackageSourceMode` half is POLY-DIALECT-ROW-3, and the status edit and the PROP-072 amendment are POLY-DIALECT-ROW-4) and rule 2 of `spec://org.vibevm.core/vibevm/common/PROP-081#MOUNT-IS-NOT-A-SOURCE` (the fact becomes done with the walks in POLY-DIALECT-SCAN-2). No status changes in this entry.

**Decisions already made.**
- The check before and after the work: today no module `source_descriptor::classify_tests` exists, so the wrapper exits 1 (zero tests). After the work four tests run and pass.
- Three new public functions in `source_descriptor/mod.rs`, each re-exported from `vibe_core::manifest` and each with a `#[spec(implements = …)]` edge, exactly:
  ````rust
  /// Whether a present `sources` list opts its node into explicit classification:
  /// an empty list does, a list of dialect rows only does not, any other list does
  /// (PROP-081 `#DIALECT-ROW-DOES-NOT-CLASSIFY`).
  ///
  /// ```
  /// assert!(vibe_core::manifest::sources_opt_in(&[]));
  /// ```
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-ROW-DOES-NOT-CLASSIFY")]
  pub fn sources_opt_in(rows: &[SourceDescriptor]) -> bool {
      rows.is_empty() || rows.iter().any(|row| row.dialect().is_none())
  }

  /// Whether the node path `path` is the mount directory of a dialect row of
  /// `rows` or lies inside it (PROP-081 `#MOUNT-IS-NOT-A-SOURCE`).
  ///
  /// ```
  /// assert!(!vibe_core::manifest::in_mount_directory(&[], "vibevm/vibespecs/openspec"));
  /// ```
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#MOUNT-IS-NOT-A-SOURCE")]
  pub fn in_mount_directory(rows: &[SourceDescriptor], path: &str) -> bool {
      rows.iter().filter_map(SourceDescriptor::dialect).any(|source| {
          let directory = mount_directory(&source.mount);
          path == directory
              || path
                  .strip_prefix(directory.as_str())
                  .is_some_and(|rest| rest.starts_with('/'))
      })
  }

  /// The dialect rows of a node manifest, in manifest order: `[[package.sources]]`
  /// of a package, otherwise `[[project.sources]]` (PROP-081 `#DIALECT-SOURCE-ROW`).
  ///
  /// ```
  /// let manifest = vibe_core::manifest::Manifest::parse_str("[project]\nname = 'demo'\nversion = '1.0.0'\n").unwrap();
  /// assert!(vibe_core::manifest::dialect_rows(&manifest).is_empty());
  /// ```
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-SOURCE-ROW")]
  pub fn dialect_rows(manifest: &Manifest) -> Vec<(&SourceDescriptor, &DialectSource)> {
      let rows = match &manifest.package {
          Some(package) => package.sources.as_deref(),
          None => manifest
              .project
              .as_ref()
              .and_then(|project| project.sources.as_deref()),
      };
      rows.unwrap_or(&[])
          .iter()
          .filter_map(|row| row.dialect().map(|source| (row, source)))
          .collect()
  }
  ````
  `Manifest` is imported by extending the existing `use super::{PackageMeta, declarant_path};` to `use super::{Manifest, PackageMeta, declarant_path};`. `check_dialect_rows` stays unchanged.
- `select_source_rows`, after `let identity = format!("{coordinate}:{file}");`: when `in_mount_directory(rows, file)` it returns `Ok(SelectedSource::Unclassified { identity })` at once (rule 2 of MOUNT-IS-NOT-A-SOURCE, whatever other row would match). Inside the `for (index, descriptor)` loop, the first statement is `if descriptor.dialect().is_some() { continue; }`. Indexes stay the authored positions in the full list (`declaration_index` and `declaration_indices` still index `rows`), so every caller that indexes `rows` with them keeps working. Its doc comment gains, as its last line:
  ```rust
  /// Dialect rows classify no file, and a file of a mount directory is unclassified (PROP-081 `#DIALECT-ROW-DOES-NOT-CLASSIFY`).
  ```
- `PackageMeta::has_explicit_source_policy` becomes `self.sources.as_deref().is_some_and(crate::manifest::sources_opt_in) || self.source_exports.is_some()`. Its doc comment first line becomes `/// Presence of either source metadata key opts in, even for an empty list; a list of dialect rows only does not.` and its doctest is unchanged. Its existing `#[specmark::spec(implements = …PROP-072#SOURCE-PACKAGE-OPT-IN)]` stays; add a second attribute `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-ROW-DOES-NOT-CLASSIFY")]`. Every caller in the workspace (`vibe-workspace`, `vibe-facts`, `vibe-spec`, `vibe-requirements`, `vibe-registry`) keeps calling it unchanged and so follows the new rule; `sources = []` keeps explicit empty policy.
- `crates/vibe-core/src/manifest/mod.rs`: the `pub use source_descriptor::{...}` list gains `dialect_rows`, `in_mount_directory`, `sources_opt_in`.
- Gates the focused check does not run: `vibe-core` is gated (no `unwrap`/`expect` in production code; the doctests above use `unwrap` and are not production code), the three functions carry doctests and edges. File budget: `mod.rs` ends near 520 of 600 lines; `meta.rs` 175 grows by 2. Run `cargo test -p vibe-core --lib manifest` (the existing selector tests and `explicit_empty_presence_roundtrips_and_null_never_becomes_legacy` stay green), `cargo test -p vibe-core --doc manifest`, `cargo fmt --all`, `cargo clippy -p vibe-core --all-targets -- -D warnings`. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Add the three functions and the two `select_source_rows` changes to `mod.rs`; add `#[cfg(test)] mod classify_tests;` beside `#[cfg(test)] mod dialect_tests;`.
2. Change `has_explicit_source_policy` in `meta.rs`; extend the re-export list in `manifest/mod.rs`.
3. Create `crates/vibe-core/src/manifest/source_descriptor/classify_tests.rs` exactly:
   ```rust
   //! Dialect rows classify no file (PROP-081 #DIALECT-ROW-DOES-NOT-CLASSIFY, #MOUNT-IS-NOT-A-SOURCE).

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-ROW-DOES-NOT-CLASSIFY");

   use super::*;

   const PACKAGE: &str = "name = 'demo'\ngroup = 'org.example'\nkind = 'flow'\nversion = '1.1.0'\n";

   fn dialect_toml(directory: &str, mount: &str) -> String {
       format!(
           "[[sources]]\ndirectory = '{directory}'\nmedia = 'text/markdown'\ninterpretation = 'dialect'\nrole = 'spec'\nloading = 'scan'\ndialect = 'openspec'\nedition = '2.2'\nmount = '{mount}'\n"
       )
   }

   fn row_toml(directory: &str, media: &str, interpretation: &str, role: &str) -> String {
       format!(
           "[[sources]]\ndirectory = '{directory}'\nmedia = '{media}'\ninterpretation = '{interpretation}'\nrole = '{role}'\nloading = 'scan'\n"
       )
   }

   fn package(rows: &str) -> PackageMeta {
       toml::from_str(&format!("{PACKAGE}{rows}")).unwrap()
   }

   #[test]
   fn select_source_rows_skips_dialect_rows() {
       let meta = package(&format!(
           "{}{}",
           dialect_toml("openspec", "openspec"),
           row_toml("openspec", "text/markdown", "commonmark", "documentation")
       ));
       assert!(matches!(
           meta.select_source("openspec/specs/session/spec.md").unwrap(),
           SelectedSource::Descriptor { declaration_index: 1, descriptor, .. }
               if descriptor.interpretation() == SourceInterpretation::Commonmark
       ));
       let only = package(&dialect_toml(".", "speckit"));
       for file in ["specs/007-x/spec.md", "README.md", "vibevm/vibespecs/common/A.xml"] {
           assert!(
               matches!(only.select_source(file).unwrap(), SelectedSource::Unclassified { .. }),
               "{file}"
           );
       }
   }

   #[test]
   fn a_file_of_a_mount_directory_is_unclassified() {
       let meta = package(&format!(
           "{}{}",
           row_toml("vibevm/vibespecs", "application/xml", "vibe-spec", "spec"),
           dialect_toml("openspec", "openspec")
       ));
       for file in [
           "vibevm/vibespecs/openspec/session.xml",
           "vibevm/vibespecs/openspec/LOWERED.toml",
       ] {
           assert!(
               matches!(meta.select_source(file).unwrap(), SelectedSource::Unclassified { .. }),
               "{file}"
           );
       }
       for file in [
           "vibevm/vibespecs/common/A.xml",
           "vibevm/vibespecs/openspec-old/A.xml",
       ] {
           assert!(
               matches!(
                   meta.select_source(file).unwrap(),
                   SelectedSource::Descriptor { declaration_index: 0, .. }
               ),
               "{file}"
           );
       }
       let rows = meta.sources.as_deref().unwrap();
       assert!(in_mount_directory(rows, "vibevm/vibespecs/openspec"));
       assert!(in_mount_directory(rows, "vibevm/vibespecs/openspec/a/b.xml"));
       assert!(!in_mount_directory(rows, "vibevm/vibespecs/openspec-old/a.xml"));
   }

   #[test]
   fn dialect_rows_alone_keep_the_legacy_package_policy() {
       assert!(!package(&dialect_toml("openspec", "openspec")).has_explicit_source_policy());
       assert!(
           package(&format!(
               "{}{}",
               dialect_toml("openspec", "openspec"),
               row_toml("docs", "application/octet-stream", "opaque", "resource")
           ))
           .has_explicit_source_policy()
       );
       assert!(package("sources = []\n").has_explicit_source_policy());
       assert!(
           package(&format!("source_exports = []\n{}", dialect_toml("openspec", "openspec")))
               .has_explicit_source_policy()
       );
       assert!(!package("").has_explicit_source_policy());
       assert!(sources_opt_in(&[]));
   }

   #[test]
   fn dialect_rows_lists_the_rows_of_the_node_in_manifest_order() {
       let manifest = crate::manifest::Manifest::parse_str(&format!(
           "[package]\n{PACKAGE}{}{}{}",
           dialect_toml("openspec", "openspec").replace("[[sources]]", "[[package.sources]]"),
           row_toml("docs", "application/octet-stream", "opaque", "resource")
               .replace("[[sources]]", "[[package.sources]]"),
           dialect_toml(".", "speckit").replace("[[sources]]", "[[package.sources]]")
       ))
       .unwrap();
       let listed: Vec<(&str, &str)> = dialect_rows(&manifest)
           .iter()
           .map(|(row, source)| (row.selector().path(), source.mount.as_str()))
           .collect();
       assert_eq!(listed, vec![("openspec", "openspec"), (".", "speckit")]);
       let project = crate::manifest::Manifest::parse_str(&format!(
           "[project]\nname = 'demo'\nversion = '1.0.0'\n{}",
           dialect_toml("openspec", "openspec").replace("[[sources]]", "[[project.sources]]")
       ))
       .unwrap();
       assert_eq!(dialect_rows(&project).len(), 1);
   }
   ```
4. Run the check (4 passed), then `cargo test -p vibe-core --lib manifest`, `cargo test -p vibe-core --doc manifest`, `cargo fmt --all`, `cargo clippy -p vibe-core --all-targets -- -D warnings`. Commit the Write list together.

**Not in this entry.** `PackageSourceMode` of `vibe-spec` (POLY-DIALECT-ROW-3); the PROP-072 amendment and every status edit (POLY-DIALECT-ROW-4); skipping mount directories in walks (POLY-DIALECT-SCAN); renumbering `declaration_index`; any change to `check_dialect_rows`.

Entries that write `crates/vibe-core/src/manifest/source_descriptor/mod.rs` or `crates/vibe-core/src/manifest/mod.rs` run one after another.
