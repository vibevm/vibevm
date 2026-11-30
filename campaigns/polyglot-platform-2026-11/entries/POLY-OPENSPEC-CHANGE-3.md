# POLY-OPENSPEC-CHANGE-3

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** Every requirement block of an ADDED or MODIFIED section of a delta spec `changes/<name>/specs/<capability path>/spec.md` becomes one `LoweredOperation` of class `add` or `replace` of its change, with the id `op-<class>-<first 12 hex digits of SHA-256(capability path, NUL, key)>` (the opening example gives `op-replace-617b4267f15a`), its target id, its payload unit and the lines of the block; the payload units get the rules of their requirement, and duplicate or refused names give no operation.

**Write.** `crates/vibe-dialect/src/openspec/change.rs`, `crates/vibe-dialect/src/openspec/change/delta.rs` (new), `crates/vibe-dialect/tests/openspec_deltas.rs` (new), `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-dialect --test openspec_deltas`

**Depends on.** POLY-OPENSPEC-CHANGE-2, POLY-OPENSPEC-RULES-1, POLY-OVERLAY-DELTA, POLY-DIALECT-CRATE

**Read first.**
- `crates/vibe-dialect/src/recipe.rs` (exists once POLY-DIALECT-CRATE is done; the planner gave the change types to that capability): `LoweredOperation { id, class, document, target, parent, base, to_key, reason, heir, payload, source, start_line, end_line }` (`class: OperationClass`, `payload: Option<vibe_specdoc::doc::Section>`) and the field `operations` of `LoweredChange`; both are re-exported at the crate root.
- `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml`: RECIPE-TYPES, the meaning of each field of `LoweredOperation`.
- `crates/vibe-core/src/manifest/change/delta.rs` (exists once POLY-OVERLAY-DELTA is done): `OperationClass` with `as_str` (`add`, `replace`, `remove`, `rename`, ...).
- `crates/vibe-dialect/src/openspec/change.rs` (CHANGE-2): `OpenChange`, `lower_open_change` and its `LoweredChange` literal (`operations: Vec::new()` today).
- `crates/vibe-dialect/src/openspec/baseline.rs`: `capability_path`, `section_title`, `DELTA_TITLES`; `baseline/requirement.rs`: `read_requirement`, `last_text_line`; `openspec/rules.rs`: `requirement_rules`; `openspec/mod.rs`: `diagnostic`, `is_document_path`; `openspec/lex.rs`: `Lexed`, `lex`, `heading`, `is_blank`.
- `crates/vibe-dialect/tests/openspec_baseline.rs` (BASELINE-3): the constant `SESSION` and the tree helper to copy.
- `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml` section `<deltas>`: DELTA-DISCOVERY, DELTA-FRONTMATTER, DELTA-SECTIONS, DELTA-REQUIREMENT-BLOCK, DELTA-TARGET-ADDRESSES, DELTA-ADDED, DELTA-MODIFIED, DELTA-OPERATION-IDS, DELTA-OPERATION-ORDER, OPERATION-FIELDS-OF-THIS-EDITION; LEXING-NORMALISATION in `<lexing>`; RULE-DUPLICATE-KEY and RULE-AMBIGUOUS-SCENARIO in `<rules>`.

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-082#DELTA-FRONTMATTER, spec://org.vibevm.core/vibevm/common/PROP-082#DELTA-REQUIREMENT-BLOCK, spec://org.vibevm.core/vibevm/common/PROP-082#DELTA-TARGET-ADDRESSES, spec://org.vibevm.core/vibevm/common/PROP-082#CHANGE-DISCOVERY, spec://org.vibevm.core/vibevm/common/PROP-082#RULE-AMBIGUOUS-SCENARIO, spec://org.vibevm.core/vibevm/common/PROP-082#RULE-NO-MODAL-WORD, spec://org.vibevm.core/vibevm/common/PROP-082#RULE-EMPTY-BODY, spec://org.vibevm.core/vibevm/common/PROP-082#RULE-NO-SCENARIO, spec://org.vibevm.core/vibevm/common/PROP-082#LEXING-NORMALISATION, and in part DELTA-ADDED, DELTA-MODIFIED, DELTA-OPERATION-IDS, DELTA-OPERATION-ORDER, RULE-DUPLICATE-KEY. Status: the nine named first become impl/done in this entry (step 5): with the delta specs read here, every Markdown file that LEXING-NORMALISATION names (capability specs since BASELINE-3, `tasks.md` since CHANGE-2, delta specs now) is normalised and refused with its UTF-8 diagnostic; its last sentence, that the patch backend starts from the same text, is the obligation of PATCH-BLOCK-BOUNDARIES, which POLY-WRITEBACK-OPENSPEC implements. DELTA-OPERATION-IDS, DELTA-OPERATION-ORDER and RULE-DUPLICATE-KEY wait for REMOVED and RENAMED (POLY-OPENSPEC-CHANGE-4); DELTA-ADDED and DELTA-MODIFIED for their pins (POLY-OPENSPEC-CHANGE-6).

