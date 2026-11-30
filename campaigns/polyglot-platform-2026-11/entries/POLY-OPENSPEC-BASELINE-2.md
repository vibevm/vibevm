# POLY-OPENSPEC-BASELINE-2

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe_dialect::openspec::baseline::lower_capability_spec` turns one capability spec into a `SpecDoc` with its title, preamble, `Purpose` section (label `openspec:purpose`), `Requirements` section with its requirement units and plain other sections, plus unit origins, the facts the rules need and the diagnostics of PROP-082 section 3, so the opening example gives exactly the document PROP-082 shows.

**Write.** `crates/vibe-dialect/src/openspec/baseline.rs`, `crates/vibe-dialect/src/openspec/baseline/capability_tests.rs` (new), `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-dialect --lib openspec::baseline::capability_tests::`

**Depends on.** POLY-OPENSPEC-BASELINE-1

**Read first.**
- `crates/vibe-dialect/src/openspec/baseline.rs` and `baseline/requirement.rs` (from POLY-OPENSPEC-BASELINE-1): `read_requirement`, `RequirementFacts`, `last_text_line`, `is_stray_heading`, `stray_heading_end`.
- `crates/vibe-dialect/src/openspec/lex.rs` (from POLY-OPENSPEC-LEX-1): `Lexed` methods, `heading_title`, `is_boundary_line`, `starts_with_ignore_ascii_case`, `lines_to_blocks`, `LineRole`, `line_number`.
- `crates/vibe-dialect/src/openspec/mod.rs`: `diagnostic`; `crates/vibe-dialect/src/recipe.rs` (POLY-DIALECT-CRATE): `UnitOrigin`, imported into `baseline.rs` as `crate::recipe::UnitOrigin`.
- `crates/vibe-specdoc/src/doc.rs`: `SpecDoc { title, status, preamble, sections }`, `Title { text, id }`, `Section`.
- `crates/vibe-specdoc/src/names.rs` (exists once POLY-NAMES-CODEC is done): `encode_title`.
- `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml` section `<baseline>`: BASELINE-TITLE, BASELINE-PREAMBLE, PURPOSE-SECTION, REQUIREMENTS-SECTION, OTHER-SECTIONS, REQUIREMENT-HEADER, REQUIREMENT-KEY, REQUIREMENT-TEXT-WITHOUT-UNIT, NON-REQUIREMENT-HEADING, REQUIREMENT-OUTSIDE-SECTION, UNIT-ORIGIN-LINES; section `<lexing>`: LINES-TO-BLOCKS; RULE-DUPLICATE-KEY in `<rules>`.

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-082#BASELINE-TITLE, spec://org.vibevm.core/vibevm/common/PROP-082#BASELINE-PREAMBLE, spec://org.vibevm.core/vibevm/common/PROP-082#PURPOSE-SECTION, spec://org.vibevm.core/vibevm/common/PROP-082#OTHER-SECTIONS, spec://org.vibevm.core/vibevm/common/PROP-082#REQUIREMENT-HEADER, spec://org.vibevm.core/vibevm/common/PROP-082#REQUIREMENT-KEY, spec://org.vibevm.core/vibevm/common/PROP-082#REQUIREMENT-TEXT-WITHOUT-UNIT, spec://org.vibevm.core/vibevm/common/PROP-082#NON-REQUIREMENT-HEADING, spec://org.vibevm.core/vibevm/common/PROP-082#REQUIREMENT-OUTSIDE-SECTION, spec://org.vibevm.core/vibevm/common/PROP-082#UNIT-ORIGIN-LINES, spec://org.vibevm.core/vibevm/common/PROP-082#LINES-TO-BLOCKS. Status: these eleven facts become impl/done in this entry (step 6). REQUIREMENTS-SECTION waits for the tombstones (POLY-OPENSPEC-ARCHIVE-2) and RULE-DUPLICATE-KEY for its delta half (POLY-OPENSPEC-CHANGE-4).

**Decisions already made.**
- New public items in `baseline.rs` (after `pub mod requirement;`), with `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#BASELINE-TITLE")]` on `lower_capability_spec`:
  - `#[derive(Debug, Clone, PartialEq, Eq)] pub struct PurposeFacts { pub start_line: u32, pub end_line: u32, pub text: String }`: the heading line, the last line of the section that is not blank, and the Purpose text of PURPOSE-SECTION.
  - `#[derive(Debug, Clone, PartialEq, Eq)] pub struct CapabilitySpec { pub doc: SpecDoc, pub units: Vec<UnitOrigin>, pub purpose: Option<PurposeFacts>, pub requirements_lines: Option<(u32, u32)>, pub requirements: Vec<RequirementFacts> }`. `units` is in document order (every section with an id, a parent before its children); `requirements_lines` is the heading line and the last line that is not blank of the Requirements section; `requirements` holds the facts of every requirement unit in source order.
  - `pub fn section_title(line: &str) -> String`: for a section boundary, `heading_title` of the text after `##` with its leading whitespace removed.
  - `pub fn is_named_boundary(line: &str, name: &str) -> bool`: the pattern `^##\s+<name>(?:[ \t]+#+)?\s*$`, case-insensitive: `is_boundary_line(line)`; the rest after `##` with leading whitespace removed starts with `name` (ASCII case-insensitive); the tail after it is all whitespace, or is one or more spaces or tabs, then one or more `#`, then only whitespace.
  - `pub const DELTA_TITLES: [&str; 4] = ["ADDED Requirements", "MODIFIED Requirements", "REMOVED Requirements", "RENAMED Requirements"];`
  - `pub fn lower_capability_spec(lexed: &Lexed, file: &str, capability: &str) -> (CapabilitySpec, Vec<Diagnostic>)`.
