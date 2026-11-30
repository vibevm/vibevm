# POLY-OPENSPEC-BASELINE-1

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe_dialect::openspec::baseline::requirement::read_requirement` reads one OpenSpec requirement block into a `req` section with its body blocks, relations, extra text and `scenario` child units (ids `<requirement id>-s-<encoded key>`), their unit origins and diagnostics, so that the opening example of PROP-082 gives the requirement `Idle_timeout` with two scenarios on lines 9 to 21.

**Write.** `crates/vibe-dialect/src/openspec/mod.rs`, `crates/vibe-dialect/src/openspec/baseline.rs` (new), `crates/vibe-dialect/src/openspec/baseline/requirement.rs` (new), `crates/vibe-dialect/src/openspec/baseline/requirement_tests.rs` (new), `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml`, `vibevm/vibespecs/common/PROP-079-dialect-names-and-addresses.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-dialect --lib openspec::baseline::requirement_tests::`

**Depends on.** POLY-OPENSPEC-LEX-1, POLY-NAMES-CODEC, POLY-MODEL-ATTRS, POLY-MODEL-RELATES

**Read first.**
- `crates/vibe-dialect/src/openspec/lex.rs` (from POLY-OPENSPEC-LEX-1): `Lexed` and its methods, `lines_to_blocks`, `LineRole`, `scenario_key`, `is_blank`, `has_text`, `line_number`.
- `crates/vibe-dialect/src/openspec/mod.rs` (from POLY-OPENSPEC-LEX-1).
- `crates/vibe-dialect/src/recipe.rs` (exists once POLY-DIALECT-CRATE is done): `UnitOrigin { id, start_line, end_line, attrs }` (`attrs` is a `BTreeMap<String, String>`).
- `crates/vibe-dialect/src/diagnostic.rs` (exists once POLY-DIALECT-CRATE is done): `Diagnostic`, `Severity`, the constants `UNSUPPORTED_CONSTRUCT`, `INVALID_KEY`, `AMBIGUOUS_KEY`.
- `crates/vibe-specdoc/src/names.rs` (exists once POLY-NAMES-CODEC is done): `child_id(parent_id, child_key) -> Result<String, NameError>`.
- `crates/vibe-specdoc/src/doc/unit.rs` (exists once POLY-MODEL-ATTRS is done): `UnitKind`, `Relation { verb, target }`, `RelationVerb`; `crates/vibe-specdoc/src/doc.rs`: `Section` (derives `Default`; fields `id`, `title`, `status`, `when`, `kind`, `key`, `label`, `relations`, `blocks`, `sections`), `SpecDoc`.
- `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml` section `<baseline>`: REQUIREMENT-BODY, SCENARIO-HEADER, SCENARIO-KEY, SCENARIO-NEEDS-A-BODY, REQUIREMENT-EXTRA-TEXT, METADATA-LINES, RELATION-LINES, NON-REQUIREMENT-HEADING, UNIT-ORIGIN-LINES, and RULE-AMBIGUOUS-SCENARIO in `<rules>`.

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-082#REQUIREMENT-BODY, spec://org.vibevm.core/vibevm/common/PROP-082#SCENARIO-HEADER, spec://org.vibevm.core/vibevm/common/PROP-082#SCENARIO-KEY, spec://org.vibevm.core/vibevm/common/PROP-082#SCENARIO-NEEDS-A-BODY, spec://org.vibevm.core/vibevm/common/PROP-082#REQUIREMENT-EXTRA-TEXT, spec://org.vibevm.core/vibevm/common/PROP-082#METADATA-LINES, spec://org.vibevm.core/vibevm/common/PROP-082#RELATION-LINES, spec://org.vibevm.core/vibevm/common/PROP-079#CHILD-UNIT-ID. Status: these eight facts become impl/done in this entry (step 6). NON-REQUIREMENT-HEADING and UNIT-ORIGIN-LINES are finished by POLY-OPENSPEC-BASELINE-2 (they also speak of the section preamble and of `Purpose` and `Requirements`); RULE-AMBIGUOUS-SCENARIO is finished by POLY-OPENSPEC-CHANGE-3 (it also speaks of ADDED and MODIFIED blocks).

**Decisions already made.**
- `openspec/mod.rs` gains `pub mod baseline;` after `pub mod lex;`, the import `use crate::diagnostic::{Diagnostic, Severity};` and this function, which every later entry of the edition uses to build a diagnostic:
  ```rust
  /// One diagnostic of this edition (PROP-081 DIAGNOSTIC-FIELDS): the source
  /// file as the source tree names it, its lines when there are any, no
  /// address (a recipe does not know the coordinate) and no fix.
  #[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#RULES-SCOPE")]
  pub fn diagnostic(
      severity: Severity,
      code: &'static str,
      message: String,
      file: &str,
      lines: Option<(u32, u32)>,
  ) -> Diagnostic {
      Diagnostic {
          severity,
          code,
          message,
          file: Some(file.to_string()),
          start_line: lines.map(|(start, _)| start),
          end_line: lines.map(|(_, end)| end),
          address: None,
          fix: None,
      }
  }
  ```
- `openspec/baseline.rs` is new with exactly: `//! Capability specs of the edition openspec/2.2: the baseline (PROP-082 section 3).`, a blank line, `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#REQUIREMENT-BODY");`, a blank line, `pub mod requirement;`, a blank line, `#[cfg(test)]`, `mod requirement_tests;`. POLY-OPENSPEC-BASELINE-2 adds the capability spec reader to this file; the child module exists because both readers together pass the 600-line budget.
- `openspec/baseline/requirement.rs` starts with `//! One requirement block of the edition openspec/2.2 read into a req unit with its scenario units (PROP-082 section 3); capability specs and ADDED or MODIFIED delta sections both use it.` and `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#REQUIREMENT-BODY");`. Its public items:
  - `#[derive(Debug, Clone, PartialEq, Eq)] pub struct RequirementFacts { pub key: String, pub text: String, pub scenarios: usize, pub start_line: u32, pub end_line: u32 }`: what the rules of PROP-082 section 8 read about a requirement unit. `text` is the requirement text of REQUIREMENT-BODY, its lines joined with `"\n"` (empty when there is none); `scenarios` counts the scenario units; `start_line` is the header line and `end_line` the last line of the block that is not blank.
  - `#[derive(Debug, Clone, PartialEq, Eq)] pub struct RequirementUnit { pub section: Section, pub origins: Vec<UnitOrigin>, pub facts: RequirementFacts }`. `origins` holds the requirement first, then its scenarios in source order (document order), each with an empty `attrs`.
  - `#[derive(Debug, Clone, PartialEq, Eq)] pub enum RelationLine { NotRelation, Relation(Relation), Malformed }` and `pub fn relation_line(line: &str) -> RelationLine`: the line must start with `**Refines**:`, `**References**:`, `**Supersedes**:` or `**Serves**:` (exactly this case) or it is `NotRelation`; the rest after the colon, trimmed, must be non-empty, hold no whitespace and pass `is_relation_target`, or it is `Malformed`; otherwise `Relation(Relation { verb, target })` with the verbs `Refines`, `References`, `Supersedes`, `Serves`.
  - `pub fn is_relation_target(value: &str) -> bool`, the value pattern of RELATION-LINES written by hand: `value` starts with `spec://`; the rest splits at its first `#` into a path and an anchor (no `#` means false); the anchor split at `.` gives segments that each match `[A-Za-z][A-Za-z0-9_-]*`; the path holds no `~`; with the path split at `/` into segments, it is true when either the first segment is non-empty without `.` and there are at least 2 segments, all non-empty, or the first segment contains a `.`, there are at least 3 segments, the second is non-empty and does not start with `@`, and every later one is non-empty.
  - `pub fn is_metadata_line(line: &str) -> bool`: `^\*\*[^*]+\*\*:` — starts with `**`, then at least one character that is not `*`, then `**:`.
  - `pub fn last_text_line(lexed: &Lexed, range: Range<usize>) -> Option<usize>`: the greatest index of `range` whose line is not blank (`is_blank`).
  - `pub fn stray_heading_end(lexed: &Lexed, index: usize, end: usize) -> usize`: for a non-requirement heading at `index`, the index of the last line that is not blank before the first index `j` in `index + 1..end` with `lexed.is_scenario_header(j) || lexed.requirement_header(j).is_some() || lexed.is_boundary(j)` (or before `end`).
  - `pub fn is_stray_heading(lexed: &Lexed, index: usize) -> bool`: `lexed.heading(index)` has level 3 and `lexed.requirement_header(index)` is `None` (NON-REQUIREMENT-HEADING).
  - `pub fn read_requirement(lexed: &Lexed, file: &str, block: Range<usize>, key: &str, id: &str) -> (RequirementUnit, Vec<Diagnostic>)`, with `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#REQUIREMENT-BODY")]`. `block.start` is the header line; `block.end` is clamped to `lexed.len()`. The caller has checked that `encode_title(key) == Ok(id)` and that the key is neither `Purpose` nor `Requirements`.
