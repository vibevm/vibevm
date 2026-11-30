# POLY-SPECKIT-SPEC-5

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** In a lowered `spec.md` the heading lines `### Edge Cases` and `### Key Entities` (each with an optional note such as ` *(include if feature involves data)*`) and `## Assumptions` open the plain units `Edge_Cases`, `Key_Entities` and `Assumptions`: a key, an id by the `title` policy, a label and the whole heading text as title, no kind, and the line range of their section; a second heading of the same form in one file opens a section without an id and gives `duplicate-key`.

**Write.** `crates/vibe-dialect/src/speckit/lex.rs`, `crates/vibe-dialect/src/speckit/rules.rs`, `crates/vibe-dialect/src/speckit/spec.rs`, `crates/vibe-dialect/tests/speckit_plain_units.rs` (new), `vibevm/vibespecs/common/PROP-083-speckit-dialect.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-dialect --test speckit_plain_units`

**Depends on.** POLY-SPECKIT-SPEC-2, POLY-NAMES-CODEC

**Read first.**
- `crates/vibe-dialect/src/speckit/spec.rs` (POLY-SPECKIT-SPEC-2): the whole file; this entry replaces it.
- `crates/vibe-dialect/src/speckit/lex.rs` (POLY-SPECKIT-LEX-1): the `use` lines, `Line`, `Heading`.
- `crates/vibe-dialect/src/speckit/rules.rs` (POLY-SPECKIT-LEX-1 and POLY-SPECKIT-SPEC-1): the `use` lines, `make`.
- `crates/vibe-dialect/src/speckit/body.rs` (POLY-SPECKIT-SPEC-2): `UnitHead`, `BodyPlan`, `Assembled`, `assemble`.
- `crates/vibe-specdoc/src/names.rs` (POLY-NAMES-CODEC): `encode_title(key: &str) -> Result<String, NameError>`.
- `crates/vibe-dialect/tests/speckit_spec_outline.rs` (POLY-SPECKIT-SPEC-2): the test helpers to copy.
- `vibevm/vibespecs/common/PROP-083-speckit-dialect.xml`: KEY-ENTITIES-EDGE-CASES-ASSUMPTIONS, RULE-DUPLICATE-ID, REGEX-NOTATION.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-083#KEY-ENTITIES-EDGE-CASES-ASSUMPTIONS`, and in part `#RULE-DUPLICATE-ID` (plain units; the items, principles and task lines follow in their entries). Status: KEY-ENTITIES-EDGE-CASES-ASSUMPTIONS becomes impl/done in this entry (step 4).