- The algorithm, all indexes 0-based, `n = lexed.len()`:
  1. Boundaries are the indexes with `lexed.is_boundary(i)`; `first` is the first of them or `n`. The title line is the first index below `first` with `lexed.heading(i)` of level 1; the title is its `title`, and when there is no such line or the title is empty, the last `/`-segment of `capability`. `doc.title = Some(Title { text, id: None })`; `doc.status = None`.
  2. Preamble: `lines_to_blocks(0..first)` with role `Omit` for the title line, `Text` for a line where `lexed.requirement_header(i).is_some()` (an Error, see below), `Markdown` otherwise.
  3. Each boundary `b` opens a section that runs to the next boundary or `n`; its title is `section_title(&lexed.lines[b])`. The first boundary with `is_named_boundary(line, "Purpose")` opens the Purpose section; the first with `is_named_boundary(line, "Requirements")` opens the Requirements section; every other boundary opens a plain section `Section { id: None, title, blocks, ..Default::default() }` whose blocks use the role of step 2 (without the title line). A plain section whose line matches `is_named_boundary` for `Purpose` or `Requirements` (a second one), or whose title equals one of `DELTA_TITLES` under `eq_ignore_ascii_case`, gets an Error on its heading line; any other plain section gets no diagnostic.
  4. Purpose: `Section { id: Some("Purpose"), title, label: Some("openspec:purpose"), blocks, ..Default::default() }`, blocks from the body with the role of step 2; `PurposeFacts { start_line: line b, end_line: last_text_line(b..end) as a line, text: body lines joined with "\n" then trimmed }`; origin `("Purpose", start, end)`.
  5. Requirements: `Section { id: Some("Requirements"), title, blocks, sections, ..Default::default() }`. Requirement headers are the indexes in the section body with `lexed.requirement_header(i).is_some()`; each starts a block that runs to the next header or the section end. The section preamble (body lines before the first header) gives the first blocks, with role `Text` and a Warning for `is_stray_heading(lexed, i)` (lines `i` to `stray_heading_end(lexed, i, section end)`) and `Markdown` otherwise. For each block with key `k`: when `k` is `Purpose` or `Requirements`, or `encode_title(&k)` fails, an Error `invalid-key` over the header line to `last_text_line(block)` and the block becomes text; else when an earlier unit of the section has the key `k` (exact comparison), an Error `duplicate-key` over the same lines and the block becomes text; else `read_requirement(lexed, file, block, &k, &id)` gives a child section, its origins and its facts, and its diagnostics are kept. "Becomes text" is `lines_to_blocks(block, role)` with `Text` for the header line and `Markdown` for the rest, appended to the section's blocks in source order. The section origin `("Requirements", line b, last_text_line(b..end))` comes before the origins of its units.
