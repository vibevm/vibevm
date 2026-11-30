# POLY-SPECKIT-RULES-1

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** In a lowered `spec.md` every construct line — an item that nearly has the form of a requirement or criterion item, a requirement or criterion item outside its section, an unindented line directly after an item, a line `**Acceptance Scenarios**:` outside a story or without a following numbered item — stays in the section or unit whose body holds it as a `text` fence between the blocks lowered from the lines before and after it, and gets an `unsupported-construct` warning naming its line.

**Write.** `crates/vibe-dialect/src/speckit/body.rs`, `crates/vibe-dialect/src/speckit/spec/scan.rs`, `crates/vibe-dialect/src/speckit/rules.rs`, `crates/vibe-dialect/tests/speckit_constructs.rs` (new), `vibevm/vibespecs/common/PROP-083-speckit-dialect.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-dialect --test speckit_constructs`

**Depends on.** POLY-SPECKIT-SPEC-4

**Read first.**
- `crates/vibe-dialect/src/speckit/spec/scan.rs` (POLY-SPECKIT-SPEC-4): the whole file; this entry replaces it.
- `crates/vibe-dialect/src/speckit/body.rs`: `BodyPlan`, `fn body_blocks`, `fn consumed`.
- `crates/vibe-dialect/src/speckit/rules.rs`: `make`, `invalid_key`, `duplicate_key`.
- `crates/vibe-dialect/tests/speckit_requirements.rs` (POLY-SPECKIT-SPEC-4) and `crates/vibe-dialect/tests/speckit_stories.rs` (POLY-SPECKIT-SPEC-3): the helpers to copy, and two tests that must stay green.
- `vibevm/vibespecs/common/PROP-083-speckit-dialect.xml`: CONSTRUCT-LINES, RULE-ITEM-NEAR-MISS, RULE-ITEM-OUTSIDE-SECTION, RULE-LAZY-CONTINUATION, RULE-SCENARIO-OUTSIDE-STORY, RULE-EMPTY-SCENARIO-BLOCK, ACCEPTANCE-SCENARIOS-BLOCK, BODY-TEXT, STRUCTURE-IS-CONSUMED.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-083#CONSTRUCT-LINES`, `#RULE-ITEM-NEAR-MISS`, `#RULE-ITEM-OUTSIDE-SECTION`, `#RULE-LAZY-CONTINUATION`, `#RULE-SCENARIO-OUTSIDE-STORY`, `#RULE-EMPTY-SCENARIO-BLOCK`, `#ACCEPTANCE-SCENARIOS-BLOCK`, `#FUNCTIONAL-REQUIREMENT-CONTINUATION`, `#BODY-TEXT`, `#STRUCTURE-IS-CONSUMED`. Status: all ten become impl/done in this entry (step 5).

