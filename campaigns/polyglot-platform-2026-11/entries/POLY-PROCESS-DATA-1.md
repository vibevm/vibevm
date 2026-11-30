# POLY-PROCESS-DATA-1

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe_dialect::edition_process("openspec", "2.2")` gives the process `spec-driven` (proposal; specs needing proposal; design needing proposal; tasks needing specs and design), `edition_process("speckit", "1.4")` gives `core` (spec; plan needing spec; tasks needing plan), `vibe_dialect::native_process(documents)` gives `native` (intent, acceptance, delta, work) with the literal patterns of the `change.toml` rows of each role, and `FilePattern::matches` tells whether a path of a change directory matches a literal or a tree pattern.

**Write.** `crates/vibe-dialect/src/process.rs` (new), `crates/vibe-dialect/src/lib.rs`, `crates/vibe-dialect/tests/standard_processes.rs` (new), `vibevm/vibespecs/common/PROP-084-process-status.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-dialect --test standard_processes`

**Depends on.** POLY-DIALECT-CRATE

**Read first.**
- `crates/vibe-dialect/src/lib.rs` (exists once POLY-DIALECT-CRATE is done): the `pub mod` and `pub use` lines (each later entry adds one of each)
- `crates/vibe-dialect/src/recipe.rs` (POLY-DIALECT-CRATE): the doc-comment, derive and `#[spec]` style of the public types
- `crates/vibe-core/src/manifest/change/mod.rs`: `ChangeDocumentRole` (`Intent`, `Refinement`, `Acceptance`, `Work`, `Closure`; derives `Copy`), `ChangeDocument { role, path, normative, input }`
- `vibevm/vibespecs/common/PROP-084-process-status.xml`: sections 2 and 3 (PROCESS-DEFINITION, PATTERN-FORMS, PROCESS-IS-EDITION-DATA, NATIVE-STANDARD-PROCESS, OPENSPEC-STANDARD-PROCESS, SPECKIT-STANDARD-PROCESS)

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-084#PROCESS-DEFINITION, #PROCESS-IS-EDITION-DATA, #NATIVE-STANDARD-PROCESS, #OPENSPEC-STANDARD-PROCESS, #SPECKIT-STANDARD-PROCESS, and the pure half of #PATTERN-FORMS (all under spec://org.vibevm.core/vibevm/common/PROP-084). Status: the first five become impl/done in this entry (step 5). PATTERN-FORMS stays spec/done: regular files, symbolic links and the change directory are POLY-PROCESS-STATUS-1.

