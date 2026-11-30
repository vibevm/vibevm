# POLY-SPECKIT-SPEC-3

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** In a lowered `spec.md` every header `### User Story <N> - <title> (Priority: P<k>)` becomes the unit `US<N>` of kind `req` with the label `speckit:user-story`, the story title as title and `attrs = { priority = "P<k>" }`, and every numbered item after `**Acceptance Scenarios**:` in its body becomes its child unit `US<N>-AC<M>` of kind `scenario` (M counts the items of the story from 1, the written number is ignored) with its indented continuation lines; a story number with a leading zero gives `invalid-key`, a repeated number gives `ambiguous-key`, and a level-3 heading that starts with `User Story ` but does not match gives an `unsupported-construct` warning, each leaving a section without an id.

**Write.** `crates/vibe-dialect/src/speckit/lex.rs`, `crates/vibe-dialect/src/speckit/body.rs`, `crates/vibe-dialect/src/speckit/spec.rs`, `crates/vibe-dialect/src/speckit/spec/scan.rs` (new), `crates/vibe-dialect/src/speckit/rules.rs`, `crates/vibe-dialect/tests/speckit_stories.rs` (new), `vibevm/vibespecs/common/PROP-083-speckit-dialect.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-dialect --test speckit_stories`

**Depends on.** POLY-SPECKIT-SPEC-5

**Read first.**
- `crates/vibe-dialect/src/speckit/spec.rs` (as POLY-SPECKIT-SPEC-5 leaves it): `lower_spec`, `heads`, `plain_unit`, the `use` lines.
- `crates/vibe-dialect/src/speckit/body.rs` (POLY-SPECKIT-SPEC-2): `UnitHead`, `BodyPlan`, `Assembled`, `assemble`, `build`, `consumed`, `line_number`.
- `crates/vibe-dialect/src/speckit/lex.rs`: `Lexed`, `Line`, `Heading`, `pattern`, `is_match` (POLY-SPECKIT-SPEC-5).
- `crates/vibe-dialect/src/speckit/rules.rs`: `make`, `Keys` (POLY-SPECKIT-SPEC-5).
- `crates/vibe-dialect/tests/speckit_plain_units.rs` (POLY-SPECKIT-SPEC-5): the test helpers to copy.
- `vibevm/vibespecs/common/PROP-083-speckit-dialect.xml`: USER-STORY-HEADER, USER-STORY-KEY, USER-STORY-PRIORITY, ACCEPTANCE-SCENARIOS-BLOCK, ACCEPTANCE-SCENARIO-ITEM, ACCEPTANCE-SCENARIO-KEY, FUNCTIONAL-REQUIREMENT-CONTINUATION, RULE-AMBIGUOUS-STORY-NUMBER, RULE-MALFORMED-ID (case one), RULE-STORY-HEADER-NEAR-MISS.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-083#USER-STORY-HEADER`, `#USER-STORY-KEY`, `#USER-STORY-PRIORITY`, `#ACCEPTANCE-SCENARIO-ITEM`, `#ACCEPTANCE-SCENARIO-KEY`, `#RULE-AMBIGUOUS-STORY-NUMBER`, `#RULE-STORY-HEADER-NEAR-MISS`, and in part `#ACCEPTANCE-SCENARIOS-BLOCK`, `#FUNCTIONAL-REQUIREMENT-CONTINUATION`, `#RULE-MALFORMED-ID`, `#BODY-TEXT`. Status: USER-STORY-HEADER, USER-STORY-KEY, USER-STORY-PRIORITY, ACCEPTANCE-SCENARIO-ITEM, ACCEPTANCE-SCENARIO-KEY, RULE-AMBIGUOUS-STORY-NUMBER and RULE-STORY-HEADER-NEAR-MISS become impl/done in this entry (step 6).

