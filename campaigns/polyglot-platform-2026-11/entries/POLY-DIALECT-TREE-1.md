# POLY-DIALECT-TREE-1

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe_dialect::render_tree(id, source_directory, &input, &lowered)` returns the files of a lowered tree, sorted by path: `LOWERED.toml` (recipe id, `vibe_specdoc::CONVERTER_RECIPE`, source directory, one sorted `[[document]]` per lowered document with the SHA-256 of its source and output bytes and its unit rows, attrs included) and `<document path>.xml` holding the UTF-8 bytes of `vibe_specdoc::to_xml` of each document; two renderings of equal inputs are byte-identical.

**Write.** `crates/vibe-dialect/src/tree.rs` (new), `crates/vibe-dialect/src/lib.rs`, `crates/vibe-dialect/tests/render_tree.rs` (new), `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-dialect --test render_tree`

**Depends on.** POLY-DIALECT-MANIFEST-1

**Read first.**
- `crates/vibe-dialect/src/recipe.rs`: `RecipeId` (its `Display`), `SourceTree`, `SourceFile`, `Lowered`, `LoweredDocument`, `UnitOrigin`, `Space`.
- `crates/vibe-dialect/src/manifest.rs`: `LoweredManifest`, `ManifestDocument`, `to_toml`, `parse`.
- `crates/vibe-specdoc/src/lib.rs`: `to_xml(&SpecDoc) -> String`, `CONVERTER_RECIPE`.
- `crates/vibe-facts/src/scan.rs`: `SourceFileWitness::of` (the house spelling `format!("sha256:{digest:x}")` over `Sha256::digest`).
- `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml`: LOWERED-TREE, LOWERED-MANIFEST, LOWERED-MANIFEST-UNIT-ATTRS, RECIPE-ID.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-081#RECIPE-ID`, `spec://org.vibevm.core/vibevm/common/PROP-081#LOWERED-MANIFEST-UNIT-ATTRS`, and in part `#LOWERED-TREE` (its writers and comparisons come with the slot, the mirror and the check cell). Status: RECIPE-ID and LOWERED-MANIFEST-UNIT-ATTRS become impl/done in this entry (step 4): every lowered tree now records the full recipe id, and attrs are stored and written in the manifest and never in a document.

**Decisions already made.**
- The check before and after the work: no test target `render_tree` exists today, so cargo fails and the wrapper exits non-zero. After the work three tests run and pass.
- `crates/vibe-dialect/src/tree.rs`, exactly:
  ````rust
  //! Rendering a lowering to the files of its lowered tree (PROP-081 #LOWERED-TREE).
  //! Every writer and every comparison of a lowered tree uses this one function.

  specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#LOWERED-TREE");

  use sha2::{Digest, Sha256};
  use specmark::spec;

  use crate::manifest::{LoweredManifest, ManifestDocument};
  use crate::recipe::{Lowered, RecipeId, SourceTree};

  /// The file name of the manifest of a lowered tree.
  pub const LOWERED_MANIFEST_FILE: &str = "LOWERED.toml";

  /// One file of a lowered tree; `path` is relative to the mount directory.
  #[derive(Debug, Clone, PartialEq, Eq)]
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#LOWERED-TREE")]
  pub struct RenderedFile {
      pub path: String,
      pub bytes: Vec<u8>,
  }

  /// The files of the lowered tree of one lowering, sorted by path in byte
  /// order: `LOWERED.toml` and one `<document path>.xml` per document. Pure:
  /// equal inputs give byte-identical files. A document whose `source` is not
  /// a file of `input` (a recipe never produces one) gets the SHA-256 of zero
  /// bytes as its `source_sha256`.
  ///
  /// ```
  /// use vibe_dialect::{Lowered, RecipeId, SourceTree, render_tree};
  /// let id = RecipeId { dialect: "example", edition: "1.0", revision: 1 };
  /// let files = render_tree(id, "docs", &SourceTree::default(), &Lowered::default());
  /// assert_eq!(files.len(), 1);
  /// assert_eq!(files[0].path, "LOWERED.toml");
  /// ```
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#LOWERED-TREE")]
  pub fn render_tree(
      id: RecipeId,
      source_directory: &str,
      input: &SourceTree,
      lowered: &Lowered,
  ) -> Vec<RenderedFile> {
      let mut files = Vec::new();
      let mut documents = Vec::new();
      for document in &lowered.documents {
          let bytes = vibe_specdoc::to_xml(&document.doc).into_bytes();
          let source = input
              .files
              .iter()
              .find(|file| file.path == document.source)
              .map_or(&[][..], |file| file.bytes.as_slice());
          documents.push(ManifestDocument {
              path: document.path.clone(),
              space: document.space,
              change: document.change.clone(),
              source: document.source.clone(),
              source_sha256: sha256(source),
              output_sha256: sha256(&bytes),
              units: document.units.clone(),
          });
          files.push(RenderedFile {
              path: format!("{}.xml", document.path),
              bytes,
          });
      }
      documents.sort_by(|a, b| a.path.cmp(&b.path));
      let manifest = LoweredManifest {
          schema: 1,
          recipe: id.to_string(),
          converter_recipe: vibe_specdoc::CONVERTER_RECIPE.to_string(),
          source_directory: source_directory.to_string(),
          documents,
      };
      files.push(RenderedFile {
          path: LOWERED_MANIFEST_FILE.to_string(),
          bytes: manifest.to_toml().into_bytes(),
      });
      files.sort_by(|a, b| a.path.cmp(&b.path));
      files
  }

  /// `sha256:` and 64 lowercase hexadecimal digits of `bytes`.
  fn sha256(bytes: &[u8]) -> String {
      format!("sha256:{:x}", Sha256::digest(bytes))
  }
  ````