**Decisions already made.**
- An artifact has exactly the three members of PROCESS-DEFINITION (`id`, `patterns`, `needs`) and a pattern has exactly the two forms of PATTERN-FORMS. The native process is therefore not a constant: `native_process` builds it from the `[[documents]]` rows of a `change.toml`, as NATIVE-STANDARD-PROCESS says; rows with the role `refinement` or `closure` give no artifact. The two edition processes are fixed values. Every list keeps definition order. A process has no version (PROCESS-IS-EDITION-DATA): it changes only with its edition.
- `crates/vibe-dialect/src/process.rs`, exactly:
  ````rust
  //! The standard processes of PROP-084: per dialect edition one named, ordered
  //! list of artifacts, and one for the native form, compiled in as data.

  specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-084#PROCESS-IS-EDITION-DATA");

  use specmark::spec;
  use vibe_core::manifest::change::{ChangeDocument, ChangeDocumentRole};

  /// One file pattern of an artifact, relative to the change directory
  /// (PROP-084 ##PATTERN-FORMS).
  ///
  /// ```
  /// use vibe_dialect::FilePattern;
  /// let specs = FilePattern::Tree { directory: "specs".into(), extension: "md".into() };
  /// assert!(specs.matches("specs/session/spec.md"));
  /// assert!(!specs.matches("specs/.draft/spec.md"));
  /// assert!(FilePattern::Literal("proposal.md".into()).matches("proposal.md"));
  /// ```
  #[derive(Debug, Clone, PartialEq, Eq)]
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-084#PATTERN-FORMS")]
  pub enum FilePattern {
      /// A relative path with `/` and without `*`.
      Literal(String),
      /// `<directory>/**/*.<extension>`: every file at any depth below
      /// `directory` whose name ends with `.<extension>`.
      Tree { directory: String, extension: String },
  }

  impl FilePattern {
      /// Whether the file `path`, relative to the change directory and
      /// `/`-separated, matches. A path with a segment that begins with `.`
      /// never matches a tree pattern.
      #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-084#PATTERN-FORMS")]
      pub fn matches(&self, path: &str) -> bool {
          match self {
              FilePattern::Literal(literal) => path == literal,
              FilePattern::Tree { directory, extension } => {
                  let suffix = format!(".{extension}");
                  path.strip_prefix(directory.as_str())
                      .and_then(|rest| rest.strip_prefix('/'))
                      .is_some_and(|rest| {
                          rest.split('/')
                              .all(|segment| !segment.is_empty() && !segment.starts_with('.'))
                              && rest.ends_with(&suffix)
                      })
              }
          }
      }
  }

  /// One part of a change (PROP-084 ##PROCESS-DEFINITION): its id, the
  /// patterns of its files and the ids of the artifacts it needs, in
  /// definition order.
  #[derive(Debug, Clone, PartialEq, Eq)]
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-084#PROCESS-DEFINITION")]
  pub struct Artifact {
      pub id: &'static str,
      pub patterns: Vec<FilePattern>,
      pub needs: Vec<&'static str>,
  }

  /// A named, ordered list of artifacts (PROP-084 ##PROCESS-DEFINITION).
  #[derive(Debug, Clone, PartialEq, Eq)]
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-084#PROCESS-DEFINITION")]
  pub struct Process {
      pub name: &'static str,
      pub artifacts: Vec<Artifact>,
  }

  fn literal(path: &str) -> FilePattern {
      FilePattern::Literal(path.to_string())
  }

  fn artifact(id: &'static str, patterns: Vec<FilePattern>, needs: &[&'static str]) -> Artifact {
      Artifact {
          id,
          patterns,
          needs: needs.to_vec(),
      }
  }

  /// The standard process of a dialect edition: `spec-driven` for
  /// `openspec/2.2`, `core` for `speckit/1.4`, `None` for every other pair.
  ///
  /// ```
  /// let process = vibe_dialect::edition_process("speckit", "1.4").unwrap();
  /// assert_eq!(process.name, "core");
  /// assert!(vibe_dialect::edition_process("openspec", "9.9").is_none());
  /// ```
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-084#OPENSPEC-STANDARD-PROCESS")]
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-084#SPECKIT-STANDARD-PROCESS")]
  pub fn edition_process(dialect: &str, edition: &str) -> Option<Process> {
      match (dialect, edition) {
          ("openspec", "2.2") => Some(Process {
              name: "spec-driven",
              artifacts: vec![
                  artifact("proposal", vec![literal("proposal.md")], &[]),
                  artifact(
                      "specs",
                      vec![FilePattern::Tree {
                          directory: "specs".to_string(),
                          extension: "md".to_string(),
                      }],
                      &["proposal"],
                  ),
                  artifact("design", vec![literal("design.md")], &["proposal"]),
                  artifact("tasks", vec![literal("tasks.md")], &["specs", "design"]),
              ],
          }),
          ("speckit", "1.4") => Some(Process {
              name: "core",
              artifacts: vec![
                  artifact("spec", vec![literal("spec.md")], &[]),
                  artifact("plan", vec![literal("plan.md")], &["spec"]),
                  artifact("tasks", vec![literal("tasks.md")], &["plan"]),
              ],
          }),
          _ => None,
      }
  }

  /// The standard process `native` of a native change, whose `intent`,
  /// `acceptance` and `work` patterns are the paths of the `change.toml`
  /// rows with that role.
  ///
  /// ```
  /// let process = vibe_dialect::native_process(&[]);
  /// assert_eq!(process.name, "native");
  /// assert_eq!(process.artifacts.len(), 4);
  /// ```
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-084#NATIVE-STANDARD-PROCESS")]
  pub fn native_process(documents: &[ChangeDocument]) -> Process {
      let of = |role: ChangeDocumentRole| -> Vec<FilePattern> {
          documents
              .iter()
              .filter(|document| document.role == role)
              .map(|document| literal(&document.path))
              .collect()
      };
      Process {
          name: "native",
          artifacts: vec![
              artifact("intent", of(ChangeDocumentRole::Intent), &[]),
              artifact("acceptance", of(ChangeDocumentRole::Acceptance), &[]),
              artifact("delta", vec![literal("delta.toml")], &["intent", "acceptance"]),
              artifact("work", of(ChangeDocumentRole::Work), &["intent", "acceptance"]),
          ],
      }
  }
  ````
