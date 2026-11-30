# POLY-SPECKIT-SPEC-1

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe_dialect::recipe("speckit", "1.4")` returns the recipe `speckit/1.4#1` with the area `specs/` plus `.specify/memory/constitution.md`; lowering a source tree with it gives one change per feature directory with a valid name, sorted, in space `change`, and reports every file of the area it does not lower: a stray file in `specs/`, a non-Markdown file, a file that is not UTF-8, every file of a refused feature name, a refused document path and a document path that equals an earlier one without regard to letter case.

**Write.** `crates/vibe-dialect/src/speckit/mod.rs`, `crates/vibe-dialect/src/speckit/rules.rs`, `crates/vibe-dialect/src/registry.rs`, `crates/vibe-dialect/tests/speckit_discovery.rs` (new), `vibevm/vibespecs/common/PROP-083-speckit-dialect.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-dialect --test speckit_discovery`

**Depends on.** POLY-SPECKIT-LEX-1, POLY-DIALECT-CRATE

**Read first.**
- `crates/vibe-dialect/src/speckit/mod.rs` and `rules.rs` (written by POLY-SPECKIT-LEX-1): the module list and the private helper `make`.
- `crates/vibe-dialect/src/recipe.rs` (exists once POLY-DIALECT-CRATE is done): `LoweringRecipe`, `RecipeId`, `Space`, `SourceTree`, `SourceFile`, `Lowered` (derives `Default`), `LoweredChange` (POLY-DIALECT-CRATE-2 gives it all seven fields: `name`, `space`, `directory`, `operations`, `questions`, `work_items`, `roles`), `AreaPath`, `in_area`.
- `crates/vibe-dialect/src/registry.rs` (exists once POLY-DIALECT-CRATE is done): `fn editions() -> Vec<(&'static dyn LoweringRecipe, &'static [AreaPath])>` (`vec![]`, or the tuple of `openspec/2.2` when POLY-OPENSPEC-BASELINE-3 landed), `recipe`, `recipes`, `area`.
- `crates/vibe-dialect/src/diagnostic.rs`: `Diagnostic`, `Severity`, `UNSUPPORTED_CONSTRUCT`, `sort_diagnostics`.
- `crates/vibe-dialect/tests/recipe_contract.rs`: `the_registry_answers_only_for_its_editions`, which must stay green.
- `vibevm/vibespecs/common/PROP-083-speckit-dialect.xml` sections `<edition>` and `<layout>`, and RULE-NOT-UTF8, RULE-STRAY-FILE, RULE-NON-MARKDOWN-FILE, RULE-FEATURE-NAME-REFUSED of `<rules>`.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-083#EDITION-IDENTITY`, `#FEATURE-DISCOVERY`, `#FEATURE-NAME`, `#FEATURE-POINTER-IGNORED`, `#RULE-NOT-UTF8`, `#RULE-STRAY-FILE`, `#RULE-NON-MARKDOWN-FILE`, `#RULE-FEATURE-NAME-REFUSED` (all of PROP-083), and the discovery halves of `#DECLARED-DIRECTORY-LAYOUT`, `#FEATURE-IS-A-CHANGE-SPACE`, `#FEATURE-FILES` and `#FEATURE-DOCUMENT-PATHS`. Status: EDITION-IDENTITY, FEATURE-DISCOVERY, FEATURE-NAME, FEATURE-POINTER-IGNORED, RULE-NOT-UTF8, RULE-STRAY-FILE, RULE-NON-MARKDOWN-FILE and RULE-FEATURE-NAME-REFUSED become impl/done in this entry (step 6).

