# POLY-DIALECT-CRATE-2

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe_dialect` exports the recipe contract (`LoweringRecipe`, `RecipeId` displayed as `openspec/2.2#1`, `Space`, `SourceTree`, `SourceFile`, `Lowered`, `LoweredDocument`, `UnitOrigin`, and every change type: `LoweredChange` with `operations`, `questions`, `work_items` and `roles`, `LoweredOperation`, `LoweredQuestion`, `QuestionState`, `LoweredWorkItem`, `UnitRef`, `RoleFile`), the area of an edition (`AreaPath`, `SKIPPED_DIRECTORY_NAMES`, `in_area`, `may_enter`), `source_tree`, which builds the sorted source tree of one dialect row from node files, and the fixed, still empty registry `recipe`, `recipes`, `area`.

**Write.** `crates/vibe-dialect/src/lib.rs`, `crates/vibe-dialect/src/recipe.rs` (new), `crates/vibe-dialect/src/registry.rs` (new), `crates/vibe-dialect/tests/recipe_contract.rs` (new), `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-dialect --test recipe_contract`

**Depends on.** POLY-DIALECT-CRATE-1, POLY-DIALECT-ROW-2, POLY-OVERLAY-DELTA (it creates `OperationClass`, the class of a `LoweredOperation`)

**Read first.**
- `crates/vibe-dialect/src/lib.rs` and `src/diagnostic.rs` (POLY-DIALECT-CRATE-1): the crate root and `Diagnostic`.
- `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml`: RECIPE-CONTRACT, RECIPE-TYPES (its code block), RECIPE-ID, RECIPE-REGISTRY, DIALECT-SOURCE-TREE, EDITION-AREA, UNIT-ORIGIN, LOWERED-DOCUMENT.
- `vibevm/vibespecs/common/PROP-083-speckit-dialect.xml`: LOWERED-CHANGE-FIELDS (its code block: `UnitRef`, `QuestionState`, `LoweredQuestion`, `LoweredWorkItem`).
- `crates/vibe-core/src/manifest/change/mod.rs`: `pub enum ChangeDocumentRole` (derives `Debug, Clone, Copy, PartialEq, Eq, Deserialize`) and the `pub use delta::{…, OperationClass, …};` line that POLY-OVERLAY-DELTA-1 adds; `crates/vibe-core/src/manifest/change/delta.rs`: `OperationClass { Add, Replace, Retext, Remove, Rename, Move }` (derives `Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash`).
- `crates/vibe-specdoc/src/doc.rs`: `Section` (derives `Debug, Clone, Default, PartialEq, Eq`), the payload of an operation.
- `crates/vibe-core/src/manifest/source_descriptor/mod.rs`: `in_mount_directory` (POLY-DIALECT-ROW-2), `SourceDescriptor`.
- `crates/vibe-core/src/layout.rs`: `is_generated_boot_output(relative: &Path) -> bool`.
- `crates/vibe-specdoc/src/doc.rs`: `SpecDoc` (derives `Debug, Clone, Default, PartialEq, Eq`).

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-081#RECIPE-CONTRACT`, `spec://org.vibevm.core/vibevm/common/PROP-081#RECIPE-TYPES` (every type of its code block and of the code block of `spec://org.vibevm.core/vibevm/common/PROP-083#LOWERED-CHANGE-FIELDS`), and in part `#RECIPE-ID` (the id; the manifest records it in POLY-DIALECT-TREE-1), `#RECIPE-REGISTRY` (without `patch_backend`, which POLY-WRITEBACK-PATCH adds), `#EDITION-AREA` and `#DIALECT-SOURCE-TREE` (the walkers come later). Status: RECIPE-CONTRACT and RECIPE-TYPES become impl/done in this entry (step 5). PROP-083 LOWERED-CHANGE-FIELDS stays as it is: its editions fill the fields.