- `crates/vibe-dialect/src/lib.rs` gains `pub mod process;` beside the other `pub mod` lines and `pub use process::{Artifact, FilePattern, Process, edition_process, native_process};` beside the other `pub use` lines.
- Gates: vibe-dialect is gated: no `unwrap`/`expect` in production code; every public item carries a compiled doctest or is a plain data type (both types above; the enum and the functions carry doctests); every file starts with `specmark::scope!`; no `std::fs`, `std::env`, `std::net`, `std::process` (DIALECT-CRATE: the name `process` of this module is not `std::process`). File budget: `process.rs` is about 150 lines. `cargo clippy -p vibe-dialect --all-targets -- -D warnings` must pass. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Create `process.rs` as given and extend `lib.rs`.
2. Create `crates/vibe-dialect/tests/standard_processes.rs`:
   ```rust
   //! The standard processes of PROP-084 as data: native, spec-driven and core.

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-084#PROCESS-IS-EDITION-DATA");

   use vibe_core::manifest::change::{ChangeDocument, ChangeDocumentRole};
   use vibe_dialect::{FilePattern, Process, edition_process, native_process};

   type Shape = Vec<(&'static str, Vec<FilePattern>, Vec<&'static str>)>;

   fn shape(process: &Process) -> Shape {
       process
           .artifacts
           .iter()
           .map(|artifact| (artifact.id, artifact.patterns.clone(), artifact.needs.clone()))
           .collect()
   }

   fn literal(path: &str) -> FilePattern {
       FilePattern::Literal(path.to_string())
   }

   fn document(role: ChangeDocumentRole, path: &str) -> ChangeDocument {
       ChangeDocument {
           role,
           path: path.to_string(),
           normative: true,
           input: true,
       }
   }

   fn documents() -> Vec<ChangeDocument> {
       vec![
           document(ChangeDocumentRole::Intent, "intent.md"),
           document(ChangeDocumentRole::Acceptance, "acceptance.md"),
           document(ChangeDocumentRole::Refinement, "design.md"),
           document(ChangeDocumentRole::Work, "work/a.toml"),
           document(ChangeDocumentRole::Work, "work/b.toml"),
           document(ChangeDocumentRole::Closure, "closure.md"),
       ]
   }
   ```
3. Tests in that file:
   - `spec_driven_and_core_are_the_edition_processes`: `edition_process("openspec", "2.2").unwrap()` has `name == "spec-driven"` and `shape(..) == vec![("proposal", vec![literal("proposal.md")], vec![]), ("specs", vec![FilePattern::Tree { directory: "specs".into(), extension: "md".into() }], vec!["proposal"]), ("design", vec![literal("design.md")], vec!["proposal"]), ("tasks", vec![literal("tasks.md")], vec!["specs", "design"])]`; `edition_process("speckit", "1.4").unwrap()` has `name == "core"` and `shape(..) == vec![("spec", vec![literal("spec.md")], vec![]), ("plan", vec![literal("plan.md")], vec!["spec"]), ("tasks", vec![literal("tasks.md")], vec!["plan"])]`; `edition_process("openspec", "9.9")`, `edition_process("speckit", "1.5")` and `edition_process("native", "1.0")` are `None`.
   - `the_native_process_takes_its_patterns_from_the_roles`: `native_process(&documents())` has `name == "native"` and `shape(..) == vec![("intent", vec![literal("intent.md")], vec![]), ("acceptance", vec![literal("acceptance.md")], vec![]), ("delta", vec![literal("delta.toml")], vec!["intent", "acceptance"]), ("work", vec![literal("work/a.toml"), literal("work/b.toml")], vec!["intent", "acceptance"])]`; `native_process(&[])` has the same four ids, `delta` keeps its pattern and the other three have no pattern.
   - `patterns_match_a_literal_path_or_files_below_a_directory`: for `FilePattern::Tree { directory: "specs".into(), extension: "md".into() }`, `matches` is true for `specs/session/spec.md`, `specs/session.md`, `specs/a/b/c.md`, and false for `specs/x.txt`, `specs`, `specs/`, `spec.md`, `specs/.hidden/x.md`, `specs/.x.md`, `other/specs/x.md`, `specsx/a.md`; `literal("proposal.md").matches("proposal.md")` is true and `literal("proposal.md").matches("specs/proposal.md")` is false.
   - `every_process_is_an_acyclic_list`: for each of `edition_process("openspec", "2.2").unwrap()`, `edition_process("speckit", "1.4").unwrap()` and `native_process(&documents())`: no two artifacts share an id, and every id in the `needs` of an artifact is the id of an artifact that stands before it in the list (so every need names an artifact of the process and the relation has no cycle).
4. Run the check, then `cargo test -p vibe-dialect --doc`, `cargo fmt --all` and `cargo clippy -p vibe-dialect --all-targets -- -D warnings`.
5. In `vibevm/vibespecs/common/PROP-084-process-status.xml` change `status="spec/done"` to `status="impl/done"` in exactly these opening tags, each occurring once: `<PROCESS-DEFINITION fact="true" status="spec/done">`, `<PROCESS-IS-EDITION-DATA fact="true" status="spec/done">`, `<NATIVE-STANDARD-PROCESS fact="true" status="spec/done">`, `<OPENSPEC-STANDARD-PROCESS fact="true" status="spec/done">`, `<SPECKIT-STANDARD-PROCESS fact="true" status="spec/done">`. Change no other byte.

**Not in this entry.** Reading a change directory or a `change.toml`, artifact states, the schema of an OpenSpec change, `skip_specs` (all POLY-PROCESS-STATUS-1), a process file a project could write (PROP-084 PROCESS-AUTHORED-FILES), and gates or steps.

Entries that write `crates/vibe-dialect/src/lib.rs` or `vibevm/vibespecs/common/PROP-084-process-status.xml` run one after another.