**Decisions already made.**
- The type `LoweredOperation` and the field `operations` exist (POLY-DIALECT-CRATE, planner decision of 2026-11-30). This entry only fills them; it edits neither `recipe.rs` nor `lib.rs`. It imports `vibe_core::manifest::change::OperationClass` where it names a class.
- `change.rs` declares `pub mod delta;` and gains `pub fn delta_specs(change: &OpenChange<'_>, diagnostics: &mut Vec<Diagnostic>) -> Vec<delta::DeltaSpec>`: the files of the change with `capability_path(&file.path, &format!("{}/specs", change.directory))` = `Some(capability)`, sorted by capability path in byte order (not by file path: DELTA-OPERATION-ORDER). A capability path with `!is_document_path(capability)` gives an Error `unsupported-construct` on the file without lines, `format!("the capability path `{capability}` cannot be a document path, so this file is not lowered")`, and nothing else; a file that is not UTF-8 gives an Error `unsupported-construct` on the file without lines, `this file is not valid UTF-8, so it is not read`; every other one is `delta::read_delta_spec(&capability, &file.path, lexed, diagnostics)`. `lower_open_change` sets `operations` of its `LoweredChange` literal to the operations of all its delta specs, in that order.
- `change/delta.rs` starts with `//! Delta specs of the edition openspec/2.2 and their operations (PROP-082 section 5).` and `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#DELTA-SECTIONS");`. Public items (types derive `Debug, Clone, PartialEq, Eq`, enums also `Copy`):
  - `pub enum DeltaKind { Added, Modified, Removed, Renamed, Purpose, Other }`, `pub struct DeltaSection { pub kind: DeltaKind, pub title: String, pub heading: usize, pub end: usize }` (`heading` the index of its boundary line, `end` exclusive), `pub struct DeltaLayout { pub frontmatter: Option<Range<usize>>, pub title_line: Option<usize>, pub title: String, pub first_boundary: usize, pub sections: Vec<DeltaSection> }`.
  - `pub enum EntryKind { Added, Modified, Removed, RenamedFrom, RenamedTo }` and `pub struct DeltaEntry { pub kind: EntryKind, pub key: String, pub start_line: u32, pub end_line: u32 }`: one per name an operation uses (a rename pair gives two), for the rules of POLY-OPENSPEC-CHANGE-6.
  - `pub struct DeltaSpec { pub capability: String, pub source: String, pub lexed: Lexed, pub layout: DeltaLayout, pub operations: Vec<LoweredOperation>, pub entries: Vec<DeltaEntry> }`.
  - `pub fn frontmatter(lexed: &Lexed) -> Option<Range<usize>>` (DELTA-FRONTMATTER): line 1 is exactly `---`; the first later line exactly `---` closes it; the first line between them that is not blank (`is_blank`) is a key line: either `"` + one or more characters other than `"` + `"`, or `'` + one or more other than `'` + `'`, or one or more characters each `char::is_alphabetic`, `char::is_numeric`, `_`, `.` or `-` (the decision for `\p{L}` and `\p{N}`); then optional whitespace, then `:`, then the end of the line or a whitespace character. Then `Some(0..close + 1)`, else `None`.
  - `pub fn delta_layout(lexed: &Lexed, capability: &str) -> DeltaLayout`: boundaries (`lexed.is_boundary`) are looked for after the frontmatter only. The title is BASELINE-TITLE applied after the frontmatter: the first level-1 heading before the first boundary, else (or when empty) the last segment of `capability`. Each boundary opens a section to the next boundary or the end; its title is `section_title`; its kind is `Added`, `Modified`, `Removed`, `Renamed` when the title equals `ADDED Requirements`, `MODIFIED Requirements`, `REMOVED Requirements`, `RENAMED Requirements` under `eq_ignore_ascii_case`, `Purpose` for the first section whose title equals `Purpose` that way, `Other` otherwise.
  - `pub fn operation_id(class: OperationClass, capability: &str, key: &str) -> String` (DELTA-OPERATION-IDS): `format!("op-{}-{}", class.as_str(), &hex[..12])` where `hex` is the lowercase hex of SHA-256 over the bytes of `capability`, one byte 0, the bytes of `key` (`sha2` is a dependency of the crate).
  - `pub fn read_delta_spec(capability: &str, source: &str, lexed: Lexed, diagnostics: &mut Vec<Diagnostic>) -> DeltaSpec`, with `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#DELTA-REQUIREMENT-BLOCK")]`. This entry reads the `Added` and `Modified` sections, in file order (a later section of a class adds its entries after the earlier one); POLY-OPENSPEC-CHANGE-4 adds `Removed` and `Renamed` to the same walk.