**Decisions already made.**
- Planner decision of 2026-11-30 (DESIGN.md section 18, research/PLANNER-DECISIONS.md): this entry defines every recipe type, including the change types `LoweredOperation`, `LoweredQuestion`, `LoweredWorkItem`, `UnitRef` and `RoleFile` (with `QuestionState`); the OpenSpec and Spec Kit entries only fill them and never add a type or a field. PROP-081 #RECIPE-TYPES already says so ("are defined together with the crate; an edition only fills them"), and its code block holds `RoleFile` and the field `roles`; this entry does not edit that fact's text.
- The check before and after the work: today `vibe-dialect` has no test target `recipe_contract`, so cargo fails and the wrapper exits non-zero. After the work five tests run and pass.
- `src/recipe.rs` starts with the module doc `//! The recipe contract (PROP-081 §2) and the area of an edition (PROP-081 #EDITION-AREA).`, then `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#RECIPE-CONTRACT");`, `use specmark::spec;`, `use std::collections::BTreeMap;`, `use std::fmt;`, `use vibe_core::manifest::SourceDescriptor;`, `use vibe_core::manifest::change::{ChangeDocumentRole, OperationClass};`, `use crate::Diagnostic;`, and defines, each public item with a one-line doc comment and a `#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#<FACT>")]` edge naming the fact in brackets (the four types marked [PROP-083 LOWERED-CHANGE-FIELDS] carry `#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-083#LOWERED-CHANGE-FIELDS")]` instead):
  - `RecipeId { pub dialect: &'static str, pub edition: &'static str, pub revision: u32 }` deriving `Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash`, with `impl fmt::Display` writing `{dialect}/{edition}#{revision}` [RECIPE-ID].
  - `enum Space { Baseline, Change, Closed }` with the same derives as `RecipeId` and `pub fn as_str(self) -> &'static str` returning `baseline`, `change`, `closed` [RECIPE-TYPES].
  - `SourceFile { pub path: String, pub bytes: Vec<u8> }` and `SourceTree { pub files: Vec<SourceFile> }`; `SourceTree` also derives `Default` [DIALECT-SOURCE-TREE].
  - `UnitOrigin { pub id: String, pub start_line: u32, pub end_line: u32, pub attrs: BTreeMap<String, String> }` [UNIT-ORIGIN].
  - `LoweredDocument { pub path: String, pub space: Space, pub change: Option<String>, pub source: String, pub doc: vibe_specdoc::doc::SpecDoc, pub units: Vec<UnitOrigin> }` [LOWERED-DOCUMENT].
  - `RoleFile { pub path: String, pub role: ChangeDocumentRole }` (`path` relative to the declared directory) [RECIPE-TYPES].
  - `LoweredChange` [RECIPE-TYPES] and `LoweredOperation` [RECIPE-TYPES], with exactly the fields, order and comments of the code block of RECIPE-TYPES:
    ```rust
    pub struct LoweredChange {
        pub name: String,                                  // the change name the edition gives
        pub space: Space,                                  // Change, or Closed for an archived change
        pub directory: String,                             // change directory, relative to the declared directory
        pub operations: Vec<LoweredOperation>,             // in the order the edition defines
        pub questions: Vec<LoweredQuestion>,               // PROP-083#LOWERED-CHANGE-FIELDS
        pub work_items: Vec<LoweredWorkItem>,              // PROP-083#LOWERED-CHANGE-FIELDS
        pub roles: Vec<RoleFile>,                          // the files of the change directory that have a role
    }
    pub struct LoweredOperation {
        pub id: String,                                    // operation id, unique in the change
        pub class: OperationClass,                         // Add, Replace, Retext, Remove, Rename, Move
        pub document: String,                              // document path of the target, below the mount
        pub target: String,                                // id of the target unit; for Add, the id of the new unit
        pub parent: Option<String>,                        // Add and Move: id of the parent unit; None is the top level
        pub base: Option<String>,                          // "absent", "sha256:" and 64 hex digits, or None while unpinned
        pub to_key: Option<String>,                        // Rename
        pub reason: Option<String>,                        // Remove
        pub heir: Option<String>,                          // Remove: a full spec:// address
        pub payload: Option<vibe_specdoc::doc::Section>,   // Add, Replace, Retext
        pub source: String,                                // source file, relative to the declared directory
        pub start_line: u32,
        pub end_line: u32,
    }
    ```
  - `UnitRef`, `QuestionState`, `LoweredQuestion` and `LoweredWorkItem` [PROP-083 LOWERED-CHANGE-FIELDS], with exactly the fields, order and comments of the code block of PROP-083 LOWERED-CHANGE-FIELDS:
    ```rust
    pub struct UnitRef {
        pub document: String,                // document path below the mount, without extension
        pub id: Option<String>,              // unit id; None names the whole document
    }
    pub enum QuestionState { Open, Answered }
    pub struct LoweredQuestion {
        pub id: String,                      // q-1, q-2, … in source order
        pub text: String,
        pub state: QuestionState,
        pub answer: Option<String>,          // Answered only
        pub session: Option<String>,         // YYYY-MM-DD of the clarification session
        pub about: UnitRef,
        pub source: String,                  // source file, relative to the declared directory
        pub line: u32,
    }
    pub struct LoweredWorkItem {
        pub id: String,                      // work-t012
        pub group: Option<String>,
        pub parallel: bool,
        pub serves: Vec<UnitRef>,            // every id is Some
        pub checked: bool,                   // an observation, never completion
        pub source: String,
        pub line: u32,
    }
    ```
    `QuestionState` derives exactly `Debug, Clone, PartialEq, Eq`, like the other three.
  - `Lowered { pub documents: Vec<LoweredDocument>, pub changes: Vec<LoweredChange>, pub diagnostics: Vec<Diagnostic> }`, also deriving `Default` [RECIPE-CONTRACT].
  - Every struct and enum above derives at least `Debug, Clone, PartialEq, Eq`.
  - The trait, with this doctest (a public trait of a gated crate needs one):
    ````rust
    /// A lowering recipe: a pure function from one source tree to lowered
    /// documents, lowered changes and diagnostics. `lower` never panics and
    /// never fails; a problem in the source is a diagnostic.
    ///
    /// ```
    /// use vibe_dialect::{Lowered, LoweringRecipe, RecipeId, SourceTree};
    /// struct Empty;
    /// impl LoweringRecipe for Empty {
    ///     fn id(&self) -> RecipeId {
    ///         RecipeId { dialect: "example", edition: "1.0", revision: 1 }
    ///     }
    ///     fn lower(&self, _input: &SourceTree) -> Lowered {
    ///         Lowered::default()
    ///     }
    /// }
    /// assert_eq!(Empty.id().to_string(), "example/1.0#1");
    /// assert!(Empty.lower(&SourceTree::default()).documents.is_empty());
    /// ```
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#RECIPE-CONTRACT")]
    pub trait LoweringRecipe {
        /// The constant id of the recipe.
        fn id(&self) -> RecipeId;
        /// Everything the edition makes of one source tree.
        fn lower(&self, input: &SourceTree) -> Lowered;
    }
    ````
  - The area [EDITION-AREA], exactly:
    ```rust
    /// One part of the area of an edition, relative to the declared directory.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#EDITION-AREA")]
    pub enum AreaPath {
        /// Every path.
        All,
        /// Every path below this directory.
        Under(&'static str),
        /// Exactly this path.
        File(&'static str),
    }

    /// Directories a walk never enters directly below the declared directory;
    /// `.git` is never entered at any depth.
    pub const SKIPPED_DIRECTORY_NAMES: [&str; 5] = ["vibevm", ".vibe", ".git", "target", "node_modules"];

    /// Whether a walk may pass through `directory` (relative to the declared directory).
    fn walk_reaches(directory: &str) -> bool {
        directory.split('/').enumerate().all(|(depth, name)| {
            name != ".git" && !(depth == 0 && SKIPPED_DIRECTORY_NAMES.contains(&name))
        })
    }

    fn inside(path: &str, directory: &str) -> bool {
        path.strip_prefix(directory)
            .is_some_and(|rest| rest.starts_with('/'))
    }

    /// True when the file `path` is in the area and a walk may reach it.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#EDITION-AREA")]
    pub fn in_area(area: &[AreaPath], path: &str) -> bool {
        let reachable = path
            .rsplit_once('/')
            .is_none_or(|(parent, _)| walk_reaches(parent));
        reachable
            && area.iter().any(|part| match part {
                AreaPath::All => true,
                AreaPath::Under(directory) => inside(path, directory),
                AreaPath::File(file) => path == *file,
            })
    }

    /// True when a walk may enter `directory` and a file of the area may lie below it.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#EDITION-AREA")]
    pub fn may_enter(area: &[AreaPath], directory: &str) -> bool {
        walk_reaches(directory)
            && area.iter().any(|part| match part {
                AreaPath::All => true,
                AreaPath::Under(under) => {
                    directory == *under || inside(directory, under) || inside(under, directory)
                }
                AreaPath::File(file) => inside(file, directory),
            })
    }
    ```
  - The one tree builder that every walker uses after enumerating and reading files [DIALECT-SOURCE-TREE], exactly:
    ```rust
    /// The source tree of one dialect row, built from files of its node: `directory`
    /// is the row's declared directory (`.` for the node root), each input file
    /// carries its node path, `node_rows` are the source rows of the node. A file is
    /// kept when it lies below `directory`, its path relative to `directory` is in
    /// `area`, it lies in no mount directory of `node_rows` and it is no generated
    /// boot output; the result is sorted by path in byte order and a repeated path
    /// keeps its first file.
    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#DIALECT-SOURCE-TREE")]
    pub fn source_tree(
        directory: &str,
        area: &[AreaPath],
        node_rows: &[SourceDescriptor],
        node_files: Vec<SourceFile>,
    ) -> SourceTree {
        let mut files: Vec<SourceFile> = node_files
            .into_iter()
            .filter_map(|file| {
                if vibe_core::manifest::in_mount_directory(node_rows, &file.path)
                    || vibe_core::layout::is_generated_boot_output(std::path::Path::new(&file.path))
                {
                    return None;
                }
                let relative = if directory == "." {
                    file.path.clone()
                } else {
                    file.path.strip_prefix(directory)?.strip_prefix('/')?.to_string()
                };
                in_area(area, &relative).then_some(SourceFile {
                    path: relative,
                    bytes: file.bytes,
                })
            })
            .collect();
        files.sort_by(|a, b| a.path.cmp(&b.path));
        files.dedup_by(|later, earlier| later.path == earlier.path);
        SourceTree { files }
    }
    ```