**Decisions already made.**
- The check before and after the work: today `vibe-dialect` has no test target `speckit_discovery`, so cargo fails and the wrapper exits non-zero. After the work four tests run and pass.
- The rules, restated. The area is every path below `specs/` and the path `.specify/memory/constitution.md`; a file outside it is ignored without a diagnostic (`.specify/feature.json`, `.specify/init-options.json` and `src/` are never read). A file directly in `specs/` gets the Info diagnostic of RULE-STRAY-FILE. `specs/<name>/<rest>` belongs to the feature `<name>`; a name outside `^[0-9A-Za-z][0-9A-Za-z_-]*$` (for example `café` or `.hidden`) gives no change and every one of its files gets the Info diagnostic of RULE-FEATURE-NAME-REFUSED and no other. Every valid feature gives one `LoweredChange` with `name` the feature name, `space` `Change`, `directory` `specs/<name>` and every vector empty, also when none of its files is lowered. A file whose name does not end with `.md` gets the Info diagnostic of RULE-NON-MARKDOWN-FILE; a Markdown file that is not UTF-8 gets the Error diagnostic of RULE-NOT-UTF8. The document path of a file below `specs/` is its path below `specs/` without `.md`; the constitution's is `constitution`. A document path is admitted when every `/`-separated segment is non-empty, starts with an ASCII letter or digit and continues with ASCII letters, digits, `.`, `_` and `-`, and the last segment is not `PROP-` or `FEAT-` followed by one or more digits and `-` (PROP-079); otherwise the file gets a Warning (FEATURE-DOCUMENT-PATHS). Of two admitted files whose document paths are equal when ASCII letters are compared without regard to case, the one whose source path comes first in byte order keeps its document and the other gets an Error (PROP-081 #LOWERED-DOCUMENT). Every one of these diagnostics has code `unsupported-construct`, the source file as `file` and no line.
- Two message texts are decided here, because PROP-079 and PROP-081 give none: the refused document path is ``file `{file}` gives the document path `{path}`, which PROP-079 does not admit; it is not lowered``, and the collision is ``file `{file}` gives the document path `{path}`, which equals `{first_path}` of file `{first_file}` when letter case is ignored; it is not lowered``.
- This entry lowers no document: `documents` stays empty until POLY-SPECKIT-SPEC-2 (`spec.md`), POLY-SPECKIT-OTHER-1 (plain documents) and POLY-SPECKIT-CONSTITUTION-1 use the admitted files. The tests below hold unchanged after those entries, because every admitted file in them lowers without a diagnostic.
- The recipe is `pub struct SpecKit14;` in `speckit/mod.rs` (the name follows `OpenSpec22` of the OpenSpec edition). `registry.rs` gains `static SPECKIT_1_4: crate::speckit::SpecKit14 = crate::speckit::SpecKit14;` and the tuple `(&SPECKIT_1_4 as &'static dyn LoweringRecipe, crate::speckit::AREA)` in the `vec!` that `editions()` returns, beside the `openspec/2.2` tuple when that one is present (`recipes()` keeps its own sorting).
- `feature_change` builds `LoweredChange` with all seven fields as given in step 1: `name`, `space: Space::Change`, `directory`, and `operations`, `questions`, `work_items` and `roles` as `Vec::new()`. Planner decision of 2026-11-30: the change types and every field of `LoweredChange` are created by POLY-DIALECT-CRATE-2; the Spec Kit entries only fill `questions` (POLY-SPECKIT-QUESTIONS-1) and `work_items` (POLY-SPECKIT-TASKS-1) and never add a type or a field. Diagnostics are ordered with `crate::diagnostic::sort_diagnostics`.
- Gates the focused check does not run: gated crate, so no `unwrap`/`expect` in production code (`unwrap_or_default` is allowed); new public items are not items of `lib.rs`, so no doctest is due; the new test file starts with `specmark::scope!`. File budget 600: `mod.rs` ends near 190 lines, `rules.rs` near 110. Run `cargo test -p vibe-dialect` (the test `recipe_contract` must stay green), `cargo fmt --all`, `cargo clippy -p vibe-dialect --all-targets -- -D warnings`. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Replace `crates/vibe-dialect/src/speckit/mod.rs` with exactly this text (it keeps the two modules and the test module of POLY-SPECKIT-LEX-1):
   ```rust
   //! The edition `speckit/1.4` of the dialect `speckit` (PROP-083): the files
   //! of a Spec Kit project read as lowered documents, lowered changes and
   //! diagnostics. The edition owns its lexer; no other edition uses it
   //! (PROP-081 #EDITION-ADDRESS-IMMUTABILITY).
   //!
   //! The declared directory holds `specs/` and `.specify/`. Every directory
   //! `specs/<feature>/` is one feature and one change; the constitution is in
   //! force. A path outside this area is no file of the dialect: it changes
   //! nothing and gets no diagnostic.

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#EDITION-IDENTITY");

   pub mod lex;
   pub mod rules;

   #[cfg(test)]
   mod lex_tests;

   use std::collections::BTreeMap;

   use specmark::spec;

   use crate::diagnostic::{Diagnostic, sort_diagnostics};
   use crate::recipe::{
       AreaPath, Lowered, LoweredChange, LoweringRecipe, RecipeId, SourceFile, SourceTree, Space,
       in_area,
   };

   /// The constitution, relative to the declared directory.
   pub const CONSTITUTION: &str = ".specify/memory/constitution.md";

   /// The area of the edition (PROP-081 #EDITION-AREA, PROP-083 #DECLARED-DIRECTORY-LAYOUT).
   pub const AREA: &[AreaPath] = &[AreaPath::Under("specs"), AreaPath::File(CONSTITUTION)];

   /// The recipe of the edition `speckit/1.4`, revision 1.
   #[derive(Debug, Clone, Copy, PartialEq, Eq)]
   #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-083#EDITION-IDENTITY")]
   pub struct SpecKit14;

   impl LoweringRecipe for SpecKit14 {
       fn id(&self) -> RecipeId {
           RecipeId {
               dialect: "speckit",
               edition: "1.4",
               revision: 1,
           }
       }

       fn lower(&self, input: &SourceTree) -> Lowered {
           lower(input)
       }
   }

   /// Where a path of the area lies (#DECLARED-DIRECTORY-LAYOUT).
   enum Place<'a> {
       /// Directly in `specs/`.
       Stray,
       /// Below `specs/<name>/`.
       Feature(&'a str),
       /// The constitution.
       Constitution,
   }

   fn place(path: &str) -> Place<'_> {
       match path.strip_prefix("specs/").and_then(|below| below.split_once('/')) {
           Some((name, _)) => Place::Feature(name),
           None if path == CONSTITUTION => Place::Constitution,
           None => Place::Stray,
       }
   }

   /// A file that passed every file rule: its source path and its document path.
   struct Admitted<'a> {
       source: &'a str,
       path: String,
   }

   /// Lower one source tree (PROP-083 sections 2 to 10).
   #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-083#FEATURE-DISCOVERY")]
   fn lower(input: &SourceTree) -> Lowered {
       let mut files: Vec<&SourceFile> = input
           .files
           .iter()
           .filter(|file| in_area(AREA, &file.path))
           .collect();
       files.sort_by(|a, b| a.path.cmp(&b.path).then_with(|| a.bytes.cmp(&b.bytes)));
       files.dedup_by(|later, earlier| later.path == earlier.path);
       let mut changes: BTreeMap<String, LoweredChange> = BTreeMap::new();
       let mut admitted: Vec<Admitted<'_>> = Vec::new();
       let mut diagnostics: Vec<Diagnostic> = Vec::new();
       for file in files {
           let feature = match place(&file.path) {
               Place::Stray => {
                   diagnostics.push(rules::stray_file(&file.path));
                   continue;
               }
               Place::Feature(name) if !is_feature_name(name) => {
                   diagnostics.push(rules::feature_name_refused(&file.path, name));
                   continue;
               }
               Place::Feature(name) => {
                   changes
                       .entry(name.to_string())
                       .or_insert_with(|| feature_change(name));
                   Some(name)
               }
               Place::Constitution => None,
           };
           if let Some(found) = admit(file, feature, &mut diagnostics) {
               admitted.push(found);
           }
       }
       settle_collisions(&admitted, &mut diagnostics);
       sort_diagnostics(&mut diagnostics);
       Lowered {
           documents: Vec::new(),
           changes: changes.into_values().collect(),
           diagnostics,
       }
   }

   /// The file rules for one file of the area: Markdown only
   /// (#RULE-NON-MARKDOWN-FILE), UTF-8 only (#RULE-NOT-UTF8), a document path
   /// PROP-079 admits (#FEATURE-DOCUMENT-PATHS).
   fn admit<'a>(
       file: &'a SourceFile,
       feature: Option<&'a str>,
       diagnostics: &mut Vec<Diagnostic>,
   ) -> Option<Admitted<'a>> {
       if !file.path.ends_with(".md") {
           diagnostics.push(rules::non_markdown_file(&file.path));
           return None;
       }
       if std::str::from_utf8(&file.bytes).is_err() {
           diagnostics.push(rules::not_utf8(&file.path));
           return None;
       }
       let path = match feature {
           Some(_) => file
               .path
               .strip_prefix("specs/")
               .and_then(|below| below.strip_suffix(".md"))
               .unwrap_or_default()
               .to_string(),
           None => "constitution".to_string(),
       };
       if !is_document_path(&path) {
           diagnostics.push(rules::document_path_refused(&file.path, &path));
           return None;
       }
       Some(Admitted {
           source: &file.path,
           path,
       })
   }

   /// PROP-081 #LOWERED-DOCUMENT: of the admitted files whose document paths are
   /// equal when ASCII letters are compared without regard to case, the first in
   /// byte order of its source path keeps its document; each other one is
   /// reported. `admitted` is in byte order of the source paths.
   fn settle_collisions(admitted: &[Admitted<'_>], diagnostics: &mut Vec<Diagnostic>) {
       for (index, file) in admitted.iter().enumerate() {
           let first = admitted
               .iter()
               .take(index)
               .find(|earlier| earlier.path.eq_ignore_ascii_case(&file.path));
           if let Some(first) = first {
               diagnostics.push(rules::path_collision(
                   file.source,
                   &file.path,
                   first.source,
                   &first.path,
               ));
           }
       }
   }

   /// #FEATURE-NAME: `^[0-9A-Za-z][0-9A-Za-z_-]*$`.
   fn is_feature_name(name: &str) -> bool {
       let mut chars = name.chars();
       chars.next().is_some_and(|first| first.is_ascii_alphanumeric())
           && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
   }

   /// PROP-079 #LOWERED-DOCUMENT-PATH and #LOWERED-DOCUMENT-PATH-REFUSED-SEGMENTS.
   fn is_document_path(path: &str) -> bool {
       let segment_ok = |segment: &str| {
           let mut chars = segment.chars();
           chars.next().is_some_and(|first| first.is_ascii_alphanumeric())
               && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
       };
       let last = path.rsplit('/').next().unwrap_or(path);
       path.split('/').all(segment_ok) && !routed_name(last)
   }

   /// A last segment the address router shortens: `PROP-` or `FEAT-`, one or
   /// more ASCII digits, then `-`.
   fn routed_name(segment: &str) -> bool {
       ["PROP-", "FEAT-"].iter().any(|prefix| {
           segment.strip_prefix(prefix).is_some_and(|rest| {
               let digits = rest.chars().take_while(char::is_ascii_digit).count();
               digits > 0 && rest.get(digits..).is_some_and(|after| after.starts_with('-'))
           })
       })
   }

   /// The change of a feature (#FEATURE-IS-A-CHANGE-SPACE): named after the
   /// feature, in space `change`, with no operation, question, work item or
   /// role file yet.
   fn feature_change(name: &str) -> LoweredChange {
       LoweredChange {
           name: name.to_string(),
           space: Space::Change,
           directory: format!("specs/{name}"),
           operations: Vec::new(),
           questions: Vec::new(),
           work_items: Vec::new(),
           roles: Vec::new(),
       }
   }
   ```
