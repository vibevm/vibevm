# POLY-SPECKIT-SPEC-4

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** In a lowered `spec.md` every item `- **FR-<digits>**: <text>` in the body of a `### Functional Requirements` section and every item `- **SC-<digits>**: <text>` in the body of `## Success Criteria` or of a level-3 section inside it that is no unit becomes a child unit of kind `req` (labels `speckit:functional-requirement` and `speckit:success-criterion`, key, id and title the item id) with its indented continuation lines, its line range, and one relation per trailer `[<verb> spec://…#…]` taken off the end of its last line; text between items stays a block of the section before the units; a repeated id gives `duplicate-key` and an id of the wrong form `invalid-key`, both leaving the line as text.

**Write.** `crates/vibe-dialect/src/speckit/spec.rs`, `crates/vibe-dialect/src/speckit/spec/scan.rs`, `crates/vibe-dialect/tests/speckit_requirements.rs` (new), `vibevm/vibespecs/common/PROP-083-speckit-dialect.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-dialect --test speckit_requirements`

**Depends on.** POLY-SPECKIT-SPEC-3, POLY-MODEL-RELATES

**Read first.**
- `crates/vibe-dialect/src/speckit/spec/scan.rs` (POLY-SPECKIT-SPEC-3): the whole file; this entry replaces it.
- `crates/vibe-dialect/src/speckit/spec.rs`: `lower_spec` (the line `let plans = scan::plans(&lexed, &heads);`), `STORY_LABEL`.
- `crates/vibe-dialect/src/speckit/body.rs`: `ItemUnit`, `UnitHead`, `BodyPlan`.
- `crates/vibe-dialect/src/speckit/rules.rs`: `Keys::claim`, `duplicate_key`, `invalid_key`.
- `crates/vibe-specdoc/src/doc/unit.rs` (POLY-MODEL-ATTRS): `Relation { verb, target }`, `RelationVerb::parse`; `crates/vibe-specdoc/src/xml_out.rs` (POLY-MODEL-RELATES): a relation is written as `<relates verb=".." ref=".."/>` after the status and before the blocks.
- `crates/vibe-dialect/tests/speckit_stories.rs` (POLY-SPECKIT-SPEC-3): the test helpers to copy.
- `vibevm/vibespecs/common/PROP-083-speckit-dialect.xml`: FUNCTIONAL-REQUIREMENTS-SECTION, FUNCTIONAL-REQUIREMENT-ITEM, FUNCTIONAL-REQUIREMENT-CONTINUATION, SUCCESS-CRITERIA-SECTION, SUCCESS-CRITERION-ITEM, RELATION-TRAILERS, BLOCKS-BEFORE-CHILDREN, UNIT-LINE-RANGES, RULE-DUPLICATE-ID, RULE-MALFORMED-ID (cases two and three).

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-083#FUNCTIONAL-REQUIREMENTS-SECTION`, `#FUNCTIONAL-REQUIREMENT-ITEM`, `#SUCCESS-CRITERIA-SECTION`, `#SUCCESS-CRITERION-ITEM`, `#BLOCKS-BEFORE-CHILDREN`, `#UNIT-LINE-RANGES`, and in part `#RELATION-TRAILERS` (both of its patterns are applied here; the report of an invalid trailer is POLY-SPECKIT-RULES-2), `#FUNCTIONAL-REQUIREMENT-CONTINUATION` (the lazy line is POLY-SPECKIT-RULES-1), `#RULE-DUPLICATE-ID`, `#RULE-MALFORMED-ID`. Status: FUNCTIONAL-REQUIREMENTS-SECTION, FUNCTIONAL-REQUIREMENT-ITEM, SUCCESS-CRITERIA-SECTION, SUCCESS-CRITERION-ITEM, BLOCKS-BEFORE-CHILDREN and UNIT-LINE-RANGES become impl/done in this entry (step 4).