- `src/registry.rs`, exactly (the editions of PROP-082 and PROP-083 later add one tuple each to `editions`; `patch_backend` is added by POLY-WRITEBACK-PATCH). A tuple list, not a struct, keeps the empty list free of a never-constructed type under `-D warnings`:
  ````rust
  //! The fixed recipe list (PROP-081 #RECIPE-REGISTRY): no dynamic loading, no
  //! plugin and no recipe supplied by a package.

  specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#RECIPE-REGISTRY");

  use specmark::spec;

  use crate::recipe::{AreaPath, LoweringRecipe, RecipeId};

  /// One recipe and its area per pair of dialect and edition, the latest revision of each.
  fn editions() -> Vec<(&'static dyn LoweringRecipe, &'static [AreaPath])> {
      vec![]
  }

  fn find(dialect: &str, edition: &str) -> Option<(&'static dyn LoweringRecipe, &'static [AreaPath])> {
      editions().into_iter().find(|(recipe, _)| {
          let id = recipe.id();
          id.dialect == dialect && id.edition == edition
      })
  }

  /// The recipe whose id has exactly this dialect and edition.
  ///
  /// ```
  /// assert!(vibe_dialect::recipe("openspec", "9.9").is_none());
  /// ```
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#RECIPE-REGISTRY")]
  pub fn recipe(dialect: &str, edition: &str) -> Option<&'static dyn LoweringRecipe> {
      find(dialect, edition).map(|(recipe, _)| recipe)
  }

  /// The ids of all recipes, sorted by dialect and then edition in byte order.
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#RECIPE-REGISTRY")]
  pub fn recipes() -> Vec<RecipeId> {
      let mut ids: Vec<RecipeId> = editions().iter().map(|(recipe, _)| recipe.id()).collect();
      ids.sort_by(|a, b| (a.dialect, a.edition).cmp(&(b.dialect, b.edition)));
      ids
  }

  /// The area of an edition, or `None` for a pair without a recipe.
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#EDITION-AREA")]
  pub fn area(dialect: &str, edition: &str) -> Option<&'static [AreaPath]> {
      find(dialect, edition).map(|(_, area)| area)
  }
  ````