2. Append to `crates/vibe-dialect/src/speckit/rules.rs`:
   ```rust
   /// #RULE-NOT-UTF8: a file the edition would lower is not valid UTF-8.
   pub fn not_utf8(file: &str) -> Diagnostic {
       make(
           Severity::Error,
           codes::UNSUPPORTED_CONSTRUCT,
           file,
           None,
           format!("file `{file}` is not valid UTF-8; it is not lowered"),
       )
   }

   /// #RULE-STRAY-FILE: a file directly in `specs/`.
   pub fn stray_file(file: &str) -> Diagnostic {
       make(
           Severity::Info,
           codes::UNSUPPORTED_CONSTRUCT,
           file,
           None,
           format!("file `{file}` lies directly in `specs/` and belongs to no feature; it is not lowered"),
       )
   }

   /// #RULE-NON-MARKDOWN-FILE: a file of a feature whose name does not end with `.md`.
   pub fn non_markdown_file(file: &str) -> Diagnostic {
       make(
           Severity::Info,
           codes::UNSUPPORTED_CONSTRUCT,
           file,
           None,
           format!("file `{file}` is not Markdown; it is not lowered"),
       )
   }

   /// #RULE-FEATURE-NAME-REFUSED: a file below `specs/<name>/` with a refused name.
   pub fn feature_name_refused(file: &str, name: &str) -> Diagnostic {
       make(
           Severity::Info,
           codes::UNSUPPORTED_CONSTRUCT,
           file,
           None,
           format!("file `{file}` lies in `specs/{name}`, whose name is outside `[0-9A-Za-z][0-9A-Za-z_-]*`; it is not lowered"),
       )
   }

   /// #FEATURE-DOCUMENT-PATHS: PROP-079 refuses the document path of a file.
   pub fn document_path_refused(file: &str, path: &str) -> Diagnostic {
       make(
           Severity::Warning,
           codes::UNSUPPORTED_CONSTRUCT,
           file,
           None,
           format!("file `{file}` gives the document path `{path}`, which PROP-079 does not admit; it is not lowered"),
       )
   }

   /// PROP-081 #LOWERED-DOCUMENT: a document path equal to an earlier one
   /// without regard to letter case.
   pub fn path_collision(file: &str, path: &str, first_file: &str, first_path: &str) -> Diagnostic {
       make(
           Severity::Error,
           codes::UNSUPPORTED_CONSTRUCT,
           file,
           None,
           format!("file `{file}` gives the document path `{path}`, which equals `{first_path}` of file `{first_file}` when letter case is ignored; it is not lowered"),
       )
   }
   ```
