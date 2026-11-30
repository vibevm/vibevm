# POLY-SPECKIT-QUESTIONS-1

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** The change of a Spec Kit feature carries `questions`: one open question per marker `[NEEDS CLARIFICATION: <text>]` of its `spec.md` (about the innermost unit whose lines hold the marker, else the whole document) and one answered question per line `- Q: <question> → A: <answer>` under `## Clarifications` (with the date of its `### Session YYYY-MM-DD`), ids `q-1`, `q-2`, … in source order; an incomplete marker and a `- Q:` line of another form each give an `unsupported-construct` warning, and markers in masked lines or other files give nothing.

**Write.** `crates/vibe-dialect/src/speckit/mod.rs`, `crates/vibe-dialect/src/speckit/spec.rs`, `crates/vibe-dialect/src/speckit/questions.rs` (new), `crates/vibe-dialect/src/speckit/rules.rs`, `crates/vibe-dialect/tests/speckit_questions.rs` (new), `vibevm/vibespecs/common/PROP-083-speckit-dialect.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-dialect --test speckit_questions`

**Depends on.** POLY-SPECKIT-SPEC-4, POLY-DIALECT-CRATE

**Read first.**
- `crates/vibe-dialect/src/recipe.rs` (exists once POLY-DIALECT-CRATE is done): `LoweredChange` (its field `questions: Vec<LoweredQuestion>`), `LoweredQuestion` (`id`, `text`, `state`, `answer`, `session`, `about`, `source`, `line`), `QuestionState` (`Open`, `Answered`), `UnitRef` (`document`, `id`), `UnitOrigin`; all re-exported from the crate root.
- `crates/vibe-dialect/src/speckit/mod.rs`: `feature_change`, the arm `Role::Spec` of the loop `for file in &admitted`, `changes`.
- `crates/vibe-dialect/src/speckit/spec.rs`: `SpecLowering`, `lower_spec`.
- `crates/vibe-dialect/src/speckit/lex.rs`: `Lexed`, `Heading`, `pattern`, `captures`, `group`; `crates/vibe-dialect/src/speckit/rules.rs`: `make`.
- `crates/vibe-dialect/tests/speckit_requirements.rs` (POLY-SPECKIT-SPEC-4): the test helpers to copy.
- `vibevm/vibespecs/common/PROP-083-speckit-dialect.xml`: NEEDS-CLARIFICATION-MARKER, CLARIFICATIONS-SECTION, QUESTIONS-OF-THE-FEATURE, RULE-INCOMPLETE-MARKER, RULE-CLARIFICATION-NEAR-MISS.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-083#NEEDS-CLARIFICATION-MARKER`, `#CLARIFICATIONS-SECTION`, `#QUESTIONS-OF-THE-FEATURE`, `#RULE-INCOMPLETE-MARKER`, `#RULE-CLARIFICATION-NEAR-MISS`, and the `questions` half of `#LOWERED-CHANGE-FIELDS` (this edition fills the field). Status: NEEDS-CLARIFICATION-MARKER, CLARIFICATIONS-SECTION, QUESTIONS-OF-THE-FEATURE, RULE-INCOMPLETE-MARKER and RULE-CLARIFICATION-NEAR-MISS become impl/done in this entry (step 5). LOWERED-CHANGE-FIELDS stays `spec/done`: this entry does not touch it.