- Diagnostics of this entry and their exact messages (`{line}` is the source line with trailing whitespace removed, `{key}` the key):
  - REQUIREMENT-OUTSIDE-SECTION, Error `unsupported-construct`, that line: `format!("`{line}` lies outside the Requirements section, so it gives no requirement; it is kept as text")`.
  - OTHER-SECTIONS, Error `unsupported-construct`, the heading line: for a second Purpose or Requirements `format!("`{line}` repeats a section this capability spec already has, so it is read as a plain section")`; for a delta title `format!("`{line}` is a delta section, which belongs in a change, so it is read as a plain section")`.
  - NON-REQUIREMENT-HEADING in the section preamble, Warning `unsupported-construct`: the message of POLY-OPENSPEC-BASELINE-1 for a stray heading.
  - REQUIREMENT-KEY, Error `invalid-key`: for `Purpose` and `Requirements` `format!("requirement name `{key}` is the id of a section of this document, so it gives no requirement; its block is kept as text")`; for a refused key `format!("requirement name `{key}` gives no id under the title policy, so it gives no requirement; its block is kept as text")`.
  - RULE-DUPLICATE-KEY, Error `duplicate-key`: `format!("requirement `{key}` appears twice in this capability spec; the later block is not read as a requirement")`.
- This entry builds no tombstone and runs no rule of PROP-082 section 8 other than the two structural ones above (duplicate requirement keys here, ambiguous scenario names in `read_requirement`).
- Gates: no `unwrap` or `expect` in production code; `baseline.rs` ends near 260 lines, `capability_tests.rs` near 220; every file under 600 lines. `cargo clippy -p vibe-dialect --all-targets -- -D warnings` and `cargo fmt --all --check` must pass. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Add the items and the algorithm above to `baseline.rs`, and `#[cfg(test)] mod capability_tests;` beside `mod requirement_tests;`.
2. Create `baseline/capability_tests.rs` starting with `//! One capability spec lowered to its document (PROP-082 section 3).` and `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#BASELINE-TITLE");`, then `use super::*;`, `use crate::openspec::lex::lex;`, `use crate::diagnostic::Severity;`, `use vibe_specdoc::to_xml;`, the same `SESSION` constant as `requirement_tests.rs` of POLY-OPENSPEC-BASELINE-1 (the 21-line opening example), a helper `fn origins(spec: &CapabilitySpec) -> Vec<(String, u32, u32)>`, and a helper `fn summary(d: &[Diagnostic]) -> Vec<(Severity, &str, Option<u32>, Option<u32>)>` sorted by `(start_line, code)` as in BASELINE-1. Two more constants, raw strings with exactly these bytes plus one final LF. `MESSY` (33 lines):
   ```
   Intro text.
   ### Requirement: Too early

   ## Purpose ##

   Login keeps people in.
   ### Requirement: Inside purpose

   ## Requirements

   Preface.
   ### Notes
   Loose note.

   ### Requirement: Purpose
   Body of a refused key.

   ### Requirement: Login
   The system SHALL log in.
   #### Scenario: Works
   - ok

   ### Requirement: Login
   The system SHALL log in twice.

   ## purpose
   Second purpose text.

   ## ADDED Requirements
   Misplaced delta.

   ## Notes
   Plain notes.
   ```
   `NO_SECTIONS` (4 lines):
   ```
   # Title ##

   ### Requirement: Nowhere
   Text.
   ```
3. Test `the_opening_example_lowers_to_the_documented_document`: `lower_capability_spec(&lex(SESSION.as_bytes()).unwrap(), "specs/session/spec.md", "session")`; no diagnostic; `origins` is `[("Purpose", 3, 5), ("Requirements", 7, 21), ("Idle_timeout", 9, 21), ("Idle_timeout-s-Active_session_is_kept", 13, 16), ("Idle_timeout-s-Session_ends_when_idle", 18, 21)]`; `purpose == Some(PurposeFacts { start_line: 3, end_line: 5, text: "Sessions keep a user signed in between requests and end when the user is away.".into() })`; `requirements_lines == Some((7, 21))`; one requirement fact with key `Idle timeout`; and `to_xml(&spec.doc)` equals exactly:
   ```
   <?xml version="1.0" encoding="UTF-8"?>
   <spec xmlns="https://vibevm.org/spec/1">
     <title>Session</title>
     <Purpose title="Purpose" label="openspec:purpose">
       <p>Sessions keep a user signed in between requests and end when the user is away.</p>
     </Purpose>
     <Requirements title="Requirements">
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
     </Requirements>
   </spec>
   ```
   (one final LF), and `vibe_specdoc::from_xml(&to_xml(&spec.doc)).unwrap() == spec.doc`.