**Decisions already made.**
- The check before and after the work: today there is no test target `speckit_requirements`, so cargo fails and the wrapper exits non-zero. After the work three tests run and pass.
- The rules, restated. A functional requirements section is opened by a heading line matching `^### Functional Requirements( \*\([^)]*\)\*)?$`; a success criteria section by `^## Success Criteria( \*\([^)]*\)\*)?$`. Functional requirement items (`^- \*\*(FR-[0-9]{3,})\*\*: (.+)$`) are read in the body of a functional requirements section; success criterion items (`^- \*\*(SC-[0-9]{3,})\*\*: (.+)$`) in the body of a success criteria section and of every level-3 section inside it that is not a unit; a level-3 functional requirements section inside a success criteria section reads both. An item opens a unit of kind `req` whose key, id and title are group 1, with the label of its form, as a direct child of the section whose body holds it; its continuation lines follow the rule of POLY-SPECKIT-SPEC-3 (`item_lines`); its body text is group 2 and the stripped continuation lines. Relation trailers: while the last line of the item's text (the item line's own text when it has no continuation line, else its last continuation line without indentation) matches `[ \t]*\[(refines|references|supersedes|serves) (spec://[^\s\[\]#]+#[^\s\[\]]+)\]$` and its second group, the address, as a whole matches `^spec://(?:[^/#.~]+|[^/#~]*\.[^/#~]*/[^/#@~][^/#~]*)(?:/[^/#~]+)+#[A-Za-z][A-Za-z0-9_-]*(?:\.[A-Za-z][A-Za-z0-9_-]*)*$` (the address form of PROP-082 RELATION-LINES, which `vibe_spec::SpecAddress::parse` accepts with its anchor), the match is cut off and becomes a relation with that verb and target; the first trailer from the end whose address breaks the second pattern stops the loop, so it and every trailer before it stay text (POLY-SPECKIT-RULES-2 reports it); the relations keep the left-to-right order of their trailers. A key that an earlier line of the file already opened gives the Error ``{key}` at line {line} repeats `{key}` of line {first}; only line {first} counts`` (`duplicate-key`); that item line and its continuation lines stay body text of the section. In a functional requirements body a line matching `^- \*\*(FR-[^*]*)\*\*: (.+)$` that is no item gives ``{id}` at line {line} is not a valid functional requirement id: the form is FR- followed by at least three digits`` (`invalid-key`) and stays text; in a success criteria body the same holds for `^- \*\*(SC-[^*]*)\*\*: (.+)$` with `success criterion id` and `the form is SC- followed by at least three digits`.
- Scanning keeps its state in a private struct `Scan` that holds the source, the lexed file, the body's end, its role, `&mut Keys`, `&mut Vec<Diagnostic>`, the plan and the scenario count, so no function has more than six parameters (clippy `too_many_arguments`). `plans` gains the parameters `source`, `keys` and `diagnostics`; `lower_spec` passes its own.
- Gates the focused check does not run: gated crate, no `unwrap`/`expect` in production code; `scan.rs` keeps its `specmark::scope!` and `plans` its `#[spec]` edge. File budget 600: `scan.rs` ends near 330 lines. Run `cargo test -p vibe-dialect` (the earlier speckit tests stay green), `cargo fmt --all`, `cargo clippy -p vibe-dialect --all-targets -- -D warnings`. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Replace `crates/vibe-dialect/src/speckit/spec/scan.rs` with exactly this text:
   ```rust
   //! Reading the bodies of `spec.md` (PROP-083 section 4): the scenario blocks
   //! of the user stories, the functional requirement and success criterion
   //! items, their continuation lines and their relation trailers.

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#ACCEPTANCE-SCENARIOS-BLOCK");

   use std::collections::BTreeMap;
   use std::sync::LazyLock;

   use regex::Regex;
   use specmark::spec;
   use vibe_specdoc::{Relation, RelationVerb, UnitKind};

   use super::STORY_LABEL;
   use crate::diagnostic::Diagnostic;
   use crate::speckit::body::{BodyPlan, ItemUnit, UnitHead};
   use crate::speckit::lex::{Lexed, Line, captures, group, is_match, pattern};
   use crate::speckit::rules::{self, Keys};

   static SCENARIO_ITEM: LazyLock<Option<Regex>> = LazyLock::new(|| pattern(r"^([0-9]+)\. (.+)$"));
   static FR_SECTION: LazyLock<Option<Regex>> =
       LazyLock::new(|| pattern(r"^### Functional Requirements( \*\([^)]*\)\*)?$"));
   static SC_SECTION: LazyLock<Option<Regex>> =
       LazyLock::new(|| pattern(r"^## Success Criteria( \*\([^)]*\)\*)?$"));
   static FR_ITEM: LazyLock<Option<Regex>> =
       LazyLock::new(|| pattern(r"^- \*\*(FR-[0-9]{3,})\*\*: (.+)$"));
   static SC_ITEM: LazyLock<Option<Regex>> =
       LazyLock::new(|| pattern(r"^- \*\*(SC-[0-9]{3,})\*\*: (.+)$"));
   static FR_SHAPE: LazyLock<Option<Regex>> =
       LazyLock::new(|| pattern(r"^- \*\*(FR-[^*]*)\*\*: (.+)$"));
   static SC_SHAPE: LazyLock<Option<Regex>> =
       LazyLock::new(|| pattern(r"^- \*\*(SC-[^*]*)\*\*: (.+)$"));
   static TRAILER: LazyLock<Option<Regex>> = LazyLock::new(|| {
       pattern(r"[ \t]*\[(refines|references|supersedes|serves) (spec://[^\s\[\]#]+#[^\s\[\]]+)\]$")
   });
   static ADDRESS: LazyLock<Option<Regex>> = LazyLock::new(|| {
       pattern(r"^spec://(?:[^/#.~]+|[^/#~]*\.[^/#~]*/[^/#@~][^/#~]*)(?:/[^/#~]+)+#[A-Za-z][A-Za-z0-9_-]*(?:\.[A-Za-z][A-Za-z0-9_-]*)*$")
   });

   /// The line that starts a scenario block (#ACCEPTANCE-SCENARIOS-BLOCK).
   const SCENARIO_START: &str = "**Acceptance Scenarios**:";
   /// The label of a functional requirement unit.
   const REQUIREMENT_LABEL: &str = "speckit:functional-requirement";
   /// The label of a success criterion unit.
   const CRITERION_LABEL: &str = "speckit:success-criterion";

   /// What the edition looks for in one body.
   #[derive(Debug, Clone, Copy, Default)]
   struct Role<'a> {
       /// The key of the user story unit whose body this is.
       story: Option<&'a str>,
       /// The body of a functional requirements section (#FUNCTIONAL-REQUIREMENTS-SECTION).
       requirements: bool,
       /// A body that #SUCCESS-CRITERIA-SECTION names.
       criteria: bool,
   }

   /// The plan of every body of `spec.md`: `plans[0]` for the preamble and
   /// `plans[h + 1]` for the body of heading `h`.
   #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-083#ACCEPTANCE-SCENARIOS-BLOCK")]
   pub fn plans(
       source: &str,
       lexed: &Lexed,
       heads: &[Option<UnitHead>],
       keys: &mut Keys,
       diagnostics: &mut Vec<Diagnostic>,
   ) -> Vec<BodyPlan> {
       let mut plans = Vec::with_capacity(lexed.headings.len() + 1);
       plans.push(scan(source, lexed, None, Role::default(), keys, diagnostics));
       for index in 0..lexed.headings.len() {
           let role = role(lexed, heads, index);
           plans.push(scan(source, lexed, Some(index), role, keys, diagnostics));
       }
       plans
   }

   /// The role of the body of heading `index`.
   fn role<'a>(lexed: &Lexed, heads: &'a [Option<UnitHead>], index: usize) -> Role<'a> {
       let head = heads.get(index).and_then(Option::as_ref);
       let Some(heading) = lexed.headings.get(index) else {
           return Role::default();
       };
       let inside_criteria = heading
           .parent
           .and_then(|parent| lexed.headings.get(parent))
           .is_some_and(|parent| is_match(&SC_SECTION, line_text(lexed, parent.line)));
       Role {
           story: head
               .filter(|head| head.label.as_deref() == Some(STORY_LABEL))
               .map(|head| head.key.as_str()),
           requirements: is_match(&FR_SECTION, line_text(lexed, heading.line)),
           criteria: is_match(&SC_SECTION, line_text(lexed, heading.line))
               || (heading.level == 3 && head.is_none() && inside_criteria),
       }
   }

   /// The text of line `index`.
   fn line_text(lexed: &Lexed, index: usize) -> &str {
       lexed.lines.get(index).map_or("", |line| line.text.as_str())
   }

   /// Read the body of `heading` (`None`: the preamble).
   fn scan(
       source: &str,
       lexed: &Lexed,
       heading: Option<usize>,
       role: Role<'_>,
       keys: &mut Keys,
       diagnostics: &mut Vec<Diagnostic>,
   ) -> BodyPlan {
       let range = lexed.body(heading);
       let mut reader = Scan {
           source,
           lexed,
           end: range.end,
           role,
           keys,
           diagnostics,
           plan: BodyPlan::default(),
           scenarios: 0,
       };
       reader.run(range.start);
       reader.plan
   }

   /// The state of reading one body.
   struct Scan<'a, 'b> {
       source: &'a str,
       lexed: &'a Lexed,
       /// Index of the first line after the body.
       end: usize,
       role: Role<'a>,
       keys: &'b mut Keys,
       diagnostics: &'b mut Vec<Diagnostic>,
       plan: BodyPlan,
       /// The scenario items of the story read so far.
       scenarios: usize,
   }

   impl Scan<'_, '_> {
       /// Read the lines of the body from `start` on.
       fn run(&mut self, start: usize) {
           let lexed = self.lexed;
           let mut index = start;
           while index < self.end {
               let Some(line) = lexed.lines.get(index) else {
                   break;
               };
               if line.masked || line.is_blank() {
                   index += 1;
               } else if line.text == SCENARIO_START {
                   index = self.scenario_start(index);
               } else if let Some(found) = item_form(self.role, &line.text) {
                   index = self.item(index, line, found);
               } else {
                   self.other_line(line);
                   index += 1;
               }
           }
       }

       /// A line `**Acceptance Scenarios**:` at `index`; gives the index to go on from.
       fn scenario_start(&mut self, index: usize) -> usize {
           let Some(story) = self.role.story else {
               return index + 1;
           };
           let drafts = scenario_block(self.lexed, index, self.end);
           let Some(last) = drafts.last().map(|draft| draft.last) else {
               return index + 1;
           };
           self.plan.consumed.push(index);
           for draft in drafts {
               self.scenarios += 1;
               self.plan.items.push(scenario(story, self.scenarios, draft));
           }
           last + 1
       }

       /// A functional requirement or success criterion item at `index`
       /// (#FUNCTIONAL-REQUIREMENT-ITEM, #SUCCESS-CRITERION-ITEM); gives the
       /// index to go on from.
       fn item(&mut self, index: usize, line: &Line, found: Found<'_>) -> usize {
           let draft = item_lines(self.lexed, index, self.end, found.text);
           let next = draft.last + 1;
           match self.keys.claim(found.key, line.number) {
               Ok(()) => self.plan.items.push(requirement(found.key, found.label, draft)),
               Err(first) => self.diagnostics.push(rules::duplicate_key(
                   self.source,
                   found.key,
                   line.number,
                   first,
               )),
           }
           next
       }

       /// A line that is no item: an id of the wrong form gives
       /// #RULE-MALFORMED-ID and the line stays text.
       fn other_line(&mut self, line: &Line) {
           if self.role.requirements
               && let Some(found) = captures(&FR_SHAPE, &line.text)
           {
               self.diagnostics.push(rules::invalid_key(
                   self.source,
                   group(&found, 1),
                   line.number,
                   "functional requirement id",
                   "the form is FR- followed by at least three digits",
               ));
           } else if self.role.criteria
               && let Some(found) = captures(&SC_SHAPE, &line.text)
           {
               self.diagnostics.push(rules::invalid_key(
                   self.source,
                   group(&found, 1),
                   line.number,
                   "success criterion id",
                   "the form is SC- followed by at least three digits",
               ));
           }
       }
   }

   /// An item line of this body: its key, its own text and its label.
   struct Found<'t> {
       key: &'t str,
       text: &'t str,
       label: &'static str,
   }

   /// The item that `text` opens in a body of `role`, if any.
   fn item_form<'t>(role: Role<'_>, text: &'t str) -> Option<Found<'t>> {
       if role.requirements
           && let Some(found) = captures(&FR_ITEM, text)
       {
           return Some(Found {
               key: group(&found, 1),
               text: group(&found, 2),
               label: REQUIREMENT_LABEL,
           });
       }
       if role.criteria
           && let Some(found) = captures(&SC_ITEM, text)
       {
           return Some(Found {
               key: group(&found, 1),
               text: group(&found, 2),
               label: CRITERION_LABEL,
           });
       }
       None
   }

   /// The unit of a requirement or criterion item, its relation trailers taken
   /// off the end of its last line (#RELATION-TRAILERS).
   fn requirement(key: &str, label: &str, mut draft: Draft) -> ItemUnit {
       let relations = draft.lines.last_mut().map(take_trailers).unwrap_or_default();
       ItemUnit {
           head: UnitHead {
               id: key.to_string(),
               key: key.to_string(),
               kind: Some(UnitKind::Req),
               label: Some(label.to_string()),
               title: key.to_string(),
               attrs: BTreeMap::new(),
           },
           first: draft.first,
           last: draft.last,
           text: draft.lines.join("\n"),
           relations,
       }
   }

   /// Cut the relation trailers off the end of `line`; a trailer whose address
   /// breaks the address form stops the loop and stays text, with every
   /// trailer before it. The relations keep the left-to-right order of their
   /// trailers.
   fn take_trailers(line: &mut String) -> Vec<Relation> {
       let mut relations = Vec::new();
       while let Some(found) = captures(&TRAILER, line.as_str()) {
           let Some(verb) = RelationVerb::parse(group(&found, 1)) else {
               break;
           };
           let target = group(&found, 2).to_string();
           if !is_match(&ADDRESS, &target) {
               break;
           }
           let start = found.get(0).map_or(line.len(), |whole| whole.start());
           line.truncate(start);
           relations.push(Relation { verb, target });
       }
       relations.reverse();
       relations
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
2. In `crates/vibe-dialect/src/speckit/spec.rs` replace the line `let plans = scan::plans(&lexed, &heads);` with `let plans = scan::plans(source, &lexed, &heads, &mut keys, &mut diagnostics);`. Change nothing else in the file.
3. Create `crates/vibe-dialect/tests/speckit_requirements.rs` with exactly this text:
   ```rust
   //! Functional requirements and success criteria with continuation lines and
   //! relation trailers (PROP-083 section 4).

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#FUNCTIONAL-REQUIREMENT-ITEM");

   use vibe_dialect::{
       Diagnostic, Lowered, LoweredDocument, LoweringRecipe, Severity, SourceFile, SourceTree, recipe,
   };

   const SOURCE: &str = "specs/003-export/spec.md";

   const SPEC: &str = concat!(
       "# Feature Specification: Export\n",
       "\n",
       "## Requirements *(mandatory)*\n",
       "\n",
       "### Functional Requirements\n",
       "\n",
       "- **FR-001**: System MUST export a report as CSV.\n",
       "  It MUST name the file after the report.\n",
       "\n",
       "  A PDF export MUST carry page numbers. [refines spec://org.acme/reports/openspec/export#Report_formats] [serves spec://org.acme/reports/speckit/001-goals/spec#SC-002]\n",
       "\n",
       "Text between the items.\n",
       "\n",
       "- **FR-002**: System SHALL keep the export for 7 days.\n",
       "- **FR-001**: System MUST NOT count twice.\n",
       "- **FR-01**: System MUST reject a short id.\n",
       "\n",
       "## Success Criteria *(mandatory)*\n",
       "\n",
       "- **SC-001**: Exports finish within 10 seconds.\n",
       "\n",
       "### Measurable Outcomes\n",
       "\n",
       "- **SC-002**: 95% of exports open without errors. [references spec://org.acme/reports/speckit/001-goals/spec#SC-001]\n",
   );

   const SPEC_XML: &str = concat!(
       "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
       "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
       "  <title>Export</title>\n",
       "  <section title=\"Requirements *(mandatory)*\">\n",
       "    <section title=\"Functional Requirements\">\n",
       "      <p>Text between the items.</p>\n",
       "      <list ordered=\"false\">\n",
       "        <item>**FR-001**: System MUST NOT count twice.</item>\n",
       "        <item>**FR-01**: System MUST reject a short id.</item>\n",
       "      </list>\n",
       "      <FR-001 title=\"FR-001\" kind=\"req\" key=\"FR-001\" label=\"speckit:functional-requirement\">\n",
       "        <relates verb=\"refines\" ref=\"spec://org.acme/reports/openspec/export#Report_formats\"/>\n",
       "        <relates verb=\"serves\" ref=\"spec://org.acme/reports/speckit/001-goals/spec#SC-002\"/>\n",
       "        <p>System MUST export a report as CSV.\n",
       "It MUST name the file after the report.</p>\n",
       "        <p>A PDF export MUST carry page numbers.</p>\n",
       "      </FR-001>\n",
       "      <FR-002 title=\"FR-002\" kind=\"req\" key=\"FR-002\" label=\"speckit:functional-requirement\">\n",
       "        <p>System SHALL keep the export for 7 days.</p>\n",
       "      </FR-002>\n",
       "    </section>\n",
       "  </section>\n",
       "  <section title=\"Success Criteria *(mandatory)*\">\n",
       "    <SC-001 title=\"SC-001\" kind=\"req\" key=\"SC-001\" label=\"speckit:success-criterion\">\n",
       "      <p>Exports finish within 10 seconds.</p>\n",
       "    </SC-001>\n",
       "    <section title=\"Measurable Outcomes\">\n",
       "      <SC-002 title=\"SC-002\" kind=\"req\" key=\"SC-002\" label=\"speckit:success-criterion\">\n",
       "        <relates verb=\"references\" ref=\"spec://org.acme/reports/speckit/001-goals/spec#SC-001\"/>\n",
       "        <p>95% of exports open without errors.</p>\n",
       "      </SC-002>\n",
       "    </section>\n",
       "  </section>\n",
       "</spec>\n",
   );

   const BOTH: &str = concat!(
       "## Success Criteria\n",
       "\n",
       "### Functional Requirements\n",
       "\n",
       "- **FR-001**: System MUST log.\n",
       "\tEvery event MUST carry a time.\n",
       "- **SC-001**: Logs are complete.\n",
   );

   const BOTH_XML: &str = concat!(
       "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
       "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
       "  <title>005-log</title>\n",
       "  <section title=\"Success Criteria\">\n",
       "    <section title=\"Functional Requirements\">\n",
       "      <FR-001 title=\"FR-001\" kind=\"req\" key=\"FR-001\" label=\"speckit:functional-requirement\">\n",
       "        <p>System MUST log.\n",
       "Every event MUST carry a time.</p>\n",
       "      </FR-001>\n",
       "      <SC-001 title=\"SC-001\" kind=\"req\" key=\"SC-001\" label=\"speckit:success-criterion\">\n",
       "        <p>Logs are complete.</p>\n",
       "      </SC-001>\n",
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

   fn units(document: &LoweredDocument) -> Vec<(&str, u32, u32)> {
       document
           .units
           .iter()
           .map(|unit| (unit.id.as_str(), unit.start_line, unit.end_line))
           .collect()
   }

   fn error(code: &'static str, line: u32, message: &str) -> Diagnostic {
       Diagnostic {
           severity: Severity::Error,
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
   fn requirement_and_criterion_items_become_units_with_relations() {
       let lowered = lower(&[(SOURCE, SPEC)]);
       let spec = only_document(&lowered);
       assert_eq!(xml(spec), SPEC_XML);
       assert_eq!(
           units(spec),
           vec![("FR-001", 7, 10), ("FR-002", 14, 14), ("SC-001", 20, 20), ("SC-002", 24, 24)]
       );
       assert_eq!(
           lowered.diagnostics,
           vec![
               error("duplicate-key", 15, "`FR-001` at line 15 repeats `FR-001` of line 7; only line 7 counts"),
               error("invalid-key", 16, "`FR-01` at line 16 is not a valid functional requirement id: the form is FR- followed by at least three digits"),
           ]
       );
   }

   #[test]
   fn a_requirements_section_inside_success_criteria_reads_both_items() {
       let lowered = lower(&[("specs/005-log/spec.md", BOTH)]);
       let spec = only_document(&lowered);
       assert_eq!(xml(spec), BOTH_XML);
       assert_eq!(units(spec), vec![("FR-001", 5, 6), ("SC-001", 7, 7)]);
       assert!(lowered.diagnostics.is_empty());
   }

   #[test]
   fn a_trailer_whose_address_breaks_the_address_form_stays_text() {
       let lowered = lower(&[(
           "specs/006-form/spec.md",
           "### Functional Requirements\n\n- **FR-001**: System MUST log. [refines spec://org.acme/a/openspec/s#Kept] [refines spec://org.acme/a/openspec/s#9-not-an-anchor]\n",
       )]);
       let spec = only_document(&lowered);
       assert_eq!(
           xml(spec),
           concat!(
               "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
               "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
               "  <title>006-form</title>\n",
               "  <section title=\"Functional Requirements\">\n",
               "    <FR-001 title=\"FR-001\" kind=\"req\" key=\"FR-001\" label=\"speckit:functional-requirement\">\n",
               "      <p>System MUST log. [refines spec://org.acme/a/openspec/s#Kept] [refines spec://org.acme/a/openspec/s#9-not-an-anchor]</p>\n",
               "    </FR-001>\n",
               "  </section>\n",
               "</spec>\n",
           )
       );
       assert_eq!(units(spec), vec![("FR-001", 3, 3)]);
   }
   ```
   (The third test leaves the diagnostics alone on purpose: POLY-SPECKIT-RULES-2 later reports the kept trailer, and this test must stay green then.)
4. Run the check (3 passed), then `cargo test -p vibe-dialect`, `cargo fmt --all`, `cargo clippy -p vibe-dialect --all-targets -- -D warnings`. In `vibevm/vibespecs/common/PROP-083-speckit-dialect.xml` change `status="spec/done"` to `status="impl/done"` in exactly these opening tags (each occurs once): `<FUNCTIONAL-REQUIREMENTS-SECTION fact="true" status="spec/done">`, `<FUNCTIONAL-REQUIREMENT-ITEM fact="true" status="spec/done">`, `<SUCCESS-CRITERIA-SECTION fact="true" status="spec/done">`, `<SUCCESS-CRITERION-ITEM fact="true" status="spec/done">`, `<BLOCKS-BEFORE-CHILDREN fact="true" status="spec/done">`, `<UNIT-LINE-RANGES fact="true" status="spec/done">`. Change no other byte. Commit the Write list together.

**Not in this entry.** Construct lines (near-miss items, items outside their section, lazy continuation lines, scenario blocks outside a story or without items: POLY-SPECKIT-RULES-1), the modal-word and invalid-trailer warnings (POLY-SPECKIT-RULES-2), checking that a relation target resolves, and items in any file but `spec.md`.

Entries that write `crates/vibe-dialect/src/speckit/spec.rs`, `crates/vibe-dialect/src/speckit/spec/scan.rs` or `vibevm/vibespecs/common/PROP-083-speckit-dialect.xml` run one after another.