- The algorithm of `read_requirement`, in this order (`h` is the header index, `end` the block end, all indexes 0-based):
  1. Body: `body_end` is the first index in `h + 1..end` with `lexed.heading(i).is_some() || lexed.is_scenario_header(i)`, else `end`. Each unmasked body line whose `relation_line` is `Relation(r)` gives `r` (in line order) and is `LineRole::Omit`; a `Malformed` one stays `Markdown` and gives a Warning `unsupported-construct` on that line with the message ``this line starts like a relation but does not name one spec:// address with an anchor; it is kept as text and gives no relation``. Body blocks are `lines_to_blocks(lexed, file, h + 1..body_end, role)`.
  2. Requirement text: the body lines that are neither masked nor blank; when at least one of them is not a metadata line, keep only those that are not; join with `"\n"`.
  3. Scenarios and extra text, over `body_end..end` with a role per line, all `Markdown` at first, and `i = body_end`. When `lexed.is_scenario_header(i)`: `s_end` is the first index in `i + 1..end` with `lexed.ends_scenario_body(j)`, else `end`; the body is `i + 1..s_end`; the key is `scenario_key(&lexed.lines[i])`. If no body line `has_text`: Warning `unsupported-construct` on line `i` with ``the scenario header `{line}` has no body, so it is not a scenario; it is kept as text of the requirement`` (`{line}` is the line with trailing whitespace removed) and role `Text` for line `i`. Else if `child_id(id, &key)` fails: Error `invalid-key` from line `i` to `last_text_line` of `i..s_end` with ``scenario name `{key}` gives no id under the title policy, so it is not a scenario; its lines are kept as text of the requirement`` and role `Text` for line `i`. Else if an earlier scenario unit of this block has the same key: Error `ambiguous-key` over the same lines with ``requirement `{key}` has two scenarios named `{scenario}`; the later one is not read as a scenario`` and role `Text` for line `i`. Else a unit: `Section { id: Some(child id), title: key, kind: Some(UnitKind::Scenario), key: Some(key), blocks: lines_to_blocks(i + 1..s_end, all Markdown), ..Default::default() }`, its origin from line `i` to `last_text_line(i..s_end)`, and role `Omit` for `i..s_end`. Then `i = s_end`. Otherwise, when `is_stray_heading(lexed, i)`: Warning `unsupported-construct` from line `i` to `stray_heading_end(lexed, i, end)` with the message `format!("`{line}` is not a requirement header, so it adds no requirement; it and the lines after it are kept as text")` (`line` is the heading line with trailing whitespace removed, so the message for `### Notes` starts with a backtick, `### Notes`, a backtick) and role `Text`; then `i += 1`. Any other line: `i += 1`.
  4. Extra blocks are `lines_to_blocks(lexed, file, body_end..end, role)`. The requirement section is `Section { id: Some(id), title: key, kind: Some(UnitKind::Req), key: Some(key), relations, blocks: body blocks then extra blocks, sections: scenario units, ..Default::default() }`; no label, no status.
  5. Origins: the requirement from line `h` to `last_text_line(h..end)`, then each scenario. Facts as defined above. Diagnostics: those of steps 1 to 4 and every diagnostic `lines_to_blocks` returned.