**Decisions already made.**
- The check before and after the work: today there is no test target `speckit_stories`, so cargo fails and the wrapper exits non-zero. After the work two tests run and pass.
- The rules, restated. A story header is a heading line that matches `^### User Story ([0-9]+) - (.+) \(Priority: (P[0-9]+)\)\s*$` (group 2 is greedy, so the title runs to the last ` (Priority: P<k>)`). A number that is `0` or starts with `0` gives the Error ``{number}` at line {line} is not a valid user story number: write it without a leading zero` (code `invalid-key`) and no unit; a number that an earlier header of the file already turned into a unit gives the Error `user story number {n} at line {line} is already used at line {first}; only line {first} gives the unit `US{n}`` (code `ambiguous-key`) and no unit; a level-3 heading whose text starts with `User Story ` and that does not match gives the Warning `heading at line {line} starts like a user story but does not match `### User Story <N> - <title> (Priority: P<k>)`; it is not a unit` (code `unsupported-construct`). Each of the three opens a section without an id whose title is the heading text. A story unit has key and id `US<N>`, kind `req`, label `speckit:user-story`, the title group as title, and `attrs` `{ "priority": "P<k>" }`. In the body of a story unit an unmasked line exactly `**Acceptance Scenarios**:` starts a scenario block: blank lines are passed over, a line matching `^([0-9]+)\. (.+)$` starts the next item, the first other line or the end of the body ends the block. An item has continuation lines: unmasked lines that are not blank and start with two spaces or a tab, with the blank lines between them; a blank line belongs to the item only when a continuation line follows it; a masked line ends the item. The item's body text is group 2 of its line, then each continuation line without its first two spaces or its first tab, blank lines kept blank, one text line per source line, lowered with `first_line` = the item line. A block with at least one item consumes its start line; the item lines and their continuation lines reach the story's body text as empty lines. Scenario keys and ids are `US<N>-AC<M>`, M counting the items of all blocks of the story from 1; the title is the key; no label, no relations. A scenario unit's lines are its item line to its last continuation line.
- A block without an item leaves its start line as ordinary text in this entry; POLY-SPECKIT-RULES-1 turns it, and a start line outside a story, into construct lines. Scanning lives in the new module `crates/vibe-dialect/src/speckit/spec/scan.rs`, a child of `spec.rs` added for the 600-line budget; POLY-SPECKIT-SPEC-4 and POLY-SPECKIT-RULES-1 replace this file whole.
- `body.rs` gains `ItemUnit` and the field `BodyPlan::items`; an item unit becomes a child section of the section whose body holds it, after that section's blocks and before its child heading sections, and its origin follows the origin of that section.
- Gates the focused check does not run: gated crate, no `unwrap`/`expect` in production code (`group` returns `""` for a group that did not take part); every new file starts with `specmark::scope!`; `plans` carries a `#[spec]` edge. File budget 600: `scan.rs` ends near 160 lines, `spec.rs` near 175, `body.rs` near 215, `rules.rs` near 170, `lex.rs` near 305. Run `cargo test -p vibe-dialect` (the earlier speckit tests stay green), `cargo fmt --all`, `cargo clippy -p vibe-dialect --all-targets -- -D warnings`. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. In `speckit/lex.rs` change `use regex::Regex;` to `use regex::{Captures, Regex};` and append:
   ```rust
   /// The captures of `pattern` in `text`.
   pub fn captures<'t>(pattern: &Option<Regex>, text: &'t str) -> Option<Captures<'t>> {
       pattern.as_ref()?.captures(text)
   }

   /// Group `index` of `found`, or `""` when the group took no part in the match.
   pub fn group<'t>(found: &Captures<'t>, index: usize) -> &'t str {
       found.get(index).map_or("", |matched| matched.as_str())
   }
   ```
   Append to `speckit/rules.rs`:
   ```rust
   /// #RULE-MALFORMED-ID: `id` at `line` is not a valid `what`; `form` names the form.
   pub fn invalid_key(file: &str, id: &str, line: u32, what: &str, form: &str) -> Diagnostic {
       make(
           Severity::Error,
           codes::INVALID_KEY,
           file,
           Some((line, line)),
           format!("`{id}` at line {line} is not a valid {what}: {form}"),
       )
   }

   /// #RULE-AMBIGUOUS-STORY-NUMBER: the story number at `line` was used at line `first`.
   pub fn ambiguous_story(file: &str, number: &str, line: u32, first: u32) -> Diagnostic {
       make(
           Severity::Error,
           codes::AMBIGUOUS_KEY,
           file,
           Some((line, line)),
           format!("user story number {number} at line {line} is already used at line {first}; only line {first} gives the unit `US{number}`"),
       )
   }

   /// #RULE-STORY-HEADER-NEAR-MISS: a level-3 heading that starts like a story.
   pub fn story_header_near_miss(file: &str, line: u32) -> Diagnostic {
       make(
           Severity::Warning,
           codes::UNSUPPORTED_CONSTRUCT,
           file,
           Some((line, line)),
           format!("heading at line {line} starts like a user story but does not match `### User Story <N> - <title> (Priority: P<k>)`; it is not a unit"),
       )
   }
   ```
2. In `speckit/body.rs`: change `use vibe_specdoc::UnitKind;` to `use vibe_specdoc::{Relation, UnitKind};`; insert after the item `UnitHead`:
   ```rust
   /// A unit that an item line opens (a scenario, a functional requirement or a
   /// success criterion), with its continuation lines.
   #[derive(Debug, Clone, PartialEq, Eq)]
   pub struct ItemUnit {
       pub head: UnitHead,
       /// Index in `Lexed::lines` of the item line.
       pub first: usize,
       /// Index in `Lexed::lines` of its last line: the item line or its last
       /// continuation line.
       pub last: usize,
       /// Its body text, one text line per source line from `first` to `last`.
       pub text: String,
       pub relations: Vec<Relation>,
   }
   ```
   add to `BodyPlan`, after `consumed`, the field `pub items: Vec<ItemUnit>,` with the doc comment `/// The item units of the body in source order; they become the first child sections of the body's section.`; in `fn build`, directly after the line `out.diagnostics.extend(found);`, insert
   ```rust
       if let Some(plan) = plans.get(index + 1) {
           for item in &plan.items {
               section.sections.push(item_section(file, lexed, item, out));
           }
       }
   ```
   in `fn consumed` add the last alternative `|| plan.is_some_and(|plan| plan.items.iter().any(|item| (item.first..=item.last).contains(&index)))`; and append:
   ```rust
   /// The section of an item unit, lowered from its own body text; pushes its origin.
   fn item_section(file: &str, lexed: &Lexed, item: &ItemUnit, out: &mut Assembled) -> Section {
       let first = line_number(lexed, item.first);
       out.units.push(UnitOrigin {
           id: item.head.id.clone(),
           start_line: first,
           end_line: line_number(lexed, item.last),
           attrs: item.head.attrs.clone(),
       });
       let (blocks, found) = lower_blocks(&item.text, file, first);
       out.diagnostics.extend(found);
       Section {
           id: Some(item.head.id.clone()),
           title: item.head.title.clone(),
           kind: item.head.kind,
           key: Some(item.head.key.clone()),
           label: item.head.label.clone(),
           relations: item.relations.clone(),
           blocks,
           ..Section::default()
       }
   }
   ```
