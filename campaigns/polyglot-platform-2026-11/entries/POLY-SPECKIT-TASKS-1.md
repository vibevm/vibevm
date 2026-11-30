# POLY-SPECKIT-TASKS-1

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** The change of a Spec Kit feature carries `work_items`: every task line `- [ ] T<digits> [P] [US<N>] <text>` of its `tasks.md` gives the work item `work-t<digits>` with `group` (the nearest `##` heading text above it), `parallel` (the `[P]` marker), `serves` (the unit `US<N>` of `<feature>/spec`) and `checked` (`x` or `X`, an observation only), in source order; a task serving a story that the feature's `spec.md` lacks gives `link-missing`, a repeated task id `duplicate-key`, a malformed id `invalid-key`, and every other checkbox line an `unsupported-construct` warning.

**Write.** `crates/vibe-dialect/src/speckit/mod.rs`, `crates/vibe-dialect/src/speckit/tasks.rs` (new), `crates/vibe-dialect/src/speckit/rules.rs`, `crates/vibe-dialect/tests/speckit_tasks.rs` (new), `vibevm/vibespecs/common/PROP-083-speckit-dialect.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-dialect --test speckit_tasks`

**Depends on.** POLY-SPECKIT-QUESTIONS-1, POLY-SPECKIT-OTHER-1, POLY-DIALECT-CRATE

**Read first.**
- `crates/vibe-dialect/src/recipe.rs` (exists once POLY-DIALECT-CRATE is done): `LoweredChange` (its field `work_items: Vec<LoweredWorkItem>`), `LoweredWorkItem` (`id`, `group`, `parallel`, `serves: Vec<UnitRef>`, `checked`, `source`, `line`), `UnitRef` (`document`, `id`), `LoweredDocument`; all re-exported from the crate root.
- `crates/vibe-dialect/src/speckit/mod.rs`: `Role`, `Admitted`, `feature_change`, the loop `for file in &admitted`, the line `documents.sort_by(|a, b| a.path.cmp(&b.path));`.
- `crates/vibe-dialect/src/speckit/lex.rs`: `lex`, `Outline::Plain`, `Lexed::headings`, `pattern`, `captures`, `group`, `is_match`; `crates/vibe-dialect/src/speckit/rules.rs`: `make`, `Keys`, `duplicate_key`, `invalid_key`.
- `crates/vibe-dialect/tests/speckit_questions.rs` (POLY-SPECKIT-QUESTIONS-1): the test helpers to copy.
- `vibevm/vibespecs/common/PROP-083-speckit-dialect.xml` section `<tasks-document>`, FEATURE-IS-A-CHANGE-SPACE, FEATURE-FILES, RULE-TASK-NEAR-MISS, RULE-TASK-UNKNOWN-STORY, RULE-MALFORMED-ID (case four), RULE-DUPLICATE-ID.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-083#TASKS-DOCUMENT`, `#TASK-LINE`, `#TASK-ID-TO-WORK-ITEM`, `#TASK-PARALLEL-MARKER`, `#TASK-STORY-LABEL`, `#TASK-PHASE-GROUP`, `#TASK-COMPLETION-MARK-IS-NOT-STATE`, `#RULE-TASK-NEAR-MISS`, `#RULE-TASK-UNKNOWN-STORY`, `#FEATURE-IS-A-CHANGE-SPACE`, `#FEATURE-FILES`, and the `work_items` half of `#LOWERED-CHANGE-FIELDS` (this edition fills the field; the fact stays `spec/done`). Status: TASKS-DOCUMENT, TASK-LINE, TASK-ID-TO-WORK-ITEM, TASK-PARALLEL-MARKER, TASK-STORY-LABEL, TASK-PHASE-GROUP, TASK-COMPLETION-MARK-IS-NOT-STATE, RULE-TASK-NEAR-MISS, RULE-TASK-UNKNOWN-STORY, FEATURE-IS-A-CHANGE-SPACE and FEATURE-FILES become impl/done in this entry (step 5). TASK-ORDER-IS-PROSE stays `spec/done`: a `LoweredWorkItem` has no predecessors, needs or touches; the code that turns it into a work graph item is outside this milestone.