- Every diagnostic is built with `super::super::diagnostic(..)` (the function in `openspec/mod.rs`), with `file` as given and the 1-based lines of `line_number`.
- Gates: production code has no `unwrap` or `expect` (`vibe-dialect` is gated); no regular expression crate; `requirement.rs` ends near 280 lines and `requirement_tests.rs` near 230; every file stays under 600 lines. `cargo clippy -p vibe-dialect --all-targets -- -D warnings` and `cargo fmt --all --check` must pass. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Apply the `mod.rs` additions and create `baseline.rs` as decided above.
2. Create `baseline/requirement.rs` with the items and the algorithm above; put `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#RELATION-LINES")]` on `relation_line` and `is_relation_target`, and `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#METADATA-LINES")]` on `is_metadata_line`.
3. Create `baseline/requirement_tests.rs` starting with `//! One requirement block read into a req unit (PROP-082 section 3).` and `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#REQUIREMENT-BODY");`, then `use super::requirement::*;`, `use crate::openspec::lex::lex;`, `use crate::diagnostic::{Diagnostic, Severity};`, `use vibe_specdoc::doc::SpecDoc;`, `use vibe_specdoc::{Relation, RelationVerb, to_xml};` and three fixture constants, each a raw string whose bytes are exactly the fenced text plus one final LF. `SESSION` (21 lines):
   ```
   # Session

   ## Purpose

   Sessions keep a user signed in between requests and end when the user is away.

   ## Requirements

   ### Requirement: Idle timeout

   The system SHALL end a session after 15 minutes without activity.

   #### Scenario: Active session is kept

   - **WHEN** a request arrives within 15 minutes
   - **THEN** the session stays open

   #### Scenario: Session ends when idle

   - **WHEN** no request arrives for 15 minutes
   - **THEN** the session is closed
   ```
   `REMEMBER` (27 lines):
   ```
   ## Requirements

   ### Requirement: Remember me

   **Priority**: high
   The system MUST remember a signed-in user for 30 days.
   **Refines**: spec://org.acme/policy/common/SESSION#REMEMBER
   **References**: not-an-address

   #### Scenario: Returning user

   - **WHEN** the user returns within 30 days
   - **THEN** the user is still signed in

   ##### Detail

   The cookie is renewed.

   #### Scenario: Empty

   #### Scenario: Returning user

   - **WHEN** a second scenario repeats the name

   ### Notes

   A note about sessions.
   ```
   `FENCED` (10 lines):
   ````
   ### Requirement: Fenced
   ```text
   SHALL inside a fence
   ```
   #### Scenario: S
   ```text
   only a fence
   ```
   #### Scenario:
   - **WHEN** x
   ````
   A helper `fn xml_of(unit: &RequirementUnit) -> String` returns `to_xml(&SpecDoc { sections: vec![unit.section.clone()], ..Default::default() })`, and a helper `fn summary(d: &[Diagnostic]) -> Vec<(Severity, &str, Option<u32>, Option<u32>)>` maps each diagnostic to `(severity, code, start_line, end_line)` and sorts by `(start_line, code)`.