3. Create `crates/vibe-dialect/src/speckit/spec/scan.rs` with exactly this text:
   ```rust
   //! Reading the bodies of `spec.md` (PROP-083 section 4): the scenario blocks
   //! of the user stories, with the continuation lines of their items.

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#ACCEPTANCE-SCENARIOS-BLOCK");

   use std::collections::BTreeMap;
   use std::ops::Range;
   use std::sync::LazyLock;

   use regex::Regex;
   use specmark::spec;
   use vibe_specdoc::UnitKind;

   use super::STORY_LABEL;
   use crate::speckit::body::{BodyPlan, ItemUnit, UnitHead};
   use crate::speckit::lex::{Lexed, captures, group, pattern};

   static SCENARIO_ITEM: LazyLock<Option<Regex>> = LazyLock::new(|| pattern(r"^([0-9]+)\. (.+)$"));

   /// The line that starts a scenario block (#ACCEPTANCE-SCENARIOS-BLOCK).
   const SCENARIO_START: &str = "**Acceptance Scenarios**:";

   /// What the edition looks for in one body.
   #[derive(Debug, Clone, Copy, Default)]
   struct Role<'a> {
       /// The key of the user story unit whose body this is.
       story: Option<&'a str>,
   }

   /// The plan of every body of `spec.md`: `plans[0]` for the preamble and
   /// `plans[h + 1]` for the body of heading `h`.
   #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-083#ACCEPTANCE-SCENARIOS-BLOCK")]
   pub fn plans(lexed: &Lexed, heads: &[Option<UnitHead>]) -> Vec<BodyPlan> {
       let mut plans = vec![scan(lexed, lexed.body(None), Role::default())];
       for index in 0..lexed.headings.len() {
           plans.push(scan(lexed, lexed.body(Some(index)), role(heads, index)));
       }
       plans
   }

   fn role(heads: &[Option<UnitHead>], index: usize) -> Role<'_> {
       let head = heads.get(index).and_then(Option::as_ref);
       Role {
           story: head
               .filter(|head| head.label.as_deref() == Some(STORY_LABEL))
               .map(|head| head.key.as_str()),
       }
   }

   /// Read one body: the scenario blocks of a story body.
   fn scan(lexed: &Lexed, range: Range<usize>, role: Role<'_>) -> BodyPlan {
       let mut plan = BodyPlan::default();
       let mut scenarios = 0usize;
       let mut index = range.start;
       while index < range.end {
           let Some(line) = lexed.lines.get(index) else {
               break;
           };
           if let Some(story) = role.story.filter(|_| !line.masked && line.text == SCENARIO_START) {
               let drafts = scenario_block(lexed, index, range.end);
               if let Some(last) = drafts.last().map(|draft| draft.last) {
                   plan.consumed.push(index);
                   for draft in drafts {
                       scenarios += 1;
                       plan.items.push(scenario(story, scenarios, draft));
                   }
                   index = last + 1;
                   continue;
               }
           }
           index += 1;
       }
       plan
   }

   /// An item line and its continuation lines (#FUNCTIONAL-REQUIREMENT-CONTINUATION).
   struct Draft {
       first: usize,
       last: usize,
       /// One text line per source line from `first` to `last`: the item's own
       /// text, then each continuation line without its indentation, blank
       /// lines kept blank.
       lines: Vec<String>,
   }

   /// The item whose line is `first` and whose own text is `text`.
   fn item_lines(lexed: &Lexed, first: usize, end: usize, text: &str) -> Draft {
       let mut draft = Draft {
           first,
           last: first,
           lines: vec![text.to_string()],
       };
       let mut cursor = first + 1;
       while cursor < end {
           let Some(line) = lexed.lines.get(cursor) else {
               break;
           };
           if line.masked {
               break;
           }
           if line.is_blank() {
               cursor += 1;
               continue;
           }
           if !is_continuation(&line.text) {
               break;
           }
           while draft.lines.len() < cursor - first {
               draft.lines.push(String::new());
           }
           draft.lines.push(strip_indent(&line.text).to_string());
           draft.last = cursor;
           cursor += 1;
       }
       draft
   }

   /// A line that is not blank and starts with two spaces or a tab.
   fn is_continuation(text: &str) -> bool {
       !text.is_empty() && (text.starts_with("  ") || text.starts_with('\t'))
   }

   /// A continuation line without its first two spaces or its first tab.
   fn strip_indent(text: &str) -> &str {
       text.strip_prefix("  ")
           .or_else(|| text.strip_prefix('\t'))
           .unwrap_or(text)
   }

   /// The items of the scenario block that starts at line `start`
   /// (#ACCEPTANCE-SCENARIOS-BLOCK); empty when no item follows.
   fn scenario_block(lexed: &Lexed, start: usize, end: usize) -> Vec<Draft> {
       let mut drafts = Vec::new();
       let mut cursor = start + 1;
       while cursor < end {
           let Some(line) = lexed.lines.get(cursor) else {
               break;
           };
           if line.masked {
               break;
           }
           if line.is_blank() {
               cursor += 1;
               continue;
           }
           let Some(found) = captures(&SCENARIO_ITEM, &line.text) else {
               break;
           };
           let draft = item_lines(lexed, cursor, end, group(&found, 2));
           cursor = draft.last + 1;
           drafts.push(draft);
       }
       drafts
   }

   /// The unit of the `position`-th scenario item of the story `story`
   /// (#ACCEPTANCE-SCENARIO-ITEM, #ACCEPTANCE-SCENARIO-KEY).
   fn scenario(story: &str, position: usize, draft: Draft) -> ItemUnit {
       let key = format!("{story}-AC{position}");
       ItemUnit {
           head: UnitHead {
               id: key.clone(),
               key: key.clone(),
               kind: Some(UnitKind::Scenario),
               label: None,
               title: key,
               attrs: BTreeMap::new(),
           },
           first: draft.first,
           last: draft.last,
           text: draft.lines.join("\n"),
           relations: Vec::new(),
       }
   }
   ```