**Decisions already made.**
- The check before and after the work: today there is no test target `speckit_tasks`, so cargo fails and the wrapper exits non-zero. After the work two tests run and pass.
- Contract (planner decision of 2026-11-30): `LoweredWorkItem`, `UnitRef` and the field `work_items` of `LoweredChange` exist already, created by POLY-DIALECT-CRATE-2 exactly as PROP-083 LOWERED-CHANGE-FIELDS gives them and re-exported from the crate root; `feature_change` already sets `work_items: Vec::new()`. This entry only fills the field: it adds no type and no field and edits neither `recipe.rs` nor `lib.rs`.
- The rules, restated. `tasks.md` stays the plain document of POLY-SPECKIT-OTHER-1; this entry lexes it again with `Outline::Plain` and reads its unmasked lines. A task line matches `^- \[([ xX])\] (T[0-9]{3,58})( \[P\])?( \[(US[0-9]+)\])? (.+)$` (groups: check mark, task id, parallel marker, story label with the story key as group 5, description). A task line whose description starts with `[P]`, or with `[US` and a digit, gives no work item and the Warning `line {line} is a checkbox line but not a task line of the form `- [ ] T<digits> [P] [US<N>] <text>``. A task id an earlier line already used gives ``{id}` at line {line} repeats `{id}` of line {first}; only line {first} counts`` (`duplicate-key`) and no work item. Every other task line gives one work item: `id` `work-` and the task id with `T` lowered (`T012` → `work-t012`); `group` the text of the nearest level-2 heading line above it, verbatim, or `None` when there is none or it holds a control character; `parallel` true exactly with ` [P]`; `serves` empty without a label, else the one `UnitRef { document: "<feature>/spec", id: Some("US<N>") }`; `checked` true for `x` or `X`; `source` and `line`. When the label names no unit of the lowered document `<feature>/spec` (or that document does not exist), `serves` keeps the entry and the Error `task `{task}` serves `{story}`, but feature `{feature}` has no user story `{story}`` (code `link-missing`) is reported on the task line. A line matching `^- \[[ xX]\] (T[0-9A-Z]*)( |$)` whose group 1 does not match `^T[0-9]{3,58}$` gives ``{id}` at line {line} is not a valid task id: the form is T followed by 3 to 58 digits`` (`invalid-key`). Every other unmasked line matching `^[ \t]*[-*+] \[[ xX]\]` gives the checkbox Warning above. The description is text of the plain document only. A work item has no predecessors, needs or touches.
- `mod.rs` computes the work items after every document is lowered, so the story ids of `<feature>/spec` are known: the pass is inserted before `documents.sort_by(…)` and reads `admitted` again. A task label is checked against every unit id of `<feature>/spec`; only a story unit has an id of the form `US<N>`.
- Gates the focused check does not run: gated crate, no `unwrap`/`expect` in production code; `tasks.rs` starts with `specmark::scope!` and `work_items` carries a `#[spec]` edge; no item of `lib.rs` changes. File budget 600: `tasks.rs` ends near 120 lines, `mod.rs` near 290. Run `cargo test -p vibe-dialect` (every earlier test stays green), `cargo fmt --all`, `cargo clippy -p vibe-dialect --all-targets -- -D warnings`. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Append to `crates/vibe-dialect/src/speckit/rules.rs`:
   ```rust
   /// #RULE-TASK-NEAR-MISS: a checkbox line that gives no work item.
   pub fn task_near_miss(file: &str, line: u32) -> Diagnostic {
       make(
           Severity::Warning,
           codes::UNSUPPORTED_CONSTRUCT,
           file,
           Some((line, line)),
           format!("line {line} is a checkbox line but not a task line of the form `- [ ] T<digits> [P] [US<N>] <text>`"),
       )
   }

   /// #RULE-TASK-UNKNOWN-STORY: a task serves a story its feature lacks.
   pub fn task_unknown_story(file: &str, task: &str, story: &str, feature: &str, line: u32) -> Diagnostic {
       make(
           Severity::Error,
           codes::LINK_MISSING,
           file,
           Some((line, line)),
           format!("task `{task}` serves `{story}`, but feature `{feature}` has no user story `{story}`"),
       )
   }
   ```