3. In `crates/vibe-dialect/src/registry.rs` add the static and the tuple as decided.
4. Create `crates/vibe-dialect/tests/speckit_discovery.rs` with exactly this text:
   ```rust
   //! The recipe speckit/1.4 is registered, finds the features of a source tree
   //! and reports the files of its area it does not lower (PROP-083 section 2).

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#FEATURE-DISCOVERY");

   use vibe_dialect::{
       AreaPath, Diagnostic, Lowered, LoweringRecipe, RecipeId, Severity, SourceFile, SourceTree,
       Space, area, recipe, recipes,
   };

   const TREE: &[(&str, &[u8])] = &[
       ("README.md", b"# Project\n"),
       ("src/main.rs", b"fn main() {}\n"),
       (".specify/feature.json", b"{\"feature_directory\": \"specs/010-b\"}\n"),
       (".specify/init-options.json", b"{}\n"),
       (".specify/memory/constitution.md", b"\xff\xfe# Constitution\n"),
       ("specs/README.md", b"# Specs\n"),
       ("specs/010-b/spec.md", b"# Feature Specification: B\n"),
       ("specs/002-a/plan.md", b"# Plan\n"),
       ("specs/002-a/Plan.md", b"# Plan\n"),
       ("specs/002-a/contracts/api.yaml", b"openapi: 3.0.0\n"),
       ("specs/002-a/notes.md", b"\xc3\x28\n"),
       ("specs/002-a/_draft.md", b"# Draft\n"),
       ("specs/002-a/PROP-001-x.md", b"# X\n"),
       ("specs/003-c/openapi.yaml", b"x: 1\n"),
       ("specs/caf\u{e9}/spec.md", b"# Cafe\n"),
       ("specs/.hidden/spec.md", b"# Hidden\n"),
   ];

   fn lower(files: &[(&str, &[u8])]) -> Lowered {
       let tree = SourceTree {
           files: files
               .iter()
               .map(|(path, bytes)| SourceFile {
                   path: (*path).to_string(),
                   bytes: bytes.to_vec(),
               })
               .collect(),
       };
       recipe("speckit", "1.4").expect("speckit/1.4 is registered").lower(&tree)
   }

   fn reported(severity: Severity, file: &str, message: &str) -> Diagnostic {
       Diagnostic {
           severity,
           code: "unsupported-construct",
           message: message.to_string(),
           file: Some(file.to_string()),
           start_line: None,
           end_line: None,
           address: None,
           fix: None,
       }
   }

   #[test]
   fn speckit_1_4_is_registered_with_its_area() {
       let speckit = recipe("speckit", "1.4").expect("speckit/1.4 is registered");
       let id = RecipeId { dialect: "speckit", edition: "1.4", revision: 1 };
       assert_eq!(speckit.id(), id);
       assert_eq!(speckit.id().to_string(), "speckit/1.4#1");
       assert!(recipes().contains(&id));
       assert_eq!(
           area("speckit", "1.4"),
           Some(&[AreaPath::Under("specs"), AreaPath::File(".specify/memory/constitution.md")][..])
       );
       assert!(recipe("speckit", "1.4.0").is_none());
       assert_eq!(lower(&[]), Lowered::default());
   }

   #[test]
   fn every_feature_with_a_valid_name_gives_one_change() {
       let lowered = lower(TREE);
       let changes: Vec<(&str, Space, &str)> = lowered
           .changes
           .iter()
           .map(|change| (change.name.as_str(), change.space, change.directory.as_str()))
           .collect();
       assert_eq!(
           changes,
           vec![
               ("002-a", Space::Change, "specs/002-a"),
               ("003-c", Space::Change, "specs/003-c"),
               ("010-b", Space::Change, "specs/010-b"),
           ]
       );
       assert!(lowered.changes.iter().all(|change| change.roles.is_empty()));
   }

   #[test]
   fn files_of_the_area_that_are_not_lowered_are_reported() {
       assert_eq!(
           lower(TREE).diagnostics,
           vec![
               reported(Severity::Error, ".specify/memory/constitution.md", "file `.specify/memory/constitution.md` is not valid UTF-8; it is not lowered"),
               reported(Severity::Info, "specs/.hidden/spec.md", "file `specs/.hidden/spec.md` lies in `specs/.hidden`, whose name is outside `[0-9A-Za-z][0-9A-Za-z_-]*`; it is not lowered"),
               reported(Severity::Warning, "specs/002-a/PROP-001-x.md", "file `specs/002-a/PROP-001-x.md` gives the document path `002-a/PROP-001-x`, which PROP-079 does not admit; it is not lowered"),
               reported(Severity::Warning, "specs/002-a/_draft.md", "file `specs/002-a/_draft.md` gives the document path `002-a/_draft`, which PROP-079 does not admit; it is not lowered"),
               reported(Severity::Info, "specs/002-a/contracts/api.yaml", "file `specs/002-a/contracts/api.yaml` is not Markdown; it is not lowered"),
               reported(Severity::Error, "specs/002-a/notes.md", "file `specs/002-a/notes.md` is not valid UTF-8; it is not lowered"),
               reported(Severity::Error, "specs/002-a/plan.md", "file `specs/002-a/plan.md` gives the document path `002-a/plan`, which equals `002-a/Plan` of file `specs/002-a/Plan.md` when letter case is ignored; it is not lowered"),
               reported(Severity::Info, "specs/003-c/openapi.yaml", "file `specs/003-c/openapi.yaml` is not Markdown; it is not lowered"),
               reported(Severity::Info, "specs/README.md", "file `specs/README.md` lies directly in `specs/` and belongs to no feature; it is not lowered"),
               reported(Severity::Info, "specs/caf\u{e9}/spec.md", "file `specs/caf\u{e9}/spec.md` lies in `specs/caf\u{e9}`, whose name is outside `[0-9A-Za-z][0-9A-Za-z_-]*`; it is not lowered"),
           ]
       );
   }

   #[test]
   fn lowering_does_not_depend_on_the_order_of_the_files() {
       let mut reversed: Vec<(&str, &[u8])> = TREE.to_vec();
       reversed.reverse();
       assert_eq!(lower(TREE), lower(&reversed));
   }
   ```