4. Tests:
   - `session_requirement_reads_into_one_unit_with_two_scenarios`: `read_requirement(&lex(SESSION.as_bytes()).unwrap(), "specs/session/spec.md", 8..21, "Idle timeout", "Idle_timeout")`; no diagnostic; `origins` as `(id, start_line, end_line)` are `[("Idle_timeout", 9, 21), ("Idle_timeout-s-Active_session_is_kept", 13, 16), ("Idle_timeout-s-Session_ends_when_idle", 18, 21)]` and every `attrs` is empty; `facts == RequirementFacts { key: "Idle timeout".into(), text: "The system SHALL end a session after 15 minutes without activity.".into(), scenarios: 2, start_line: 9, end_line: 21 }`; `xml_of(&unit)` equals exactly:
     ```
     <?xml version="1.0" encoding="UTF-8"?>
     <spec xmlns="https://vibevm.org/spec/1">
       <Idle_timeout title="Idle timeout" kind="req" key="Idle timeout">
         <p>The system SHALL end a session after 15 minutes without activity.</p>
         <Idle_timeout-s-Active_session_is_kept title="Active session is kept" kind="scenario" key="Active session is kept">
           <list ordered="false">
             <item>**WHEN** a request arrives within 15 minutes</item>
             <item>**THEN** the session stays open</item>
           </list>
         </Idle_timeout-s-Active_session_is_kept>
         <Idle_timeout-s-Session_ends_when_idle title="Session ends when idle" kind="scenario" key="Session ends when idle">
           <list ordered="false">
             <item>**WHEN** no request arrives for 15 minutes</item>
             <item>**THEN** the session is closed</item>
           </list>
         </Idle_timeout-s-Session_ends_when_idle>
       </Idle_timeout>
     </spec>
     ```
     (with one final LF).
   - `relations_metadata_and_extra_text`: on `REMEMBER` with `2..27`, `"Remember me"`, `"Remember_me"`: `unit.section.relations == [Relation { verb: RelationVerb::Refines, target: "spec://org.acme/policy/common/SESSION#REMEMBER".into() }]`; origins `[("Remember_me", 3, 27), ("Remember_me-s-Returning_user", 10, 17)]`; `facts.text == "The system MUST remember a signed-in user for 30 days."`, `facts.scenarios == 1`; `summary(&diagnostics) == [(Severity::Warning, "unsupported-construct", Some(8), Some(8)), (Severity::Info, "opaque-block", Some(15), Some(15)), (Severity::Warning, "unsupported-construct", Some(19), Some(19)), (Severity::Error, "ambiguous-key", Some(21), Some(23)), (Severity::Warning, "unsupported-construct", Some(25), Some(27))]`; the `ambiguous-key` message is exactly ``requirement `Remember me` has two scenarios named `Returning user`; the later one is not read as a scenario``; every `file` is `Some("specs/session/spec.md")`; `xml_of(&unit)` equals exactly:
     ```
     <?xml version="1.0" encoding="UTF-8"?>
     <spec xmlns="https://vibevm.org/spec/1">
       <Remember_me title="Remember me" kind="req" key="Remember me">
         <relates verb="refines" ref="spec://org.acme/policy/common/SESSION#REMEMBER"/>
         <p>**Priority**: high
     The system MUST remember a signed-in user for 30 days.</p>
         <p>**References**: not-an-address</p>
         <fence lang="text">#### Scenario: Empty</fence>
         <fence lang="text">#### Scenario: Returning user</fence>
         <list ordered="false">
           <item>**WHEN** a second scenario repeats the name</item>
         </list>
         <fence lang="text">### Notes</fence>
         <p>A note about sessions.</p>
         <Remember_me-s-Returning_user title="Returning user" kind="scenario" key="Returning user">
           <list ordered="false">
             <item>**WHEN** the user returns within 30 days</item>
             <item>**THEN** the user is still signed in</item>
           </list>
           <fence lang="text">##### Detail</fence>
           <p>The cookie is renewed.</p>
         </Remember_me-s-Returning_user>
       </Remember_me>
     </spec>
     ```
     (with one final LF; the line `The system MUST remember a signed-in user for 30 days.</p>` starts at column 1 because the paragraph text holds an LF).
   - `refused_scenario_key_and_fenced_bodies`: on `FENCED` with `0..10`, `"Fenced"`, `"Fenced"`: `facts.text` is empty, `facts.scenarios == 1`, origins `[("Fenced", 1, 10), ("Fenced-s-S", 5, 8)]`, `summary(&diagnostics) == [(Severity::Error, "invalid-key", Some(9), Some(10))]`, and `xml_of(&unit)` equals exactly:
     ```
     <?xml version="1.0" encoding="UTF-8"?>
     <spec xmlns="https://vibevm.org/spec/1">
       <Fenced title="Fenced" kind="req" key="Fenced">
         <fence lang="text">SHALL inside a fence</fence>
         <fence lang="text">#### Scenario:</fence>
         <list ordered="false">
           <item>**WHEN** x</item>
         </list>
         <Fenced-s-S title="S" kind="scenario" key="S">
           <fence lang="text">only a fence</fence>
         </Fenced-s-S>
       </Fenced>
     </spec>
     ```
   - `relation_and_metadata_lines`: `relation_line("**Refines**: spec://org.acme/policy/common/SESSION#IDLE-LIMIT")` is `Relation` with verb `Refines`; `relation_line("**Serves**:spec://host/doc#A")` is `Relation` with verb `Serves` and target `spec://host/doc#A`; `"**refines**: spec://org.acme/policy/common/SESSION#A"` and `"**Priority**: high"` give `NotRelation`; `"**Refines**: spec://org.acme/x#A"`, `"**Refines**:"` and `"**Refines**: spec://org.acme/a/b#C extra"` give `Malformed`. `is_relation_target` is true for `spec://org.acme/auth@1.2.0/openspec/session#Idle_timeout`, `spec://org.acme/x/common/A#B.C` and `spec://host/doc#A`, and false for `spec://org.acme/policy/common/SESSION`, `spec://org.acme/policy/common/SESSION#1A`, `spec://org.acme/policy/common/SESSION#A..B`, `spec://org.acme/policy/common/SESSION~r2#A`, `spec://org.acme/@x/common/A#B`, `spec://org.acme//common/A#B`, `spec://org.acme/policy/common/SESSION#A#B` and `http://org.acme/x/common/A#B`. `is_metadata_line` is true for `"**Priority**: high"` and `"**Refines**: x"`, false for `"****:"`, `"**a*b**: x"` and `"Priority: high"`.