2. Create `crates/vibe-dialect/src/speckit/tasks.rs` with exactly this text:
   ```rust
   //! The task list `tasks.md` (PROP-083 section 6): every task line gives one
   //! work item of the feature's change, with its group, its parallel marker,
   //! the story it serves and its check mark as an observation.

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#TASK-LINE");

   use std::sync::LazyLock;

   use regex::Regex;
   use specmark::spec;

   use super::lex::{Lexed, Outline, captures, group, is_match, lex, pattern};
   use super::rules::{self, Keys};
   use crate::diagnostic::Diagnostic;
   use crate::recipe::{LoweredWorkItem, UnitRef};

   static TASK_LINE: LazyLock<Option<Regex>> = LazyLock::new(|| {
       pattern(r"^- \[([ xX])\] (T[0-9]{3,58})( \[P\])?( \[(US[0-9]+)\])? (.+)$")
   });
   static TASK_SHAPE: LazyLock<Option<Regex>> =
       LazyLock::new(|| pattern(r"^- \[[ xX]\] (T[0-9A-Z]*)( |$)"));
   static TASK_ID: LazyLock<Option<Regex>> = LazyLock::new(|| pattern(r"^T[0-9]{3,58}$"));
   static CHECKBOX: LazyLock<Option<Regex>> = LazyLock::new(|| pattern(r"^[ \t]*[-*+] \[[ xX]\]"));

   /// The work items of `specs/<feature>/tasks.md` (#TASK-LINE); `units` are
   /// the unit ids of the lowered document `<feature>/spec`.
   #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-083#TASK-LINE")]
   pub fn work_items(
       feature: &str,
       source: &str,
       text: &str,
       units: &[String],
   ) -> (Vec<LoweredWorkItem>, Vec<Diagnostic>) {
       let lexed = lex(source, text, Outline::Plain);
       let mut items = Vec::new();
       let mut diagnostics = Vec::new();
       let mut keys = Keys::default();
       for (index, line) in lexed.lines.iter().enumerate() {
           if line.masked {
               continue;
           }
           if let Some(parts) = captures(&TASK_LINE, &line.text) {
               let task = group(&parts, 2);
               let description = group(&parts, 6);
               if description.starts_with("[P]") || starts_with_story_label(description) {
                   diagnostics.push(rules::task_near_miss(source, line.number));
                   continue;
               }
               if let Err(first) = keys.claim(task, line.number) {
                   diagnostics.push(rules::duplicate_key(source, task, line.number, first));
                   continue;
               }
               let story = parts.get(5).map(|found| found.as_str());
               if let Some(story) = story
                   && !units.iter().any(|unit| unit == story)
               {
                   diagnostics.push(rules::task_unknown_story(source, task, story, feature, line.number));
               }
               items.push(LoweredWorkItem {
                   id: format!("work-t{}", task.get(1..).unwrap_or_default()),
                   group: phase(&lexed, index),
                   parallel: parts.get(3).is_some(),
                   serves: story
                       .map(|story| UnitRef {
                           document: format!("{feature}/spec"),
                           id: Some(story.to_string()),
                       })
                       .into_iter()
                       .collect(),
                   checked: group(&parts, 1) != " ",
                   source: source.to_string(),
                   line: line.number,
               });
               continue;
           }
           if let Some(parts) = captures(&TASK_SHAPE, &line.text)
               && !is_match(&TASK_ID, group(&parts, 1))
           {
               diagnostics.push(rules::invalid_key(
                   source,
                   group(&parts, 1),
                   line.number,
                   "task id",
                   "the form is T followed by 3 to 58 digits",
               ));
               continue;
           }
           if is_match(&CHECKBOX, &line.text) {
               diagnostics.push(rules::task_near_miss(source, line.number));
           }
       }
       (items, diagnostics)
   }

   /// A description that starts with `[US` and a digit: the markers are out of order.
   fn starts_with_story_label(description: &str) -> bool {
       description
           .strip_prefix("[US")
           .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
   }

   /// #TASK-PHASE-GROUP: the text of the nearest level-2 heading line above line
   /// `index`, when it holds no control character.
   fn phase(lexed: &Lexed, index: usize) -> Option<String> {
       lexed
           .headings
           .iter()
           .rev()
           .find(|heading| heading.level == 2 && heading.line < index)
           .map(|heading| heading.text.clone())
           .filter(|text| !text.chars().any(char::is_control))
   }
   ```
3. In `crates/vibe-dialect/src/speckit/mod.rs` add `pub mod tasks;` to the module list, insert directly before the line `documents.sort_by(|a, b| a.path.cmp(&b.path));`:
   ```rust
       for file in admitted.iter().filter(|file| file.role == Role::Tasks) {
           let feature = file.feature.unwrap_or_default();
           let units = unit_ids(&documents, feature);
           let (items, found) = tasks::work_items(feature, file.source, file.text, &units);
           diagnostics.extend(found);
           if let Some(change) = changes.get_mut(feature) {
               change.work_items = items;
           }
       }
   ```
   and append:
   ```rust
   /// The unit ids of the lowered document `<feature>/spec`, empty when it was
   /// not lowered (#TASK-STORY-LABEL).
   fn unit_ids(documents: &[LoweredDocument], feature: &str) -> Vec<String> {
       let path = format!("{feature}/spec");
       documents
           .iter()
           .filter(|document| document.path == path)
           .flat_map(|document| document.units.iter().map(|unit| unit.id.clone()))
           .collect()
   }
   ```
4. Create `crates/vibe-dialect/tests/speckit_tasks.rs` with exactly this text:
   ````rust
   //! The task lines of tasks.md give the work items of the feature's change
   //! (PROP-083 section 6).

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#TASK-LINE");

   use vibe_dialect::{
       Diagnostic, Lowered, LoweredWorkItem, LoweringRecipe, Severity, SourceFile, SourceTree,
       UnitRef, recipe,
   };

   const SPEC: &str = concat!(
       "# Feature Specification: Tasks\n",
       "\n",
       "## User Scenarios & Testing *(mandatory)*\n",
       "\n",
       "### User Story 1 - Stay signed in (Priority: P1)\n",
       "\n",
       "A returning user stays signed in.\n",
   );

   const TASKS: &str = concat!(
       "---\n",
       "description: \"Task list\"\n",
       "---\n",
       "\n",
       "# Tasks: Remember me\n",
       "\n",
       "- [ ] T001 Create the project\n",
       "- [x] T002 [P] Add the cookie helper\n",
       "\n",
       "## Phase 3: User Story 1 - Stay signed in (Priority: P1) \u{1f3af} MVP\n",
       "\n",
       "### Implementation for User Story 1\n",
       "\n",
       "- [ ] T010 [P] [US1] Add the remember-me box\n",
       "- [X] T011 [US9] Clean old sessions\n",
       "- [ ] T010 Repeat the id\n",
       "- [ ] TXXX Placeholder task\n",
       "- [ ] T012 [US1] [P] Markers out of order\n",
       "- [ ] T013\n",
       "  - [ ] T014 Indented task\n",
       "* [ ] T015 Other bullet\n",
       "\n",
       "```text\n",
       "- [ ] T099 Inside a fence\n",
       "```\n",
   );

   const PHASE: &str = "Phase 3: User Story 1 - Stay signed in (Priority: P1) \u{1f3af} MVP";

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

   fn item(feature: &str, id: &str, group: Option<&str>, parallel: bool, serves: Option<&str>, checked: bool, line: u32) -> LoweredWorkItem {
       LoweredWorkItem {
           id: id.to_string(),
           group: group.map(str::to_string),
           parallel,
           serves: serves
               .map(|story| UnitRef {
                   document: format!("{feature}/spec"),
                   id: Some(story.to_string()),
               })
               .into_iter()
               .collect(),
           checked,
           source: format!("specs/{feature}/tasks.md"),
           line,
       }
   }

   fn reported(severity: Severity, code: &'static str, file: &str, line: u32, message: &str) -> Diagnostic {
       Diagnostic {
           severity,
           code,
           message: message.to_string(),
           file: Some(file.to_string()),
           start_line: Some(line),
           end_line: Some(line),
           address: None,
           fix: None,
       }
   }

   const NEAR_MISS: &str = "is a checkbox line but not a task line of the form `- [ ] T<digits> [P] [US<N>] <text>`";

   #[test]
   fn task_lines_become_work_items_of_the_feature() {
       let lowered = lower(&[("specs/005-tasks/spec.md", SPEC), ("specs/005-tasks/tasks.md", TASKS)]);
       assert_eq!(lowered.changes.len(), 1);
       assert_eq!(
           lowered.changes[0].work_items,
           vec![
               item("005-tasks", "work-t001", None, false, None, false, 7),
               item("005-tasks", "work-t002", None, true, None, true, 8),
               item("005-tasks", "work-t010", Some(PHASE), true, Some("US1"), false, 14),
               item("005-tasks", "work-t011", Some(PHASE), false, Some("US9"), true, 15),
           ]
       );
       let file = "specs/005-tasks/tasks.md";
       let edition: Vec<Diagnostic> = lowered
           .diagnostics
           .into_iter()
           .filter(|diagnostic| diagnostic.code != "opaque-block")
           .collect();
       assert_eq!(
           edition,
           vec![
               reported(Severity::Error, "link-missing", file, 15, "task `T011` serves `US9`, but feature `005-tasks` has no user story `US9`"),
               reported(Severity::Error, "duplicate-key", file, 16, "`T010` at line 16 repeats `T010` of line 14; only line 14 counts"),
               reported(Severity::Error, "invalid-key", file, 17, "`TXXX` at line 17 is not a valid task id: the form is T followed by 3 to 58 digits"),
               reported(Severity::Warning, "unsupported-construct", file, 18, &format!("line 18 {NEAR_MISS}")),
               reported(Severity::Warning, "unsupported-construct", file, 19, &format!("line 19 {NEAR_MISS}")),
               reported(Severity::Warning, "unsupported-construct", file, 20, &format!("line 20 {NEAR_MISS}")),
               reported(Severity::Warning, "unsupported-construct", file, 21, &format!("line 21 {NEAR_MISS}")),
           ]
       );
       assert!(lowered.documents.iter().any(|document| document.path == "005-tasks/tasks"));
   }

   #[test]
   fn a_label_without_a_spec_keeps_its_entry_and_is_reported() {
       let lowered = lower(&[("specs/006-nospec/tasks.md", "- [ ] T001 [US1] Do it\n")]);
       assert_eq!(
           lowered.changes[0].work_items,
           vec![item("006-nospec", "work-t001", None, false, Some("US1"), false, 1)]
       );
       assert_eq!(
           lowered.diagnostics,
           vec![reported(
               Severity::Error,
               "link-missing",
               "specs/006-nospec/tasks.md",
               1,
               "task `T001` serves `US1`, but feature `006-nospec` has no user story `US1`",
           )]
       );
   }
   ````
5. Run the check (2 passed), then `cargo test -p vibe-dialect` (the questions test of POLY-SPECKIT-QUESTIONS-1, whose `tasks.md` line now gives a work item, stays green), `cargo fmt --all`, `cargo clippy -p vibe-dialect --all-targets -- -D warnings`. In `vibevm/vibespecs/common/PROP-083-speckit-dialect.xml` change `status="spec/done"` to `status="impl/done"` in exactly these opening tags (each occurs once): `<TASKS-DOCUMENT fact="true" status="spec/done">`, `<TASK-LINE fact="true" status="spec/done">`, `<TASK-ID-TO-WORK-ITEM fact="true" status="spec/done">`, `<TASK-PARALLEL-MARKER fact="true" status="spec/done">`, `<TASK-STORY-LABEL fact="true" status="spec/done">`, `<TASK-PHASE-GROUP fact="true" status="spec/done">`, `<TASK-COMPLETION-MARK-IS-NOT-STATE fact="true" status="spec/done">`, `<RULE-TASK-NEAR-MISS fact="true" status="spec/done">`, `<RULE-TASK-UNKNOWN-STORY fact="true" status="spec/done">`, `<FEATURE-IS-A-CHANGE-SPACE fact="true" status="spec/done">`, `<FEATURE-FILES fact="true" status="spec/done">`. Change no other byte. Commit the Write list together.

**Not in this entry.** Turning work items into a `change-work` document or a work graph (predecessors, needs, touches), any meaning of `checked`, reading checklist marks, the OpenSpec task lines, and any change to the plain document of `tasks.md`.

Entries that write `crates/vibe-dialect/src/speckit/mod.rs`, `crates/vibe-dialect/src/speckit/rules.rs` or `vibevm/vibespecs/common/PROP-083-speckit-dialect.xml` run one after another.