5. Run the check (4 passed), then `cargo test -p vibe-dialect`, `cargo fmt --all`, `cargo clippy -p vibe-dialect --all-targets -- -D warnings`.
6. In `vibevm/vibespecs/common/PROP-083-speckit-dialect.xml` change `status="spec/done"` to `status="impl/done"` in exactly these opening tags (each occurs once): `<EDITION-IDENTITY fact="true" status="spec/done">`, `<FEATURE-DISCOVERY fact="true" status="spec/done">`, `<FEATURE-NAME fact="true" status="spec/done">`, `<FEATURE-POINTER-IGNORED fact="true" status="spec/done">`, `<RULE-NOT-UTF8 fact="true" status="spec/done">`, `<RULE-STRAY-FILE fact="true" status="spec/done">`, `<RULE-NON-MARKDOWN-FILE fact="true" status="spec/done">`, `<RULE-FEATURE-NAME-REFUSED fact="true" status="spec/done">`. Change no other byte. Commit the Write list together.

**Not in this entry.** Lowering any document (POLY-SPECKIT-SPEC-2 and later), questions and work items of a change (POLY-SPECKIT-QUESTIONS-1, POLY-SPECKIT-TASKS-1), a walker that reads files from disk, and any change to `recipe.rs` or `lib.rs`.

Entries that write `crates/vibe-dialect/src/speckit/mod.rs`, `crates/vibe-dialect/src/speckit/rules.rs`, `crates/vibe-dialect/src/registry.rs` or `vibevm/vibespecs/common/PROP-083-speckit-dialect.xml` run one after another.