- One ADDED or MODIFIED section: its requirement headers are the indexes `i` in `heading + 1..end` with `lexed.requirement_header(i).is_some()`; each starts a block to the next header or `end`. For a block with key `k` and `last = last_text_line(block)`: when `k` is `Purpose` or `Requirements`, an Error `invalid-key` over the header to `last` with `format!("requirement name `{k}` is the id of a section of a capability spec, so this entry gives no operation")`, no operation; when `encode_title(&k)` fails, an Error `invalid-key` with `format!("requirement name `{k}` gives no id under the title policy, so this entry gives no operation")`, no operation; when an earlier block of the same class (in any section of that class) had the key `k`, an Error `duplicate-key` with `format!("requirement `{k}` is named twice in `{title}`")` (`title` the section title as written), no operation and the block is not read; otherwise `read_requirement(&lexed, source, block, &k, &id)` (its diagnostics kept), then `requirement_rules(source, &unit.facts)` appended, and one operation `LoweredOperation { id: operation_id(class, capability, &k), class, document: capability, target: id, parent: Some("Requirements") for Add and None for Replace, base: None, to_key: None, reason: None, heir: None, payload: Some(unit.section), source, start_line: unit.facts.start_line, end_line: unit.facts.end_line }` and one `DeltaEntry` of kind `Added` or `Modified`. Class `OperationClass::Add` for ADDED, `OperationClass::Replace` for MODIFIED; never `Retext`.
- Lines before the first requirement header of a section, other sections and the Purpose section give nothing here (POLY-OPENSPEC-CHANGE-5 reports unapplied content). Operations of one delta spec are in file order of their blocks.
- Gates: no `unwrap`/`expect` in production code; `change/delta.rs` ends near 300 lines (POLY-OPENSPEC-CHANGE-4 adds about 150), `change.rs` near 290, `openspec_deltas.rs` near 190; no file over 600. `cargo test -p vibe-dialect` stays green. `cargo clippy -p vibe-dialect --all-targets -- -D warnings` and `cargo fmt --all --check` must pass. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Create `change/delta.rs` and wire `delta_specs` into `change.rs` (`lower_open_change` fills `operations`).
2. Create `crates/vibe-dialect/tests/openspec_deltas.rs` starting with `//! Delta specs of the recipe openspec/2.2 (PROP-082 section 5).` and `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#DELTA-SECTIONS");`, using `vibe_dialect::{LoweredOperation, Severity, SourceFile, SourceTree, recipe}`, `vibe_dialect::openspec::change::delta::{DeltaKind, delta_layout, frontmatter, operation_id}`, `vibe_dialect::openspec::lex::lex` and `vibe_core::manifest::change::OperationClass`, with `SESSION`, a byte copy of the 21-line constant `SESSION` in `crates/vibe-dialect/tests/openspec_baseline.rs`, and two more raw-string constants, each the fenced bytes plus one final LF. `SHORTEN` (15 lines, the delta spec of the opening example of PROP-082):
   ```
   ## MODIFIED Requirements

   ### Requirement: Idle timeout

   The system SHALL end a session after 10 minutes without activity.

   #### Scenario: Active session is kept

   - **WHEN** a request arrives within 10 minutes
   - **THEN** the session stays open

   #### Scenario: Session ends when idle

   - **WHEN** no request arrives for 10 minutes
   - **THEN** the session is closed
   ```
   `BIG` (31 lines):
   ```
   ---
   title: Session changes
   ---
   # Session delta

   ## ADDED Requirements

   ### Requirement: Remember me
   The system SHALL remember a user for 30 days.
   #### Scenario: Returning user
   - works
   #### Scenario: Returning user
   - again

   ### Requirement: Remember me
   The system SHALL do it twice.

   ### Requirement: Purpose
   The system SHALL not be read.

   ## MODIFIED Requirements

   ### Requirement: Idle timeout
   The session ends after 5 minutes.

   ## added requirements

   ### Requirement: Second section
   The system MUST be appended.
   #### Scenario: S
   - ok
   ```