**Decisions already made.**
- The check before and after the work: today there is no test target `speckit_questions`, so cargo fails and the wrapper exits non-zero. After the work two tests run and pass.
- Contract (planner decision of 2026-11-30): `UnitRef`, `QuestionState`, `LoweredQuestion` and the field `questions` of `LoweredChange` exist already, created by POLY-DIALECT-CRATE-2 exactly as PROP-083 LOWERED-CHANGE-FIELDS gives them and re-exported from the crate root; `feature_change` already sets `questions: Vec::new()`. This entry only fills the field: it adds no type and no field and edits neither `recipe.rs` nor `lib.rs`.
- The rules, restated. A marker is a match of `\[NEEDS CLARIFICATION: ([^\]]+)\]` in an unmasked line of `spec.md`, found left to right without overlap; its question text is group 1 trimmed with `str::trim`; a marker whose text is empty after trimming gives no question. A line that holds the text `[NEEDS CLARIFICATION` more often than it holds markers with a question gives one Warning `line {line} holds `[NEEDS CLARIFICATION` without a complete `[NEEDS CLARIFICATION: <question>]`; no question is recorded`. The clarifications section is opened by the heading line `## Clarifications` exactly; a level-3 section inside it whose heading line matches `^### Session ([0-9]{4}-[0-9]{2}-[0-9]{2})$` is a session with that date. A clarification is an unmasked line of the body of the clarifications section or of a level-3 section inside it that matches `^- Q: (.+?) → A: (.+)$` (`→` is U+2192; the pattern spells it `\x{2192}`); group 1 is the question and group 2 the answer, both as written. Such a line that starts with `- Q: ` and does not match gives the Warning `line {line} starts like a clarification but does not match `- Q: <question> → A: <answer>`; no question is recorded`. The line of a clarification stays body text. Questions are ordered by line, and on one line the clarification comes before the markers; ids are `q-1`, `q-2`, … in that order. A marker is about the document `<feature>/spec` and the id of the innermost unit (kinded or plain) whose line range holds the marker's line, or no id outside every unit; a clarification is about the whole document. `source` is the source file, `line` the line of the marker or clarification. Markers in any other file (`plan.md`, `tasks.md`) give no question.
- The line of a marker lies in the body of the section of the nearest heading line above it; in `spec.md` that body is the one of the last heading line before it, because a level-3 heading has no child heading. The innermost unit is the last unit, in document order, whose range holds the line.
- Gates the focused check does not run: gated crate, no `unwrap`/`expect` in production code; `questions.rs` starts with `specmark::scope!`; `questions` carries a `#[spec]` edge; no item of `lib.rs` changes, so no doctest is due. File budget 600: `questions.rs` ends near 120 lines, `spec.rs` near 180. Run `cargo test -p vibe-dialect` (every earlier test stays green), `cargo fmt --all`, `cargo clippy -p vibe-dialect --all-targets -- -D warnings`. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Append to `crates/vibe-dialect/src/speckit/rules.rs`:
   ```rust
   /// #RULE-INCOMPLETE-MARKER: a line holds an incomplete clarification marker.
   pub fn incomplete_marker(file: &str, line: u32) -> Diagnostic {
       make(
           Severity::Warning,
           codes::UNSUPPORTED_CONSTRUCT,
           file,
           Some((line, line)),
           format!("line {line} holds `[NEEDS CLARIFICATION` without a complete `[NEEDS CLARIFICATION: <question>]`; no question is recorded"),
       )
   }

   /// #RULE-CLARIFICATION-NEAR-MISS: a `- Q: ` line of another form.
   pub fn clarification_near_miss(file: &str, line: u32) -> Diagnostic {
       make(
           Severity::Warning,
           codes::UNSUPPORTED_CONSTRUCT,
           file,
           Some((line, line)),
           format!("line {line} starts like a clarification but does not match `- Q: <question> \u{2192} A: <answer>`; no question is recorded"),
       )
   }
   ```
2. Create `crates/vibe-dialect/src/speckit/questions.rs` with exactly this text:
   ```rust
   //! The questions of a feature (PROP-083 section 5): every clarification
   //! marker of `spec.md` is an open question, every clarification line under
   //! `## Clarifications` an answered one.

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#QUESTIONS-OF-THE-FEATURE");

   use std::sync::LazyLock;

   use regex::Regex;
   use specmark::spec;

   use super::lex::{Heading, Lexed, captures, group, pattern};
   use super::rules;
   use crate::diagnostic::Diagnostic;
   use crate::recipe::{LoweredQuestion, QuestionState, UnitOrigin, UnitRef};

   static MARKER: LazyLock<Option<Regex>> =
       LazyLock::new(|| pattern(r"\[NEEDS CLARIFICATION: ([^\]]+)\]"));
   static SESSION: LazyLock<Option<Regex>> =
       LazyLock::new(|| pattern(r"^### Session ([0-9]{4}-[0-9]{2}-[0-9]{2})$"));
   static CLARIFICATION: LazyLock<Option<Regex>> =
       LazyLock::new(|| pattern(r"^- Q: (.+?) \x{2192} A: (.+)$"));

   /// The heading line of the clarifications section (#CLARIFICATIONS-SECTION).
   const CLARIFICATIONS: &str = "## Clarifications";

   /// The questions of the `spec.md` lowered to the document `document`, in
   /// source order (#QUESTIONS-OF-THE-FEATURE); `units` are its unit origins.
   #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-083#QUESTIONS-OF-THE-FEATURE")]
   pub fn questions(
       document: &str,
       source: &str,
       lexed: &Lexed,
       units: &[UnitOrigin],
       diagnostics: &mut Vec<Diagnostic>,
   ) -> Vec<LoweredQuestion> {
       let markers: &Option<Regex> = &MARKER;
       let mut found: Vec<LoweredQuestion> = Vec::new();
       for (index, line) in lexed.lines.iter().enumerate() {
           if line.masked {
               continue;
           }
           if let Some(session) = clarification_session(lexed, index)
               && line.text.starts_with("- Q: ")
           {
               match captures(&CLARIFICATION, &line.text) {
                   Some(parts) => found.push(LoweredQuestion {
                       id: String::new(),
                       text: group(&parts, 1).to_string(),
                       state: QuestionState::Answered,
                       answer: Some(group(&parts, 2).to_string()),
                       session,
                       about: UnitRef {
                           document: document.to_string(),
                           id: None,
                       },
                       source: source.to_string(),
                       line: line.number,
                   }),
                   None => diagnostics.push(rules::clarification_near_miss(source, line.number)),
               }
           }
           let mut complete = 0usize;
           if let Some(marker) = markers {
               for parts in marker.captures_iter(&line.text) {
                   let text = group(&parts, 1).trim();
                   if text.is_empty() {
                       continue;
                   }
                   complete += 1;
                   found.push(LoweredQuestion {
                       id: String::new(),
                       text: text.to_string(),
                       state: QuestionState::Open,
                       answer: None,
                       session: None,
                       about: UnitRef {
                           document: document.to_string(),
                           id: innermost_unit(units, line.number),
                       },
                       source: source.to_string(),
                       line: line.number,
                   });
               }
           }
           if line.text.matches("[NEEDS CLARIFICATION").count() > complete {
               diagnostics.push(rules::incomplete_marker(source, line.number));
           }
       }
       for (position, question) in found.iter_mut().enumerate() {
           question.id = format!("q-{}", position + 1);
       }
       found
   }

   /// `Some` when line `index` lies in the body of the clarifications section
   /// or of a level-3 section inside it; the inner value is the session date.
   fn clarification_session(lexed: &Lexed, index: usize) -> Option<Option<String>> {
       let owner = lexed.headings.iter().rev().find(|heading| heading.line < index)?;
       if heading_text(lexed, owner) == CLARIFICATIONS {
           return Some(None);
       }
       let parent = owner.parent.and_then(|parent| lexed.headings.get(parent))?;
       if owner.level == 3 && heading_text(lexed, parent) == CLARIFICATIONS {
           let date = captures(&SESSION, heading_text(lexed, owner)).map(|parts| group(&parts, 1).to_string());
           return Some(date);
       }
       None
   }

   /// The text of the heading line of `heading`.
   fn heading_text<'l>(lexed: &'l Lexed, heading: &Heading) -> &'l str {
       lexed.lines.get(heading.line).map_or("", |line| line.text.as_str())
   }

   /// The id of the innermost unit whose line range holds `line`.
   fn innermost_unit(units: &[UnitOrigin], line: u32) -> Option<String> {
       units
           .iter()
           .rev()
           .find(|unit| unit.start_line <= line && line <= unit.end_line)
           .map(|unit| unit.id.clone())
   }
   ```
3. In `speckit/spec.rs`: add `use super::questions;` beside `use super::rules::{self, Keys};`, change `use crate::recipe::{LoweredDocument, Space};` to `use crate::recipe::{LoweredDocument, LoweredQuestion, Space};`, add the field `/// The questions of the feature (#QUESTIONS-OF-THE-FEATURE).` `pub questions: Vec<LoweredQuestion>,` after `diagnostics` in `SpecLowering`; in `lower_spec` insert directly after `diagnostics.extend(found);` the line `let asked = questions::questions(path, source, &lexed, &units, &mut diagnostics);` and add `questions: asked,` after `diagnostics,` in the final `SpecLowering { … }`. In `speckit/mod.rs` add `pub mod questions;` to the module list and insert in the arm `Role::Spec`, directly after `diagnostics.extend(lowered.diagnostics);`:
   ```rust
                   if let Some(change) = changes.get_mut(feature) {
                       change.questions = lowered.questions;
                   }
   ```