**Decisions already made.**
- This entry was split from POLY-SPECKIT-SPEC-2 for size: that entry builds the document and its outline with `heads` all `None`; this one fills `heads` with the plain units.
- The check before and after the work: today `vibe-dialect` has no test target `speckit_plain_units`, so cargo fails and the wrapper exits non-zero. After the work one test runs and passes.
- The rules, restated. A level-3 heading line `^### Edge Cases( \*\([^)]*\)\*)?$` opens the unit with key `Edge Cases`, id `Edge_Cases`, label `speckit:edge-cases`; `^### Key Entities( \*\([^)]*\)\*)?$` the unit `Key Entities`/`Key_Entities`/`speckit:key-entities`; `^## Assumptions( \*\([^)]*\)\*)?$` the unit `Assumptions`/`Assumptions`/`speckit:assumptions`; the id is `encode_title(key)`, the title is the whole heading text, there is no kind and the `attrs` are empty. A unit's lines run from its heading line to the last line of its section that is neither blank nor a separator line (`body.rs` already does this). A second heading of the same form in one file opens a section without an id and gives the Error ``{key}` at line {line} repeats `{key}` of line {first}; only line {first} counts`` with code `duplicate-key` on that line. The body of a plain unit is ordinary text: its bullet lists stay lists, and an entity line such as `- **Session**: …` is no item.
- Decided here, PROP-083 against PROP-079: the plain unit `Edge_Cases` or `Key_Entities` keeps the id `encode_title(key)` also when it lies inside the unit `Assumptions` (PROP-083 KEY-ENTITIES-EDGE-CASES-ASSUMPTIONS names the id; PROP-079 #CHILD-UNIT-ID would prefix the parent id). The id is unique anyway, because a repeated key opens no unit.
- Patterns use the workspace crate `regex` (PROP-083 #REGEX-NOTATION writes every pattern in its syntax). `crates/vibe-dialect/Cargo.toml` already lists `regex.workspace = true` (POLY-DIALECT-CRATE-1 declares every dependency of the crate, planner decision of 2026-11-30), so this entry edits neither that file nor `Cargo.lock`. A pattern is a `static NAME: LazyLock<Option<Regex>> = LazyLock::new(|| pattern(r"..."));` of the module that uses it; `pattern` returns `None` only for a source that does not compile, which the tests would show, so production code needs no `unwrap`. `Keys` in `rules.rs` remembers the keys one file opened; the later entries use it for every unit and task id.
- Gates the focused check does not run: gated crate, no `unwrap`/`expect` in production code; `spec.rs` keeps its `specmark::scope!` and `lower_spec` its `#[spec]` edge; no item of `lib.rs` changes. File budget 600: `spec.rs` ends near 130 lines, `lex.rs` near 290, `rules.rs` near 135. Run `cargo test -p vibe-dialect` (the tests of POLY-SPECKIT-SPEC-2 stay green: their fixtures hold no plain unit heading), `cargo fmt --all`, `cargo clippy -p vibe-dialect --all-targets -- -D warnings`. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. In `speckit/lex.rs` add `use regex::Regex;` to the imports and append:
   ```rust
   /// A pattern of this edition (PROP-083 #REGEX-NOTATION). Every source is a
   /// literal of this edition; one that did not compile would match no line,
   /// and the tests of the edition would fail.
   pub fn pattern(source: &str) -> Option<Regex> {
       Regex::new(source).ok()
   }

   /// Whether `pattern` matches `text`.
   pub fn is_match(pattern: &Option<Regex>, text: &str) -> bool {
       pattern.as_ref().is_some_and(|compiled| compiled.is_match(text))
   }
   ```
   In `speckit/rules.rs` add the line `use std::collections::BTreeMap;` after the `use crate::diagnostic::…` line and append:
   ```rust
   /// The keys of the units that one file opened, each with the line that
   /// opened it (#RULE-DUPLICATE-ID).
   #[derive(Debug, Default)]
   pub struct Keys(BTreeMap<String, u32>);

   impl Keys {
       /// Claim `key` for the unit opened at `line`; a key claimed before gives
       /// back the line that claimed it first.
       pub fn claim(&mut self, key: &str, line: u32) -> Result<(), u32> {
           if let Some(first) = self.0.get(key) {
               return Err(*first);
           }
           self.0.insert(key.to_string(), line);
           Ok(())
       }
   }

   /// #RULE-DUPLICATE-ID: `key` at `line` repeats the key of line `first`.
   pub fn duplicate_key(file: &str, key: &str, line: u32, first: u32) -> Diagnostic {
       make(
           Severity::Error,
           codes::DUPLICATE_KEY,
           file,
           Some((line, line)),
           format!("`{key}` at line {line} repeats `{key}` of line {first}; only line {first} counts"),
       )
   }
   ```
2. Replace `crates/vibe-dialect/src/speckit/spec.rs` with exactly this text:
   ```rust
   //! The feature specification `spec.md` (PROP-083 section 4): the document
   //! `<feature>/spec` in space `change`, with its title, its preamble, the
   //! sections of its `##` and `###` headings and its units.

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#SPEC-DOCUMENT-PATH");

   use std::collections::BTreeMap;
   use std::sync::LazyLock;

   use regex::Regex;
   use specmark::spec;
   use vibe_specdoc::doc::{SpecDoc, Title};
   use vibe_specdoc::names::encode_title;

   use super::body::{Assembled, BodyPlan, UnitHead, assemble};
   use super::lex::{Heading, Lexed, Line, Outline, is_match, lex, pattern};
   use super::rules::{self, Keys};
   use crate::diagnostic::Diagnostic;
   use crate::recipe::{LoweredDocument, Space};

   static EDGE_CASES: LazyLock<Option<Regex>> =
       LazyLock::new(|| pattern(r"^### Edge Cases( \*\([^)]*\)\*)?$"));
   static KEY_ENTITIES: LazyLock<Option<Regex>> =
       LazyLock::new(|| pattern(r"^### Key Entities( \*\([^)]*\)\*)?$"));
   static ASSUMPTIONS: LazyLock<Option<Regex>> =
       LazyLock::new(|| pattern(r"^## Assumptions( \*\([^)]*\)\*)?$"));

   /// What lowering one `spec.md` gives.
   #[derive(Debug)]
   pub struct SpecLowering {
       pub document: LoweredDocument,
       pub diagnostics: Vec<Diagnostic>,
   }

   /// Lower `specs/<feature>/spec.md` (#SPEC-DOCUMENT-PATH): `source` is its
   /// path in the source tree and `path` its document path `<feature>/spec`.
   #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-083#SPEC-DOCUMENT-PATH")]
   pub fn lower_spec(feature: &str, source: &str, path: &str, text: &str) -> SpecLowering {
       let lexed = lex(source, text, Outline::Spec);
       let mut diagnostics = lexed.diagnostics.clone();
       let mut keys = Keys::default();
       let heads = heads(source, &lexed, &mut keys, &mut diagnostics);
       let plans = vec![BodyPlan::default(); lexed.headings.len() + 1];
       let Assembled {
           preamble,
           sections,
           units,
           diagnostics: found,
       } = assemble(source, &lexed, &heads, &plans);
       diagnostics.extend(found);
       let doc = SpecDoc {
           title: Some(Title {
               text: title(&lexed, feature),
               id: None,
           }),
           preamble,
           sections,
           ..SpecDoc::default()
       };
       SpecLowering {
           document: LoweredDocument {
               path: path.to_string(),
               space: Space::Change,
               change: Some(feature.to_string()),
               source: source.to_string(),
               doc,
               units,
           },
           diagnostics,
       }
   }

   /// #SPEC-TITLE: the title text without `Feature Specification: `, trimmed,
   /// or the feature name when the file has no title line.
   fn title(lexed: &Lexed, feature: &str) -> String {
       let text = lexed
           .title
           .and_then(|index| lexed.lines.get(index))
           .and_then(|line| line.text.strip_prefix("# "));
       match text {
           Some(text) => text
               .strip_prefix("Feature Specification: ")
               .unwrap_or(text)
               .trim()
               .to_string(),
           None => feature.to_string(),
       }
   }

   /// The unit each heading opens, if any.
   fn heads(
       source: &str,
       lexed: &Lexed,
       keys: &mut Keys,
       diagnostics: &mut Vec<Diagnostic>,
   ) -> Vec<Option<UnitHead>> {
       let mut heads = Vec::with_capacity(lexed.headings.len());
       for heading in &lexed.headings {
           let head = lexed
               .lines
               .get(heading.line)
               .and_then(|line| plain_unit(source, line, heading, keys, diagnostics));
           heads.push(head);
       }
       heads
   }

   /// #KEY-ENTITIES-EDGE-CASES-ASSUMPTIONS: a plain unit with a key, an id by
   /// the `title` policy and a label, but no kind.
   fn plain_unit(
       source: &str,
       line: &Line,
       heading: &Heading,
       keys: &mut Keys,
       diagnostics: &mut Vec<Diagnostic>,
   ) -> Option<UnitHead> {
       let (key, label) = if is_match(&EDGE_CASES, &line.text) {
           ("Edge Cases", "speckit:edge-cases")
       } else if is_match(&KEY_ENTITIES, &line.text) {
           ("Key Entities", "speckit:key-entities")
       } else if is_match(&ASSUMPTIONS, &line.text) {
           ("Assumptions", "speckit:assumptions")
       } else {
           return None;
       };
       let id = encode_title(key).ok()?;
       if let Err(first) = keys.claim(key, line.number) {
           diagnostics.push(rules::duplicate_key(source, key, line.number, first));
           return None;
       }
       Some(UnitHead {
           id,
           key: key.to_string(),
           kind: None,
           label: Some(label.to_string()),
           title: heading.text.clone(),
           attrs: BTreeMap::new(),
       })
   }
   ```
3. Create `crates/vibe-dialect/tests/speckit_plain_units.rs` with exactly this text:
   ```rust
   //! The plain units Edge_Cases, Key_Entities and Assumptions of spec.md
   //! (PROP-083 #KEY-ENTITIES-EDGE-CASES-ASSUMPTIONS).

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#KEY-ENTITIES-EDGE-CASES-ASSUMPTIONS");

   use vibe_dialect::{
       Diagnostic, Lowered, LoweredDocument, LoweringRecipe, Severity, SourceFile, SourceTree,
       Space, recipe,
   };

   const SOURCE: &str = "specs/007-remember-me/spec.md";

   const SPEC: &str = concat!(
       "---\n",
       "title: draft\n",
       "---\n",
       "# Feature Specification: Remember me\n",
       "\n",
       "**Feature Branch**: `007-remember-me`\n",
       "**Created**: 2026-11-30\n",
       "**Status**: Draft\n",
       "\n",
       "## User Scenarios & Testing *(mandatory)*\n",
       "\n",
       "Stories come first.\n",
       "\n",
       "---\n",
       "\n",
       "### Edge Cases\n",
       "\n",
       "- What happens when the cookie expires?\n",
       "\n",
       "#### Notes\n",
       "\n",
       "### Edge Cases\n",
       "\n",
       "Repeated.\n",
       "\n",
       "## Requirements *(mandatory)*\n",
       "\n",
       "### Key Entities *(include if feature involves data)*\n",
       "\n",
       "- **Session**: a signed-in period.\n",
       "\n",
       "## Assumptions\n",
       "\n",
       "- Users accept cookies.\n",
   );

   const SPEC_XML: &str = concat!(
       "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
       "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
       "  <title>Remember me</title>\n",
       "  <fence lang=\"yaml\">title: draft</fence>\n",
       "  <p>**Feature Branch**: `007-remember-me`\n",
       "**Created**: 2026-11-30\n",
       "**Status**: Draft</p>\n",
       "  <section title=\"User Scenarios &amp; Testing *(mandatory)*\">\n",
       "    <p>Stories come first.</p>\n",
       "    <Edge_Cases title=\"Edge Cases\" key=\"Edge Cases\" label=\"speckit:edge-cases\">\n",
       "      <list ordered=\"false\">\n",
       "        <item>What happens when the cookie expires?</item>\n",
       "      </list>\n",
       "      <fence lang=\"text\">#### Notes</fence>\n",
       "    </Edge_Cases>\n",
       "    <section title=\"Edge Cases\">\n",
       "      <p>Repeated.</p>\n",
       "    </section>\n",
       "  </section>\n",
       "  <section title=\"Requirements *(mandatory)*\">\n",
       "    <Key_Entities title=\"Key Entities *(include if feature involves data)*\" key=\"Key Entities\" label=\"speckit:key-entities\">\n",
       "      <list ordered=\"false\">\n",
       "        <item>**Session**: a signed-in period.</item>\n",
       "      </list>\n",
       "    </Key_Entities>\n",
       "  </section>\n",
       "  <Assumptions title=\"Assumptions\" key=\"Assumptions\" label=\"speckit:assumptions\">\n",
       "    <list ordered=\"false\">\n",
       "      <item>Users accept cookies.</item>\n",
       "    </list>\n",
       "  </Assumptions>\n",
       "</spec>\n",
   );

   fn lower(files: &[(&str, &str)]) -> Lowered {
       let tree = SourceTree {
           files: files
               .iter()
               .map(|(path, text)| SourceFile {
                   path: (*path).to_string(),
                   bytes: text.as_bytes().to_vec(),
               })
               .collect(),
       };
       recipe("speckit", "1.4").expect("speckit/1.4 is registered").lower(&tree)
   }

   fn document<'a>(lowered: &'a Lowered, path: &str) -> &'a LoweredDocument {
       lowered
           .documents
           .iter()
           .find(|document| document.path == path)
           .expect("the document exists")
   }

   /// The XML of a lowered document, after checking that it reads back equal.
   fn xml(document: &LoweredDocument) -> String {
       let written = vibe_specdoc::to_xml(&document.doc);
       assert_eq!(vibe_specdoc::from_xml(&written).expect("lowered XML reads back"), document.doc);
       written
   }

   fn units(document: &LoweredDocument) -> Vec<(&str, u32, u32)> {
       document
           .units
           .iter()
           .map(|unit| (unit.id.as_str(), unit.start_line, unit.end_line))
           .collect()
   }

   fn diagnostic(severity: Severity, code: &'static str, line: u32, message: &str) -> Diagnostic {
       Diagnostic {
           severity,
           code,
           message: message.to_string(),
           file: Some(SOURCE.to_string()),
           start_line: Some(line),
           end_line: Some(line),
           address: None,
           fix: None,
       }
   }

   #[test]
   fn plain_units_have_keys_labels_and_line_ranges() {
       let lowered = lower(&[(SOURCE, SPEC)]);
       assert_eq!(lowered.documents.len(), 1);
       let spec = document(&lowered, "007-remember-me/spec");
       assert_eq!(spec.space, Space::Change);
       assert_eq!(spec.change.as_deref(), Some("007-remember-me"));
       assert_eq!(spec.source, SOURCE);
       assert_eq!(xml(spec), SPEC_XML);
       assert_eq!(
           units(spec),
           vec![("Edge_Cases", 16, 20), ("Key_Entities", 28, 30), ("Assumptions", 32, 34)]
       );
       assert!(spec.units.iter().all(|unit| unit.attrs.is_empty()));
       assert_eq!(
           lowered.diagnostics,
           vec![
               diagnostic(Severity::Info, "opaque-block", 20, "a heading inside the body of a unit is kept verbatim as text"),
               diagnostic(Severity::Error, "duplicate-key", 22, "`Edge Cases` at line 22 repeats `Edge Cases` of line 16; only line 16 counts"),
           ]
       );
   }
   ```
4. Run the check (1 passed), then `cargo test -p vibe-dialect`, `cargo fmt --all`, `cargo clippy -p vibe-dialect --all-targets -- -D warnings`. In `vibevm/vibespecs/common/PROP-083-speckit-dialect.xml` change `<KEY-ENTITIES-EDGE-CASES-ASSUMPTIONS fact="true" status="spec/done">` to `<KEY-ENTITIES-EDGE-CASES-ASSUMPTIONS fact="true" status="impl/done">` (it occurs once). Change no other byte. Commit the Write list together.

**Not in this entry.** User stories and acceptance scenarios (POLY-SPECKIT-SPEC-3), requirement and criterion items (POLY-SPECKIT-SPEC-4), a parent prefix for the id of a plain unit, and any kind for a plain unit.

Entries that write `crates/vibe-dialect/src/speckit/lex.rs`, `crates/vibe-dialect/src/speckit/rules.rs`, `crates/vibe-dialect/src/speckit/spec.rs` or `vibevm/vibespecs/common/PROP-083-speckit-dialect.xml` run one after another.