- `src/lib.rs` gains, after `pub mod diagnostic;`, the lines `pub mod recipe;` and `pub mod registry;`, and after the existing `pub use` line:
  ```rust
  pub use recipe::{
      AreaPath, Lowered, LoweredChange, LoweredDocument, LoweredOperation, LoweredQuestion,
      LoweredWorkItem, LoweringRecipe, QuestionState, RecipeId, RoleFile, SKIPPED_DIRECTORY_NAMES,
      SourceFile, SourceTree, Space, UnitOrigin, UnitRef, in_area, may_enter, source_tree,
  };
  pub use registry::{area, recipe, recipes};
  ```
  The module `recipe` and the function `recipe` live in different namespaces; both stay as PROP-081 names them.
- Gates: gated crate, no `unwrap`/`expect` in production code (the `?` inside `filter_map` returns `None`); the trait carries its doctest; every file starts with `specmark::scope!`; no `std::fs`/`env`/`net`/`process` (`std::path::Path::new` is no I/O). File budget: `recipe.rs` ends near 340 lines, `registry.rs` near 50. Run `cargo test -p vibe-dialect` (tests and doctests), `cargo fmt --all`, `cargo clippy -p vibe-dialect --all-targets -- -D warnings`. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Create `src/recipe.rs` and `src/registry.rs` as decided; extend `src/lib.rs`.
2. Create `crates/vibe-dialect/tests/recipe_contract.rs` exactly:
   ```rust
   //! The recipe contract, the area of an edition, the source tree and the registry (PROP-081 §1, §2).

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#RECIPE-CONTRACT");

   use vibe_core::manifest::change::{ChangeDocumentRole, OperationClass};
   use vibe_dialect::{
       AreaPath, LoweredChange, LoweredOperation, LoweredQuestion, LoweredWorkItem, QuestionState,
       RecipeId, RoleFile, SourceFile, Space, UnitRef, area, in_area, may_enter, recipe, recipes,
       source_tree,
   };

   const OPENSPEC_AREA: &[AreaPath] = &[AreaPath::All];
   const SPECKIT_AREA: &[AreaPath] = &[
       AreaPath::Under("specs"),
       AreaPath::File(".specify/memory/constitution.md"),
   ];

   fn file(path: &str) -> SourceFile {
       SourceFile {
           path: path.to_string(),
           bytes: path.as_bytes().to_vec(),
       }
   }

   #[test]
   fn recipe_ids_and_spaces_spell_their_wire_forms() {
       let id = RecipeId {
           dialect: "openspec",
           edition: "2.2",
           revision: 1,
       };
       assert_eq!(id.to_string(), "openspec/2.2#1");
       assert_eq!(
           [Space::Baseline, Space::Change, Space::Closed].map(Space::as_str),
           ["baseline", "change", "closed"]
       );
   }

   #[test]
   fn the_area_decides_which_paths_a_walk_reads() {
       for (path, expected) in [
           ("specs/session/spec.md", true),
           ("README.md", true),
           ("x/node_modules/y.md", true),
           ("vibevm/vibespecs/a.xml", false),
           ("node_modules/a/b.md", false),
           ("target/x.md", false),
           (".vibe/x", false),
           ("a/.git/config", false),
       ] {
           assert_eq!(in_area(OPENSPEC_AREA, path), expected, "{path}");
       }
       for (path, expected) in [
           ("specs/007-x/spec.md", true),
           (".specify/memory/constitution.md", true),
           (".specify/memory/other.md", false),
           ("README.md", false),
           ("src/main.rs", false),
       ] {
           assert_eq!(in_area(SPECKIT_AREA, path), expected, "{path}");
       }
       for (directory, expected) in [
           ("specs", true),
           ("specs/007-x", true),
           (".specify", true),
           (".specify/memory", true),
           (".specify/templates", false),
           ("src", false),
           ("vibevm", false),
           (".git", false),
           ("specs/.git", false),
       ] {
           assert_eq!(may_enter(SPECKIT_AREA, directory), expected, "{directory}");
       }
       for (directory, expected) in [
           ("a/b", true),
           ("x/target", true),
           ("vibevm", false),
           ("target", false),
           ("a/.git", false),
       ] {
           assert_eq!(may_enter(OPENSPEC_AREA, directory), expected, "{directory}");
       }
   }

   #[test]
   fn source_tree_keeps_the_area_files_of_the_declared_directory_sorted() {
       let rows: Vec<vibe_core::manifest::SourceDescriptor> = vec![
           serde_json::from_value(serde_json::json!({
               "directory": "vibevm/vibespecs", "media": "text/markdown",
               "interpretation": "dialect", "role": "spec", "loading": "scan",
               "dialect": "openspec", "edition": "2.2", "mount": "openspec"
           }))
           .unwrap(),
       ];
       let tree = source_tree(
           "vibevm/vibespecs",
           OPENSPEC_AREA,
           &rows,
           vec![
               file("vibevm/vibespecs/openspec/session.xml"),
               file("vibevm/vibespecs/specs/b/spec.md"),
               file("vibevm/vibespecs/specs/a/spec.md"),
               file("vibevm/vibespecs/specs/a/spec.md"),
               file("vibevm/vibespecs/boot/STATIC.xml"),
               file("README.md"),
           ],
       );
       let paths: Vec<&str> = tree.files.iter().map(|f| f.path.as_str()).collect();
       assert_eq!(paths, ["specs/a/spec.md", "specs/b/spec.md"]);
       assert_eq!(tree.files[0].bytes, b"vibevm/vibespecs/specs/a/spec.md".to_vec());
       let root = source_tree(
           ".",
           SPECKIT_AREA,
           &[],
           vec![
               file("specs/007-x/spec.md"),
               file(".specify/memory/constitution.md"),
               file("src/main.rs"),
               file("vibevm/vibespecs/speckit/LOWERED.toml"),
           ],
       );
       let paths: Vec<&str> = root.files.iter().map(|f| f.path.as_str()).collect();
       assert_eq!(paths, [".specify/memory/constitution.md", "specs/007-x/spec.md"]);
   }

   #[test]
   fn the_registry_answers_only_for_its_editions() {
       assert!(recipe("openspec", "9.9").is_none());
       assert!(recipe("unknown", "1.0").is_none());
       assert!(area("unknown", "1.0").is_none());
       let ids = recipes();
       let mut sorted = ids.clone();
       sorted.sort_by(|a, b| (a.dialect, a.edition).cmp(&(b.dialect, b.edition)));
       assert_eq!(ids, sorted);
       for id in ids {
           assert_eq!(recipe(id.dialect, id.edition).map(|found| found.id()), Some(id));
           assert!(area(id.dialect, id.edition).is_some());
       }
   }

   #[test]
   fn a_lowered_change_carries_every_change_type() {
       let about = UnitRef {
           document: "example/doc".to_string(),
           id: Some("Unit".to_string()),
       };
       let change = LoweredChange {
           name: "example-change".to_string(),
           space: Space::Change,
           directory: "changes/example-change".to_string(),
           operations: vec![LoweredOperation {
               id: "op-1".to_string(),
               class: OperationClass::Add,
               document: "example/doc".to_string(),
               target: "Unit".to_string(),
               parent: None,
               base: Some("absent".to_string()),
               to_key: None,
               reason: None,
               heir: None,
               payload: Some(vibe_specdoc::doc::Section::default()),
               source: "changes/example-change/doc.md".to_string(),
               start_line: 1,
               end_line: 2,
           }],
           questions: vec![LoweredQuestion {
               id: "q-1".to_string(),
               text: "Which limit?".to_string(),
               state: QuestionState::Open,
               answer: None,
               session: None,
               about: about.clone(),
               source: "changes/example-change/doc.md".to_string(),
               line: 3,
           }],
           work_items: vec![LoweredWorkItem {
               id: "work-t001".to_string(),
               group: None,
               parallel: false,
               serves: vec![about],
               checked: false,
               source: "changes/example-change/tasks.md".to_string(),
               line: 1,
           }],
           roles: vec![RoleFile {
               path: "changes/example-change/proposal.md".to_string(),
               role: ChangeDocumentRole::Intent,
           }],
       };
       assert_eq!(change.clone(), change);
       assert_eq!(change.operations[0].class, OperationClass::Add);
       assert_ne!(QuestionState::Open, QuestionState::Answered);
   }
   ```
   (The registry test holds for the empty list and for every list the editions later make. The last test compiles only when every change type has exactly the fields of the two code blocks.)
3. Run the check (5 passed), then `cargo test -p vibe-dialect`, `cargo fmt --all`, `cargo clippy -p vibe-dialect --all-targets -- -D warnings`.
4. Confirm that no file of `crates/vibe-dialect/src` uses `std::fs`, `std::env`, `std::net` or `std::process`.
5. In `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml` change `<RECIPE-CONTRACT fact="true" status="spec/done">` to `<RECIPE-CONTRACT fact="true" status="impl/done">` and `<RECIPE-TYPES fact="true" status="spec/done">` to `<RECIPE-TYPES fact="true" status="impl/done">` (each occurs once). Change no other byte. Commit the Write list together.

**Not in this entry.** Filling the change types (the edition entries); `PlannedOperation`, `patch_backend` and any edition (their own entries); block lowering, the manifest and `render_tree` (later entries of this milestone); any walker that reads files.

Entries that write `crates/vibe-dialect/src/lib.rs`, `crates/vibe-dialect/src/recipe.rs`, `crates/vibe-dialect/src/registry.rs` or `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml` run one after another.