**Decisions already made.**
- The check before and after the work: today there is no test target `speckit_constructs`, so cargo fails and the wrapper exits non-zero. After the work two tests run and pass.
- The rules, restated; every diagnostic here is a Warning with code `unsupported-construct` on the construct line. (1) RULE-SCENARIO-OUTSIDE-STORY: an unmasked line `**Acceptance Scenarios**:` outside the body of a user story unit, and not in a level-3 section without a unit whose heading text starts with `User Story ` (another rule already reported that heading), is a construct line: `acceptance scenarios at line {line} lie outside a user story; they stay text`. (2) RULE-EMPTY-SCENARIO-BLOCK: that line in a story body whose block holds no item is a construct line: ``**Acceptance Scenarios**:` at line {line} is not followed by a numbered item; no scenario unit is made`. (3) RULE-LAZY-CONTINUATION: the line directly after the last line of a functional requirement, success criterion or scenario item (a duplicate item line counts as an item) is a construct line when it is not blank, not masked, not a continuation line and does not match `^[ \t]*(?:[-*+] |[0-9]+[.)] |#)`: `line {line} continues an item without indentation; indent it by two spaces to make it part of the item`; reading goes on after it, so no other rule sees it. (4) RULE-ITEM-OUTSIDE-SECTION: an unmasked line matching `^- \*\*(FR-[^*]*)\*\*: (.+)$` outside a functional requirements body is a construct line, whatever its id: `line {line} is a functional requirement item outside `### Functional Requirements`; it stays text`; one matching `^- \*\*(SC-[^*]*)\*\*: (.+)$` outside a success criteria body: `line {line} is a success criterion item outside `## Success Criteria`; it stays text` (inside its own body such a line is an item or gives `invalid-key`, as before). (5) RULE-ITEM-NEAR-MISS: in a functional requirements or success criteria body, an unmasked line outside every item that matches `^[ \t]*(?:(?:[-*+]|[0-9]+[.)])[ \t]+(?:\*\*)?|\*\*)(?:FR|SC)-[0-9]` and neither of the two forms of (4) is a construct line: `line {line} looks like a requirement or criterion item but does not match `- **FR-<digits>**: <text>` or `- **SC-<digits>**: <text>`; it stays text`.
- CONSTRUCT-LINES: a construct line is carried verbatim as `Block::Fence { lang: Some("text"), fact: None, text: <the normalised line> }` among the blocks of the section or unit whose body holds it (a section without an id included, the preamble included); the body is lowered in parts, the lines before it and the lines after it each through `lower_blocks` with their own `first_line`, and the fence stands between the blocks of the two parts. `BodyPlan` gains `constructs: Vec<usize>` (line indexes, ascending) for this.
- Gates the focused check does not run: gated crate, no `unwrap`/`expect` in production code; `scan.rs` keeps its `specmark::scope!` and `#[spec]` edge. File budget 600: `scan.rs` ends near 400 lines, `body.rs` near 240, `rules.rs` near 290. Run `cargo test -p vibe-dialect` (the tests of POLY-SPECKIT-SPEC-2 to SPEC-5 stay green: their fixtures hold no construct line), `cargo fmt --all`, `cargo clippy -p vibe-dialect --all-targets -- -D warnings`. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. In `crates/vibe-dialect/src/speckit/body.rs` add to `BodyPlan`, after `items`, the field `/// Construct lines of the body (#CONSTRUCT-LINES), ascending: each is carried as a text fence and splits the body.` `pub constructs: Vec<usize>,`; rename the function `body_blocks` to `part_blocks` (its body stays as it is) and add:
   ```rust
   /// Lower the body `range` (#BODY-TEXT): its construct lines are carried as
   /// `text` fences, and the lines before and after each are lowered on their
   /// own (#CONSTRUCT-LINES).
   fn body_blocks(
       file: &str,
       lexed: &Lexed,
       range: Range<usize>,
       plan: Option<&BodyPlan>,
   ) -> (Vec<BlockNode>, Vec<Diagnostic>) {
       let mut constructs: Vec<usize> = plan
           .map(|plan| {
               plan.constructs
                   .iter()
                   .copied()
                   .filter(|index| range.contains(index))
                   .collect()
           })
           .unwrap_or_default();
       constructs.sort_unstable();
       let mut blocks = Vec::new();
       let mut diagnostics = Vec::new();
       let mut start = range.start;
       for construct in constructs {
           let (part, found) = part_blocks(file, lexed, start..construct, plan);
           blocks.extend(part);
           diagnostics.extend(found);
           if let Some(line) = lexed.lines.get(construct) {
               blocks.push(BlockNode::plain(Block::Fence {
                   lang: Some("text".to_string()),
                   fact: None,
                   text: line.text.clone(),
               }));
           }
           start = construct + 1;
       }
       let (part, found) = part_blocks(file, lexed, start..range.end, plan);
       blocks.extend(part);
       diagnostics.extend(found);
       (blocks, diagnostics)
   }
   ```
   Append to `crates/vibe-dialect/src/speckit/rules.rs`:
   ```rust
   /// #RULE-SCENARIO-OUTSIDE-STORY.
   pub fn scenario_outside_story(file: &str, line: u32) -> Diagnostic {
       make(
           Severity::Warning,
           codes::UNSUPPORTED_CONSTRUCT,
           file,
           Some((line, line)),
           format!("acceptance scenarios at line {line} lie outside a user story; they stay text"),
       )
   }

   /// #RULE-EMPTY-SCENARIO-BLOCK.
   pub fn empty_scenario_block(file: &str, line: u32) -> Diagnostic {
       make(
           Severity::Warning,
           codes::UNSUPPORTED_CONSTRUCT,
           file,
           Some((line, line)),
           format!("`**Acceptance Scenarios**:` at line {line} is not followed by a numbered item; no scenario unit is made"),
       )
   }

   /// #RULE-ITEM-NEAR-MISS.
   pub fn item_near_miss(file: &str, line: u32) -> Diagnostic {
       make(
           Severity::Warning,
           codes::UNSUPPORTED_CONSTRUCT,
           file,
           Some((line, line)),
           format!("line {line} looks like a requirement or criterion item but does not match `- **FR-<digits>**: <text>` or `- **SC-<digits>**: <text>`; it stays text"),
       )
   }

   /// #RULE-ITEM-OUTSIDE-SECTION for a functional requirement item.
   pub fn requirement_outside_section(file: &str, line: u32) -> Diagnostic {
       make(
           Severity::Warning,
           codes::UNSUPPORTED_CONSTRUCT,
           file,
           Some((line, line)),
           format!("line {line} is a functional requirement item outside `### Functional Requirements`; it stays text"),
       )
   }

   /// #RULE-ITEM-OUTSIDE-SECTION for a success criterion item.
   pub fn criterion_outside_section(file: &str, line: u32) -> Diagnostic {
       make(
           Severity::Warning,
           codes::UNSUPPORTED_CONSTRUCT,
           file,
           Some((line, line)),
           format!("line {line} is a success criterion item outside `## Success Criteria`; it stays text"),
       )
   }

   /// #RULE-LAZY-CONTINUATION.
   pub fn lazy_continuation(file: &str, line: u32) -> Diagnostic {
       make(
           Severity::Warning,
           codes::UNSUPPORTED_CONSTRUCT,
           file,
           Some((line, line)),
           format!("line {line} continues an item without indentation; indent it by two spaces to make it part of the item"),
       )
   }
   ```
2. In `crates/vibe-dialect/src/speckit/spec/scan.rs` make exactly these changes to the POLY-SPECKIT-SPEC-4 text: (a) after the static `TRAILER` add
   ```rust
   static ITEM_NEAR_MISS: LazyLock<Option<Regex>> = LazyLock::new(|| {
       pattern(r"^[ \t]*(?:(?:[-*+]|[0-9]+[.)])[ \t]+(?:\*\*)?|\*\*)(?:FR|SC)-[0-9]")
   });
   static NOT_LAZY: LazyLock<Option<Regex>> =
       LazyLock::new(|| pattern(r"^[ \t]*(?:[-*+] |[0-9]+[.)] |#)"));
   ```
   (b) add to `Role`, after `criteria`, the field below and in `fn role` add to the returned `Role` the line `story_like: heading.level == 3 && head.is_none() && heading.text.starts_with("User Story "),`. The field:
   ```rust
       /// A level-3 section without a unit whose heading text starts with
       /// "User Story " (#RULE-SCENARIO-OUTSIDE-STORY).
       story_like: bool,
   ```
   (c) Replace the whole `impl Scan<'_, '_> { … }` block with:
   ```rust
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
                   index = self.scenario_start(index, line.number);
               } else if let Some(found) = item_form(self.role, &line.text) {
                   index = self.item(index, line, found);
               } else {
                   self.other_line(index, line);
                   index += 1;
               }
           }
       }

       /// A line `**Acceptance Scenarios**:` at `index` (line `number`); gives
       /// the index to go on from (#ACCEPTANCE-SCENARIOS-BLOCK).
       fn scenario_start(&mut self, index: usize, number: u32) -> usize {
           let Some(story) = self.role.story else {
               if !self.role.story_like {
                   self.plan.constructs.push(index);
                   self.diagnostics.push(rules::scenario_outside_story(self.source, number));
               }
               return index + 1;
           };
           let drafts = scenario_block(self.lexed, index, self.end);
           let Some(last) = drafts.last().map(|draft| draft.last) else {
               self.plan.constructs.push(index);
               self.diagnostics.push(rules::empty_scenario_block(self.source, number));
               return index + 1;
           };
           self.plan.consumed.push(index);
           for draft in drafts {
               self.scenarios += 1;
               self.plan.items.push(scenario(story, self.scenarios, draft));
           }
           self.after_item(last)
       }

       /// A functional requirement or success criterion item at `index`
       /// (#FUNCTIONAL-REQUIREMENT-ITEM, #SUCCESS-CRITERION-ITEM); gives the
       /// index to go on from.
       fn item(&mut self, index: usize, line: &Line, found: Found<'_>) -> usize {
           let draft = item_lines(self.lexed, index, self.end, found.text);
           let last = draft.last;
           match self.keys.claim(found.key, line.number) {
               Ok(()) => self.plan.items.push(requirement(found.key, found.label, draft)),
               Err(first) => self.diagnostics.push(rules::duplicate_key(
                   self.source,
                   found.key,
                   line.number,
                   first,
               )),
           }
           self.after_item(last)
       }

       /// The index after an item that ends at line `last`: an unindented line
       /// directly after it is a construct line (#RULE-LAZY-CONTINUATION).
       fn after_item(&mut self, last: usize) -> usize {
           let lexed = self.lexed;
           let next = last + 1;
           if next >= self.end {
               return next;
           }
           let Some(line) = lexed.lines.get(next) else {
               return next;
           };
           if line.masked
               || line.is_blank()
               || is_continuation(&line.text)
               || is_match(&NOT_LAZY, &line.text)
           {
               return next;
           }
           self.plan.constructs.push(next);
           self.diagnostics.push(rules::lazy_continuation(self.source, line.number));
           next + 1
       }

       /// A line that is no item: an id of the wrong form (#RULE-MALFORMED-ID),
       /// an item outside its section (#RULE-ITEM-OUTSIDE-SECTION) or a near miss
       /// (#RULE-ITEM-NEAR-MISS).
       fn other_line(&mut self, index: usize, line: &Line) {
           if let Some(found) = captures(&FR_SHAPE, &line.text) {
               if self.role.requirements {
                   self.diagnostics.push(rules::invalid_key(
                       self.source,
                       group(&found, 1),
                       line.number,
                       "functional requirement id",
                       "the form is FR- followed by at least three digits",
                   ));
               } else {
                   self.plan.constructs.push(index);
                   self.diagnostics.push(rules::requirement_outside_section(self.source, line.number));
               }
               return;
           }
           if let Some(found) = captures(&SC_SHAPE, &line.text) {
               if self.role.criteria {
                   self.diagnostics.push(rules::invalid_key(
                       self.source,
                       group(&found, 1),
                       line.number,
                       "success criterion id",
                       "the form is SC- followed by at least three digits",
                   ));
               } else {
                   self.plan.constructs.push(index);
                   self.diagnostics.push(rules::criterion_outside_section(self.source, line.number));
               }
               return;
           }
           if (self.role.requirements || self.role.criteria) && is_match(&ITEM_NEAR_MISS, &line.text) {
               self.plan.constructs.push(index);
               self.diagnostics.push(rules::item_near_miss(self.source, line.number));
           }
       }
   }
   ```
3. Create `crates/vibe-dialect/tests/speckit_constructs.rs` with exactly this text:
   ```rust
   //! Construct lines stay as text fences in their section and are reported
   //! (PROP-083 #CONSTRUCT-LINES and the rules that name them).

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#CONSTRUCT-LINES");

   use vibe_dialect::{
       Diagnostic, Lowered, LoweredDocument, LoweringRecipe, Severity, SourceFile, SourceTree, recipe,
   };

   const SOURCE: &str = "specs/004-rules/spec.md";

   const SPEC: &str = concat!(
       "# Feature Specification: Rules\n",
       "\n",
       "**Acceptance Scenarios**:\n",
       "\n",
       "## User Scenarios & Testing *(mandatory)*\n",
       "\n",
       "### User Story 1 - Story (Priority: P1)\n",
       "\n",
       "A story.\n",
       "\n",
       "**Acceptance Scenarios**:\n",
       "\n",
       "- **Given** a bullet, **When** it is read, **Then** it is no scenario.\n",
       "\n",
       "**Acceptance Scenarios**:\n",
       "\n",
       "1. **Given** a user, **When** they act, **Then** it works.\n",
       "Lazy line of the scenario.\n",
       "\n",
       "## Requirements *(mandatory)*\n",
       "\n",
       "### Functional Requirements\n",
       "\n",
       "Intro text.\n",
       "* **FR-001**: System MUST use the right bullet.\n",
       "More intro.\n",
       "\n",
       "- **FR-002**: System MUST keep the order.\n",
       "Lazy line of the requirement.\n",
       "\n",
       "- **SC-001**: Criteria do not belong here.\n",
       "\n",
       "## Notes\n",
       "\n",
       "- **FR-003**: Requirements do not belong here.\n",
   );

   const SPEC_XML: &str = concat!(
       "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
       "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
       "  <title>Rules</title>\n",
       "  <fence lang=\"text\">**Acceptance Scenarios**:</fence>\n",
       "  <section title=\"User Scenarios &amp; Testing *(mandatory)*\">\n",
       "    <US1 title=\"Story\" kind=\"req\" key=\"US1\" label=\"speckit:user-story\">\n",
       "      <p>A story.</p>\n",
       "      <fence lang=\"text\">**Acceptance Scenarios**:</fence>\n",
       "      <list ordered=\"false\">\n",
       "        <item>**Given** a bullet, **When** it is read, **Then** it is no scenario.</item>\n",
       "      </list>\n",
       "      <fence lang=\"text\">Lazy line of the scenario.</fence>\n",
       "      <US1-AC1 title=\"US1-AC1\" kind=\"scenario\" key=\"US1-AC1\">\n",
       "        <p>**Given** a user, **When** they act, **Then** it works.</p>\n",
       "      </US1-AC1>\n",
       "    </US1>\n",
       "  </section>\n",
       "  <section title=\"Requirements *(mandatory)*\">\n",
       "    <section title=\"Functional Requirements\">\n",
       "      <p>Intro text.</p>\n",
       "      <fence lang=\"text\">* **FR-001**: System MUST use the right bullet.</fence>\n",
       "      <p>More intro.</p>\n",
       "      <fence lang=\"text\">Lazy line of the requirement.</fence>\n",
       "      <fence lang=\"text\">- **SC-001**: Criteria do not belong here.</fence>\n",
       "      <FR-002 title=\"FR-002\" kind=\"req\" key=\"FR-002\" label=\"speckit:functional-requirement\">\n",
       "        <p>System MUST keep the order.</p>\n",
       "      </FR-002>\n",
       "    </section>\n",
       "  </section>\n",
       "  <section title=\"Notes\">\n",
       "    <fence lang=\"text\">- **FR-003**: Requirements do not belong here.</fence>\n",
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

   fn xml(document: &LoweredDocument) -> String {
       let written = vibe_specdoc::to_xml(&document.doc);
       assert_eq!(vibe_specdoc::from_xml(&written).expect("lowered XML reads back"), document.doc);
       written
   }

   fn warning(file: &str, line: u32, message: &str) -> Diagnostic {
       Diagnostic {
           severity: Severity::Warning,
           code: "unsupported-construct",
           message: message.to_string(),
           file: Some(file.to_string()),
           start_line: Some(line),
           end_line: Some(line),
           address: None,
           fix: None,
       }
   }

   #[test]
   fn construct_lines_stay_as_text_fences_and_are_reported() {
       let lowered = lower(&[(SOURCE, SPEC)]);
       let spec = &lowered.documents[0];
       assert_eq!(xml(spec), SPEC_XML);
       let units: Vec<(&str, u32, u32)> = spec
           .units
           .iter()
           .map(|unit| (unit.id.as_str(), unit.start_line, unit.end_line))
           .collect();
       assert_eq!(units, vec![("US1", 7, 18), ("US1-AC1", 17, 17), ("FR-002", 28, 28)]);
       assert_eq!(
           lowered.diagnostics,
           vec![
               warning(SOURCE, 3, "acceptance scenarios at line 3 lie outside a user story; they stay text"),
               warning(SOURCE, 11, "`**Acceptance Scenarios**:` at line 11 is not followed by a numbered item; no scenario unit is made"),
               warning(SOURCE, 18, "line 18 continues an item without indentation; indent it by two spaces to make it part of the item"),
               warning(SOURCE, 25, "line 25 looks like a requirement or criterion item but does not match `- **FR-<digits>**: <text>` or `- **SC-<digits>**: <text>`; it stays text"),
               warning(SOURCE, 29, "line 29 continues an item without indentation; indent it by two spaces to make it part of the item"),
               warning(SOURCE, 31, "line 31 is a success criterion item outside `## Success Criteria`; it stays text"),
               warning(SOURCE, 35, "line 35 is a functional requirement item outside `### Functional Requirements`; it stays text"),
           ]
       );
   }

   #[test]
   fn scenarios_under_a_reported_story_heading_are_not_reported_again() {
       let source = "specs/005-near/spec.md";
       let lowered = lower(&[(
           source,
           "### User Story 2: Near miss (Priority: P1)\n\n**Acceptance Scenarios**:\n\n1. **Given** x, **When** y, **Then** z.\n",
       )]);
       assert!(lowered.documents[0].units.is_empty());
       assert_eq!(
           lowered.diagnostics,
           vec![warning(
               source,
               1,
               "heading at line 1 starts like a user story but does not match `### User Story <N> - <title> (Priority: P<k>)`; it is not a unit",
           )]
       );
   }
   ```
4. Run the check (2 passed), then `cargo test -p vibe-dialect`, `cargo fmt --all`, `cargo clippy -p vibe-dialect --all-targets -- -D warnings`.
5. In `vibevm/vibespecs/common/PROP-083-speckit-dialect.xml` change `status="spec/done"` to `status="impl/done"` in exactly these opening tags (each occurs once): `<CONSTRUCT-LINES fact="true" status="spec/done">`, `<RULE-ITEM-NEAR-MISS fact="true" status="spec/done">`, `<RULE-ITEM-OUTSIDE-SECTION fact="true" status="spec/done">`, `<RULE-LAZY-CONTINUATION fact="true" status="spec/done">`, `<RULE-SCENARIO-OUTSIDE-STORY fact="true" status="spec/done">`, `<RULE-EMPTY-SCENARIO-BLOCK fact="true" status="spec/done">`, `<ACCEPTANCE-SCENARIOS-BLOCK fact="true" status="spec/done">`, `<FUNCTIONAL-REQUIREMENT-CONTINUATION fact="true" status="spec/done">`, `<BODY-TEXT fact="true" status="spec/done">`, `<STRUCTURE-IS-CONSUMED fact="true" status="spec/done">`. Change no other byte. Commit the Write list together.

**Not in this entry.** The modal-word and invalid-trailer warnings (POLY-SPECKIT-RULES-2), construct lines in any file but `spec.md`, moving a construct line to the preamble, and any change to how an item or a scenario is read.

Entries that write `crates/vibe-dialect/src/speckit/body.rs`, `crates/vibe-dialect/src/speckit/spec/scan.rs`, `crates/vibe-dialect/src/speckit/rules.rs` or `vibevm/vibespecs/common/PROP-083-speckit-dialect.xml` run one after another.