4. Create `crates/vibe-dialect/tests/speckit_questions.rs` with exactly this text:
   ````rust
   //! The questions of a feature: markers and clarifications of spec.md
   //! (PROP-083 section 5).

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#QUESTIONS-OF-THE-FEATURE");

   use vibe_dialect::{
       Diagnostic, Lowered, LoweredQuestion, LoweringRecipe, QuestionState, Severity, SourceFile,
       SourceTree, UnitRef, recipe,
   };

   const SOURCE: &str = "specs/009-sso/spec.md";

   const SPEC: &str = concat!(
       "# Feature Specification: SSO [NEEDS CLARIFICATION: product name]\n",
       "\n",
       "## Clarifications\n",
       "\n",
       "- Q: Which identity provider? \u{2192} A: The company provider.\n",
       "\n",
       "### Session 2026-11-29\n",
       "\n",
       "- Q: How long is a session? \u{2192} A: 8 hours. [NEEDS CLARIFICATION: idle limit]\n",
       "- Q: Remember devices? -> A: no.\n",
       "\n",
       "## User Scenarios & Testing *(mandatory)*\n",
       "\n",
       "### User Story 1 - Sign in once (Priority: P1)\n",
       "\n",
       "A user signs in through [NEEDS CLARIFICATION: which portal].\n",
       "\n",
       "**Acceptance Scenarios**:\n",
       "\n",
       "1. **Given** a user, **When** they open the app, **Then** they are signed in [NEEDS CLARIFICATION: silently?].\n",
       "\n",
       "## Requirements *(mandatory)*\n",
       "\n",
       "### Functional Requirements\n",
       "\n",
       "- **FR-001**: System MUST accept [NEEDS CLARIFICATION: SAML or OIDC] and [NEEDS CLARIFICATION]. [NEEDS CLARIFICATION: ]\n",
       "\n",
       "```text\n",
       "[NEEDS CLARIFICATION: inside a fence]\n",
       "```\n",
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

   fn open(id: &str, text: &str, unit: Option<&str>, line: u32) -> LoweredQuestion {
       LoweredQuestion {
           id: id.to_string(),
           text: text.to_string(),
           state: QuestionState::Open,
           answer: None,
           session: None,
           about: UnitRef {
               document: "009-sso/spec".to_string(),
               id: unit.map(str::to_string),
           },
           source: SOURCE.to_string(),
           line,
       }
   }

   fn answered(id: &str, text: &str, answer: &str, session: Option<&str>, line: u32) -> LoweredQuestion {
       LoweredQuestion {
           id: id.to_string(),
           text: text.to_string(),
           state: QuestionState::Answered,
           answer: Some(answer.to_string()),
           session: session.map(str::to_string),
           about: UnitRef {
               document: "009-sso/spec".to_string(),
               id: None,
           },
           source: SOURCE.to_string(),
           line,
       }
   }

   fn warning(line: u32, message: &str) -> Diagnostic {
       Diagnostic {
           severity: Severity::Warning,
           code: "unsupported-construct",
           message: message.to_string(),
           file: Some(SOURCE.to_string()),
           start_line: Some(line),
           end_line: Some(line),
           address: None,
           fix: None,
       }
   }

   #[test]
   fn markers_and_clarifications_become_questions_in_source_order() {
       let lowered = lower(&[(SOURCE, SPEC)]);
       assert_eq!(lowered.changes.len(), 1);
       assert_eq!(
           lowered.changes[0].questions,
           vec![
               open("q-1", "product name", None, 1),
               answered("q-2", "Which identity provider?", "The company provider.", None, 5),
               answered("q-3", "How long is a session?", "8 hours. [NEEDS CLARIFICATION: idle limit]", Some("2026-11-29"), 9),
               open("q-4", "idle limit", None, 9),
               open("q-5", "which portal", Some("US1"), 16),
               open("q-6", "silently?", Some("US1-AC1"), 20),
               open("q-7", "SAML or OIDC", Some("FR-001"), 26),
           ]
       );
       assert_eq!(
           lowered.diagnostics,
           vec![
               warning(10, "line 10 starts like a clarification but does not match `- Q: <question> \u{2192} A: <answer>`; no question is recorded"),
               warning(26, "line 26 holds `[NEEDS CLARIFICATION` without a complete `[NEEDS CLARIFICATION: <question>]`; no question is recorded"),
           ]
       );
   }

   #[test]
   fn markers_outside_spec_md_give_no_question() {
       let lowered = lower(&[
           ("specs/010-plain/plan.md", "# Plan\n\nNEEDS CLARIFICATION [NEEDS CLARIFICATION: not here]\n"),
           ("specs/010-plain/tasks.md", "- [ ] T001 Ask [NEEDS CLARIFICATION: not here either]\n"),
       ]);
       assert_eq!(lowered.changes.len(), 1);
       assert!(lowered.changes[0].questions.is_empty());
       assert!(lowered.diagnostics.is_empty());
   }
   ````
5. Run the check (2 passed), then `cargo test -p vibe-dialect`, `cargo fmt --all`, `cargo clippy -p vibe-dialect --all-targets -- -D warnings`. In `vibevm/vibespecs/common/PROP-083-speckit-dialect.xml` change `status="spec/done"` to `status="impl/done"` in exactly these opening tags (each occurs once): `<NEEDS-CLARIFICATION-MARKER fact="true" status="spec/done">`, `<CLARIFICATIONS-SECTION fact="true" status="spec/done">`, `<QUESTIONS-OF-THE-FEATURE fact="true" status="spec/done">`, `<RULE-INCOMPLETE-MARKER fact="true" status="spec/done">`, `<RULE-CLARIFICATION-NEAR-MISS fact="true" status="spec/done">`. Change no other byte. Commit the Write list together.

**Not in this entry.** Work items (POLY-SPECKIT-TASKS-1), the commands `vibe change ask` and `vibe change answer`, rewriting or removing a marker in the text, any change to how `spec.md` is lowered, and questions of the OpenSpec edition.

Entries that write `crates/vibe-dialect/src/speckit/mod.rs`, `crates/vibe-dialect/src/speckit/spec.rs`, `crates/vibe-dialect/src/speckit/rules.rs` or `vibevm/vibespecs/common/PROP-083-speckit-dialect.xml` run one after another.