4. In `speckit/spec.rs`: add the line `pub mod scan;` directly after the `specmark::scope!` line; change `use super::body::{Assembled, BodyPlan, UnitHead, assemble};` to `use super::body::{Assembled, UnitHead, assemble};`, `use super::lex::{Heading, Lexed, Line, Outline, is_match, lex, pattern};` to `use super::lex::{Heading, Lexed, Line, Outline, captures, group, is_match, lex, pattern};` and add `use vibe_specdoc::UnitKind;`; after the static `ASSUMPTIONS` add
   ```rust
   static STORY_HEADER: LazyLock<Option<Regex>> = LazyLock::new(|| {
       pattern(r"^### User Story ([0-9]+) - (.+) \(Priority: (P[0-9]+)\)\s*$")
   });

   /// The label of a user story unit.
   pub const STORY_LABEL: &str = "speckit:user-story";
   ```
   in `lower_spec` replace `let plans = vec![BodyPlan::default(); lexed.headings.len() + 1];` with `let plans = scan::plans(&lexed, &heads);`; replace `fn heads` with
   ```rust
   /// The unit each heading opens, if any: a user story or a plain unit.
   fn heads(
       source: &str,
       lexed: &Lexed,
       keys: &mut Keys,
       diagnostics: &mut Vec<Diagnostic>,
   ) -> Vec<Option<UnitHead>> {
       let mut stories: BTreeMap<String, u32> = BTreeMap::new();
       let mut heads = Vec::with_capacity(lexed.headings.len());
       for heading in &lexed.headings {
           let Some(line) = lexed.lines.get(heading.line) else {
               heads.push(None);
               continue;
           };
           let head = story(source, line, heading, &mut stories, diagnostics)
               .or_else(|| plain_unit(source, line, heading, keys, diagnostics));
           heads.push(head);
       }
       heads
   }
   ```
   and append
   ```rust
   /// #USER-STORY-HEADER: the header opens the unit `US<N>` unless its number is
   /// malformed (#RULE-MALFORMED-ID) or already used (#RULE-AMBIGUOUS-STORY-NUMBER);
   /// a level-3 heading that only starts like one is reported
   /// (#RULE-STORY-HEADER-NEAR-MISS).
   fn story(
       source: &str,
       line: &Line,
       heading: &Heading,
       stories: &mut BTreeMap<String, u32>,
       diagnostics: &mut Vec<Diagnostic>,
   ) -> Option<UnitHead> {
       let Some(found) = captures(&STORY_HEADER, &line.text) else {
           if heading.level == 3 && heading.text.starts_with("User Story ") {
               diagnostics.push(rules::story_header_near_miss(source, line.number));
           }
           return None;
       };
       let number = group(&found, 1);
       if number.starts_with('0') {
           diagnostics.push(rules::invalid_key(
               source,
               number,
               line.number,
               "user story number",
               "write it without a leading zero",
           ));
           return None;
       }
       if let Some(first) = stories.get(number) {
           diagnostics.push(rules::ambiguous_story(source, number, line.number, *first));
           return None;
       }
       stories.insert(number.to_string(), line.number);
       let key = format!("US{number}");
       let mut attrs = BTreeMap::new();
       attrs.insert("priority".to_string(), group(&found, 3).to_string());
       Some(UnitHead {
           id: key.clone(),
           key,
           kind: Some(UnitKind::Req),
           label: Some(STORY_LABEL.to_string()),
           title: group(&found, 2).to_string(),
           attrs,
       })
   }
   ```