4. Test `sections_keys_and_text_outside_units` on `MESSY` with capability `platform/login` and file `specs/platform/login/spec.md`: `origins` is `[("Purpose", 4, 7), ("Requirements", 9, 24), ("Login", 18, 21), ("Login-s-Works", 20, 21)]`; `purpose.unwrap().text == "Login keeps people in.\n### Requirement: Inside purpose"`; `requirements_lines == Some((9, 24))`; the facts list has one entry with key `Login` and text `The system SHALL log in.`; `summary(&diagnostics) == [(Severity::Error, "unsupported-construct", Some(2), Some(2)), (Severity::Error, "unsupported-construct", Some(7), Some(7)), (Severity::Warning, "unsupported-construct", Some(12), Some(13)), (Severity::Error, "invalid-key", Some(15), Some(16)), (Severity::Error, "duplicate-key", Some(23), Some(24)), (Severity::Error, "unsupported-construct", Some(26), Some(26)), (Severity::Error, "unsupported-construct", Some(29), Some(29))]`; the `duplicate-key` message is exactly ``requirement `Login` appears twice in this capability spec; the later block is not read as a requirement``; and `to_xml(&spec.doc)` equals exactly:
   ```
   <?xml version="1.0" encoding="UTF-8"?>
   <spec xmlns="https://vibevm.org/spec/1">
     <title>login</title>
     <p>Intro text.</p>
     <fence lang="text">### Requirement: Too early</fence>
     <Purpose title="Purpose" label="openspec:purpose">
       <p>Login keeps people in.</p>
       <fence lang="text">### Requirement: Inside purpose</fence>
     </Purpose>
     <Requirements title="Requirements">
       <p>Preface.</p>
       <fence lang="text">### Notes</fence>
       <p>Loose note.</p>
       <fence lang="text">### Requirement: Purpose</fence>
       <p>Body of a refused key.</p>
       <fence lang="text">### Requirement: Login</fence>
       <p>The system SHALL log in twice.</p>
       <Login title="Login" kind="req" key="Login">
         <p>The system SHALL log in.</p>
         <Login-s-Works title="Works" kind="scenario" key="Works">
           <list ordered="false">
             <item>ok</item>
           </list>
         </Login-s-Works>
       </Login>
     </Requirements>
     <section title="purpose">
       <p>Second purpose text.</p>
     </section>
     <section title="ADDED Requirements">
       <p>Misplaced delta.</p>
     </section>
     <section title="Notes">
       <p>Plain notes.</p>
     </section>
   </spec>
   ```
   (one final LF), which also reads back equal with `from_xml`. Test `a_file_without_sections` on `NO_SECTIONS` with capability `a/b`: `origins` empty, `purpose == None`, `requirements_lines == None`, no requirement facts, `summary(&diagnostics) == [(Severity::Error, "unsupported-construct", Some(3), Some(3))]`, and `to_xml(&spec.doc)` equals exactly:
   ```
   <?xml version="1.0" encoding="UTF-8"?>
   <spec xmlns="https://vibevm.org/spec/1">
     <title>Title</title>
     <fence lang="text">### Requirement: Nowhere</fence>
     <p>Text.</p>
   </spec>
   ```
   (one final LF). Test `named_boundaries`: `is_named_boundary` is true for `"## Purpose"`, `"##   purpose  ##  "`, `"## REQUIREMENTS"` with the right name, and false for `"## Purposes"`, `"## Purpose #x"`, `"### Purpose"`, `"##Purpose"`; `section_title("## Purpose ##") == "Purpose"`.
5. Run the check, `cargo clippy -p vibe-dialect --all-targets -- -D warnings` and `cargo fmt --all --check`.
6. In `PROP-082-openspec-dialect.xml` replace `status="spec/done"` by `status="impl/done"` in the opening tags of exactly these eleven facts: `BASELINE-TITLE`, `BASELINE-PREAMBLE`, `PURPOSE-SECTION`, `OTHER-SECTIONS`, `REQUIREMENT-HEADER`, `REQUIREMENT-KEY`, `REQUIREMENT-TEXT-WITHOUT-UNIT`, `NON-REQUIREMENT-HEADING`, `REQUIREMENT-OUTSIDE-SECTION`, `UNIT-ORIGIN-LINES`, `LINES-TO-BLOCKS` (each opening tag reads `<NAME fact="true" status="spec/done">`). Change no other byte.

**Not in this entry.** Finding capability specs in a source tree, document paths, the recipe and its registry entry (POLY-OPENSPEC-BASELINE-3), the rules of section 8 that test text, scenarios or sections (POLY-OPENSPEC-RULES-1), tombstones (POLY-OPENSPEC-ARCHIVE-2).

Entries that write `crates/vibe-dialect/src/openspec/baseline.rs` or `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml` run one after another.