3. Test `added_and_modified_blocks_become_operations`: lower `[("specs/session/spec.md", SESSION), ("changes/shorten-idle-timeout/specs/session/spec.md", SHORTEN), ("changes/big-change/specs/session/spec.md", BIG)]`. The changes are `big-change` then `shorten-idle-timeout`. `shorten-idle-timeout` has one operation: `id == "op-replace-617b4267f15a"`, `class == OperationClass::Replace`, `document == "session"`, `target == "Idle_timeout"`, `parent == None`, `base == None`, `source == "changes/shorten-idle-timeout/specs/session/spec.md"`, lines 3..15, and a payload with `id == Some("Idle_timeout")` and two child sections. `big-change` has three operations, as `(id, class, target, parent, start_line, end_line)`: `("op-add-a141df1ee0b8", Add, "Remember_me", Some("Requirements"), 8, 13)`, `("op-replace-617b4267f15a", Replace, "Idle_timeout", None, 23, 24)`, `("op-add-8045b70b5769", Add, "Second_section", Some("Requirements"), 28, 31)`; the payload of the first has exactly one child section. The diagnostics are exactly, in this order, all with file `changes/big-change/specs/session/spec.md`: `(Error, "ambiguous-key", 12, 13)`; `(Error, "duplicate-key", 15, 16)` with the message ``requirement `Remember me` is named twice in `ADDED Requirements` ``; `(Error, "invalid-key", 18, 19)` with ``requirement name `Purpose` is the id of a section of a capability spec, so this entry gives no operation``; `(Warning, "no-modal-word", 23, 24)`; `(Error, "no-scenario", 23, 24)`.
4. Test `layout_frontmatter_and_ids`: `operation_id(OperationClass::Replace, "session", "Idle timeout") == "op-replace-617b4267f15a"` and `operation_id(OperationClass::Add, "notifications", "Daily digest") == "op-add-57f7875bfb0d"`; with `let lexed = lex(BIG.as_bytes()).unwrap();`: `frontmatter(&lexed) == Some(0..3)`, `delta_layout(&lexed, "session")` has `title == "Session delta"` and section kinds `[Added, Modified, Added]` with titles `["ADDED Requirements", "MODIFIED Requirements", "added requirements"]`; `frontmatter` is `None` for `"---\n\n---\n"` and for `"---\nnot a key\n---\n"`, and `Some(0..3)` for `"---\n\"quoted key\": 1\n---\n"`. Then run the check, `cargo test -p vibe-dialect`, `cargo clippy -p vibe-dialect --all-targets -- -D warnings` and `cargo fmt --all --check`.
5. In `PROP-082-openspec-dialect.xml` replace `status="spec/done"` by `status="impl/done"` in the opening tags of exactly: `DELTA-FRONTMATTER`, `DELTA-REQUIREMENT-BLOCK`, `DELTA-TARGET-ADDRESSES`, `CHANGE-DISCOVERY`, `RULE-AMBIGUOUS-SCENARIO`, `RULE-NO-MODAL-WORD`, `RULE-EMPTY-BODY`, `RULE-NO-SCENARIO`, `LEXING-NORMALISATION` (each opening tag reads `<NAME fact="true" status="spec/done">`). Change no other byte.

**Not in this entry.** Any edit of `recipe.rs` or `lib.rs` (the change types belong to POLY-DIALECT-CRATE), REMOVED and RENAMED entries (POLY-OPENSPEC-CHANGE-4), delta documents, unapplied content and the Purpose of a delta (POLY-OPENSPEC-CHANGE-5), pins, near misses and conflicts between entries (POLY-OPENSPEC-CHANGE-6), archived changes.

Entries that write `crates/vibe-dialect/src/openspec/change.rs`, `crates/vibe-dialect/src/openspec/change/delta.rs` or `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml` run one after another.