5. Create `crates/vibe-dialect/tests/speckit_stories.rs` with exactly this text:
   ```rust
   //! User stories and their acceptance scenarios (PROP-083 section 4).

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#USER-STORY-HEADER");

   use std::collections::BTreeMap;

   use vibe_dialect::{
       Diagnostic, Lowered, LoweredDocument, LoweringRecipe, Severity, SourceFile, SourceTree, recipe,
   };

   const SOURCE: &str = "specs/007-remember-me/spec.md";

   const SPEC: &str = concat!(
       "# Feature Specification: Remember me\n",
       "\n",
       "## User Scenarios & Testing *(mandatory)*\n",
       "\n",
       "### User Story 1 - Stay signed in (Priority: P1)\n",
       "\n",
       "A returning user stays signed in.\n",
       "\n",
       "**Acceptance Scenarios**:\n",
       "\n",
       "1. **Given** a remembered user, **When** they return, **Then** they are signed in.\n",
       "  The session is renewed.\n",
       "\n",
       "1. **Given** an expired session, **When** they return, **Then** they sign in again.\n",
       "\n",
       "More text of the story.\n",
       "\n",
       "**Acceptance Scenarios**:\n",
       "\n",
       "3. **Given** a shared device, **When** the user signs out, **Then** nobody is signed in.\n",
       "\n",
       "---\n",
       "\n",
       "### User Story 2 - Sign out (everywhere) (Priority: P2)\n",
       "\n",
       "A user ends every session.\n",
       "\n",
       "### User Story 01 - Leading zero (Priority: P3)\n",
       "\n",
       "### User Story 1 - Same number (Priority: P3)\n",
       "\n",
       "**Acceptance Scenarios**:\n",
       "\n",
       "1. **Given** nothing, **When** nothing, **Then** nothing.\n",
       "\n",
       "### User Story 3: Missing dash (Priority: P1)\n",
   );

   const SPEC_XML: &str = concat!(
       "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
       "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
       "  <title>Remember me</title>\n",
       "  <section title=\"User Scenarios &amp; Testing *(mandatory)*\">\n",
       "    <US1 title=\"Stay signed in\" kind=\"req\" key=\"US1\" label=\"speckit:user-story\">\n",
       "      <p>A returning user stays signed in.</p>\n",
       "      <p>More text of the story.</p>\n",
       "      <US1-AC1 title=\"US1-AC1\" kind=\"scenario\" key=\"US1-AC1\">\n",
       "        <p>**Given** a remembered user, **When** they return, **Then** they are signed in.\n",
       "The session is renewed.</p>\n",
       "      </US1-AC1>\n",
       "      <US1-AC2 title=\"US1-AC2\" kind=\"scenario\" key=\"US1-AC2\">\n",
       "        <p>**Given** an expired session, **When** they return, **Then** they sign in again.</p>\n",
       "      </US1-AC2>\n",
       "      <US1-AC3 title=\"US1-AC3\" kind=\"scenario\" key=\"US1-AC3\">\n",
       "        <p>**Given** a shared device, **When** the user signs out, **Then** nobody is signed in.</p>\n",
       "      </US1-AC3>\n",
       "    </US1>\n",
       "    <US2 title=\"Sign out (everywhere)\" kind=\"req\" key=\"US2\" label=\"speckit:user-story\">\n",
       "      <p>A user ends every session.</p>\n",
       "    </US2>\n",
       "    <section title=\"User Story 01 - Leading zero (Priority: P3)\">\n",
       "    </section>\n",
       "    <section title=\"User Story 1 - Same number (Priority: P3)\">\n",
       "      <p>**Acceptance Scenarios**:</p>\n",
       "      <list ordered=\"true\">\n",
       "        <item>**Given** nothing, **When** nothing, **Then** nothing.</item>\n",
       "      </list>\n",
       "    </section>\n",
       "    <section title=\"User Story 3: Missing dash (Priority: P1)\">\n",
       "    </section>\n",
       "  </section>\n",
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

   fn only_document(lowered: &Lowered) -> &LoweredDocument {
       assert_eq!(lowered.documents.len(), 1);
       &lowered.documents[0]
   }

   fn xml(document: &LoweredDocument) -> String {
       let written = vibe_specdoc::to_xml(&document.doc);
       assert_eq!(vibe_specdoc::from_xml(&written).expect("lowered XML reads back"), document.doc);
       written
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
   fn stories_and_their_scenarios_become_units() {
       let lowered = lower(&[(SOURCE, SPEC)]);
       let spec = only_document(&lowered);
       assert_eq!(xml(spec), SPEC_XML);
       let units: Vec<(&str, u32, u32)> = spec
           .units
           .iter()
           .map(|unit| (unit.id.as_str(), unit.start_line, unit.end_line))
           .collect();
       assert_eq!(
           units,
           vec![
               ("US1", 5, 20),
               ("US1-AC1", 11, 12),
               ("US1-AC2", 14, 14),
               ("US1-AC3", 20, 20),
               ("US2", 24, 26),
           ]
       );
       let priority = |value: &str| BTreeMap::from([("priority".to_string(), value.to_string())]);
       assert_eq!(spec.units[0].attrs, priority("P1"));
       assert!(spec.units[1..4].iter().all(|unit| unit.attrs.is_empty()));
       assert_eq!(spec.units[4].attrs, priority("P2"));
       assert_eq!(
           lowered.diagnostics,
           vec![
               diagnostic(Severity::Error, "invalid-key", 28, "`01` at line 28 is not a valid user story number: write it without a leading zero"),
               diagnostic(Severity::Error, "ambiguous-key", 30, "user story number 1 at line 30 is already used at line 5; only line 5 gives the unit `US1`"),
               diagnostic(Severity::Warning, "unsupported-construct", 36, "heading at line 36 starts like a user story but does not match `### User Story <N> - <title> (Priority: P<k>)`; it is not a unit"),
           ]
       );
   }

   #[test]
   fn a_story_header_may_end_with_unicode_spaces() {
       let lowered = lower(&[(
           "specs/008-wide/spec.md",
           "### User Story 4 - Wide space (Priority: P2)\u{3000}\n\nText.\n",
       )]);
       let spec = only_document(&lowered);
       assert_eq!(spec.units.len(), 1);
       assert_eq!(spec.units[0].id, "US4");
       assert_eq!(spec.units[0].attrs.get("priority").map(String::as_str), Some("P2"));
       assert_eq!(spec.doc.sections[0].title, "Wide space");
       assert!(lowered.diagnostics.is_empty());
   }
   ```
6. Run the check (2 passed), then `cargo test -p vibe-dialect`, `cargo fmt --all`, `cargo clippy -p vibe-dialect --all-targets -- -D warnings`. In `vibevm/vibespecs/common/PROP-083-speckit-dialect.xml` change `status="spec/done"` to `status="impl/done"` in exactly these opening tags (each occurs once): `<USER-STORY-HEADER fact="true" status="spec/done">`, `<USER-STORY-KEY fact="true" status="spec/done">`, `<USER-STORY-PRIORITY fact="true" status="spec/done">`, `<ACCEPTANCE-SCENARIO-ITEM fact="true" status="spec/done">`, `<ACCEPTANCE-SCENARIO-KEY fact="true" status="spec/done">`, `<RULE-AMBIGUOUS-STORY-NUMBER fact="true" status="spec/done">`, `<RULE-STORY-HEADER-NEAR-MISS fact="true" status="spec/done">`. Change no other byte. Commit the Write list together.

**Not in this entry.** Functional requirements and success criteria (POLY-SPECKIT-SPEC-4), construct lines and their diagnostics, including the empty scenario block and a scenario block outside a story (POLY-SPECKIT-RULES-1), questions (POLY-SPECKIT-QUESTIONS-1), and any reading of the priority beyond the `attrs` of the unit.

Entries that write `crates/vibe-dialect/src/speckit/lex.rs`, `crates/vibe-dialect/src/speckit/body.rs`, `crates/vibe-dialect/src/speckit/spec.rs`, `crates/vibe-dialect/src/speckit/spec/scan.rs`, `crates/vibe-dialect/src/speckit/rules.rs` or `vibevm/vibespecs/common/PROP-083-speckit-dialect.xml` run one after another.