5. Run the check, then `cargo clippy -p vibe-dialect --all-targets -- -D warnings` and `cargo fmt --all --check`.
6. In `PROP-082-openspec-dialect.xml` replace `status="spec/done"` by `status="impl/done"` in the opening tags of exactly these seven facts: `<REQUIREMENT-BODY fact="true" status="spec/done">`, `<SCENARIO-HEADER fact="true" status="spec/done">`, `<SCENARIO-KEY fact="true" status="spec/done">`, `<SCENARIO-NEEDS-A-BODY fact="true" status="spec/done">`, `<REQUIREMENT-EXTRA-TEXT fact="true" status="spec/done">`, `<METADATA-LINES fact="true" status="spec/done">`, `<RELATION-LINES fact="true" status="spec/done">`. In `PROP-079-dialect-names-and-addresses.xml` replace `<CHILD-UNIT-ID fact="true" status="spec/done">` with `<CHILD-UNIT-ID fact="true" status="impl/done">`. Change no other byte of either file.

**Not in this entry.** Cutting a capability spec into its sections and requirement blocks, keys `Purpose` and `Requirements`, duplicate requirement keys (POLY-OPENSPEC-BASELINE-2), the recipe and its registry entry (POLY-OPENSPEC-BASELINE-3), the rules that test the requirement text or the scenario count (POLY-OPENSPEC-RULES-1), and delta specs.

Entries that write `crates/vibe-dialect/src/openspec/mod.rs`, `crates/vibe-dialect/src/openspec/baseline.rs`, `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml` or `vibevm/vibespecs/common/PROP-079-dialect-names-and-addresses.xml` run one after another.