- `src/lib.rs` gains `pub mod tree;` and `pub use tree::{LOWERED_MANIFEST_FILE, RenderedFile, render_tree};`. Later entries of this milestone use `vibe_dialect::LOWERED_MANIFEST_FILE` wherever they name the file.
- Gates: gated crate, no `unwrap`/`expect` in production code, no I/O, `render_tree` has a doctest and an edge. File budget: `tree.rs` near 100 lines. Run `cargo test -p vibe-dialect`, `cargo fmt --all`, `cargo clippy -p vibe-dialect --all-targets -- -D warnings`. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Create `src/tree.rs` as given; extend `src/lib.rs`.
2. Create `crates/vibe-dialect/tests/render_tree.rs` exactly:
   ```rust
   //! The files of a lowered tree (PROP-081 #LOWERED-TREE, #LOWERED-MANIFEST).

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#LOWERED-TREE");

   use std::collections::BTreeMap;

   use sha2::{Digest, Sha256};
   use vibe_dialect::{
       Lowered, LoweredDocument, LoweredManifest, RecipeId, SourceFile, SourceTree, Space,
       UnitOrigin, render_tree,
   };
   use vibe_specdoc::doc::{Section, SpecDoc};

   const ID: RecipeId = RecipeId {
       dialect: "example",
       edition: "1.0",
       revision: 3,
   };

   fn doc(id: &str) -> SpecDoc {
       SpecDoc {
           sections: vec![Section {
               id: Some(id.to_string()),
               title: id.to_string(),
               ..Default::default()
           }],
           ..Default::default()
       }
   }

   fn document(path: &str, source: &str, unit: &str, attrs: &[(&str, &str)]) -> LoweredDocument {
       LoweredDocument {
           path: path.to_string(),
           space: Space::Baseline,
           change: None,
           source: source.to_string(),
           doc: doc(unit),
           units: vec![UnitOrigin {
               id: unit.to_string(),
               start_line: 1,
               end_line: 2,
               attrs: attrs
                   .iter()
                   .map(|(name, value)| (name.to_string(), value.to_string()))
                   .collect::<BTreeMap<_, _>>(),
           }],
       }
   }

   fn input() -> SourceTree {
       SourceTree {
           files: vec![
               SourceFile {
                   path: "specs/a/spec.md".to_string(),
                   bytes: b"# A\n".to_vec(),
               },
               SourceFile {
                   path: "specs/b/spec.md".to_string(),
                   bytes: b"# B\n".to_vec(),
               },
           ],
       }
   }

   fn lowered() -> Lowered {
       Lowered {
           documents: vec![
               document("b", "specs/b/spec.md", "Second", &[]),
               document("a/x", "specs/a/spec.md", "First", &[("priority", "P1")]),
           ],
           changes: Vec::new(),
           diagnostics: Vec::new(),
       }
   }

   fn sha256(bytes: &[u8]) -> String {
       format!("sha256:{:x}", Sha256::digest(bytes))
   }

   #[test]
   fn the_tree_holds_the_manifest_and_one_xml_file_per_document() {
       let files = render_tree(ID, "openspec", &input(), &lowered());
       let paths: Vec<&str> = files.iter().map(|file| file.path.as_str()).collect();
       assert_eq!(paths, ["LOWERED.toml", "a/x.xml", "b.xml"]);
       assert_eq!(files[1].bytes, vibe_specdoc::to_xml(&doc("First")).into_bytes());
       assert_eq!(files[2].bytes, vibe_specdoc::to_xml(&doc("Second")).into_bytes());
       let manifest = LoweredManifest::parse(std::str::from_utf8(&files[0].bytes).unwrap()).unwrap();
       assert_eq!(manifest.recipe, "example/1.0#3");
       assert_eq!(manifest.converter_recipe, vibe_specdoc::CONVERTER_RECIPE);
       assert_eq!(manifest.source_directory, "openspec");
       let documents: Vec<(&str, &str)> = manifest
           .documents
           .iter()
           .map(|d| (d.path.as_str(), d.source.as_str()))
           .collect();
       assert_eq!(documents, [("a/x", "specs/a/spec.md"), ("b", "specs/b/spec.md")]);
       assert_eq!(manifest.documents[0].source_sha256, sha256(b"# A\n"));
       assert_eq!(manifest.documents[0].output_sha256, sha256(&files[1].bytes));
       assert_eq!(manifest.documents[1].output_sha256, sha256(&files[2].bytes));
   }

   #[test]
   fn attrs_stay_in_the_manifest_and_out_of_the_document() {
       let files = render_tree(ID, "openspec", &input(), &lowered());
       let manifest = String::from_utf8(files[0].bytes.clone()).unwrap();
       assert!(manifest.contains("attrs = { priority = \"P1\" }\n"), "{manifest}");
       assert!(!String::from_utf8(files[1].bytes.clone()).unwrap().contains("priority"));
   }

   #[test]
   fn two_renderings_are_byte_identical_and_an_empty_lowering_has_only_the_manifest() {
       assert_eq!(
           render_tree(ID, "openspec", &input(), &lowered()),
           render_tree(ID, "openspec", &input(), &lowered())
       );
       let empty = render_tree(ID, ".", &SourceTree::default(), &Lowered::default());
       assert_eq!(empty.len(), 1);
       assert_eq!(
           String::from_utf8(empty[0].bytes.clone()).unwrap(),
           format!(
               "schema = 1\nrecipe = \"example/1.0#3\"\nconverter_recipe = \"{}\"\nsource_directory = \".\"\n",
               vibe_specdoc::CONVERTER_RECIPE
           )
       );
   }
   ```
3. Run the check (3 passed), then `cargo test -p vibe-dialect`, `cargo fmt --all`, `cargo clippy -p vibe-dialect --all-targets -- -D warnings`.
4. In `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml` change `status="spec/done"` to `status="impl/done"` in `<RECIPE-ID fact="true" status="spec/done">` and `<LOWERED-MANIFEST-UNIT-ATTRS fact="true" status="spec/done">` (each once). Change no other byte. Commit the Write list together.

**Not in this entry.** Writing files to disk (slot lowering, host mirror), comparing a tree with files (carried mirror, check cell), and lowering itself; any change to `to_xml`.

Entries that write `crates/vibe-dialect/src/lib.rs` or `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml` run one after another.
