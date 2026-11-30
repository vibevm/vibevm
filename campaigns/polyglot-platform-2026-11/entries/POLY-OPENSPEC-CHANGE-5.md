# POLY-OPENSPEC-CHANGE-5

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** Every delta spec of an open change is also lowered to a document `changes/<name>/<capability path>` in space `change` holding its ADDED and then MODIFIED payload units (the opening example gives `changes/shorten-idle-timeout/session` with `Idle_timeout`), and the recipe reports text of a delta spec that no entry carries, an unusable Purpose for a new capability, requirements under an unknown section, misplaced delta files and delta specs without any entry, with the codes and severities of PROP-082.

**Write.** `crates/vibe-dialect/src/openspec/mod.rs`, `crates/vibe-dialect/src/openspec/change.rs`, `crates/vibe-dialect/src/openspec/change/delta.rs`, `crates/vibe-dialect/src/openspec/change/document.rs` (new), `crates/vibe-dialect/tests/openspec_delta_documents.rs` (new), `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-dialect --test openspec_delta_documents`

**Depends on.** POLY-OPENSPEC-CHANGE-4

**Read first.**
- `crates/vibe-dialect/src/openspec/change/delta.rs` (CHANGE-3, CHANGE-4): `DeltaSpec`, `DeltaLayout`, `DeltaSection`, `DeltaKind`, `read_delta_spec` (where `read_requirement` returns the `RequirementUnit` whose `origins` this entry keeps), `removed_bullet_key`, `renamed_line`.
- `crates/vibe-dialect/src/openspec/change.rs`: `OpenChange`, `delta_specs`, `lower_open_change`; `openspec/mod.rs`: `lower`, `finish` (the collision rule), `diagnostic`.
- `crates/vibe-dialect/src/openspec/lex.rs`: `Lexed`, `is_boundary_line`, `has_text`, `starts_with_ignore_ascii_case`; `baseline.rs`: `capability_path`, `section_title`; `baseline/requirement.rs`: `last_text_line`.
- `crates/vibe-dialect/src/recipe.rs`: `LoweredDocument`, `Space`, `UnitOrigin`; `crates/vibe-specdoc/src/doc.rs`: `SpecDoc`, `Title`, `Section`.
- `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml` section `<deltas>`: DELTA-DISCOVERY, DELTA-SECTIONS, DELTA-DOCUMENT, DOCUMENT-PATH-COLLISION, DELTA-PURPOSE-FOR-NEW-CAPABILITY, UNAPPLIED-CONTENT; `<rules>`: RULE-UNKNOWN-REQUIREMENTS-SECTION, RULE-DELTA-WITHOUT-OPERATIONS, RULE-MISPLACED-DELTA.

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-082#DELTA-DOCUMENT, spec://org.vibevm.core/vibevm/common/PROP-082#DOCUMENT-PATH-COLLISION, spec://org.vibevm.core/vibevm/common/PROP-082#DELTA-SECTIONS, spec://org.vibevm.core/vibevm/common/PROP-082#DELTA-DISCOVERY, spec://org.vibevm.core/vibevm/common/PROP-082#DELTA-PURPOSE-FOR-NEW-CAPABILITY, spec://org.vibevm.core/vibevm/common/PROP-082#UNAPPLIED-CONTENT, spec://org.vibevm.core/vibevm/common/PROP-082#RULE-UNKNOWN-REQUIREMENTS-SECTION, spec://org.vibevm.core/vibevm/common/PROP-082#RULE-MISPLACED-DELTA, spec://org.vibevm.core/vibevm/common/PROP-082#RULE-DELTA-WITHOUT-OPERATIONS. Status: these nine facts become impl/done in this entry (step 6).

**Decisions already made.**
- `DeltaSpec` gains the field `pub origins: Vec<(String, Vec<UnitOrigin>)>`: for every operation of class `add` or `replace`, its id and the `origins` of the `RequirementUnit` that `read_requirement` returned for its block (requirement first, then its scenarios). `read_delta_spec` fills it; it is the only literal of `DeltaSpec`.
- New file `change/document.rs` (declared `pub mod document;` in `change.rs`), starting with `//! The documents and the unapplied text of delta specs (PROP-082 DELTA-DOCUMENT, UNAPPLIED-CONTENT).` and `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#DELTA-DOCUMENT");`. Public items:
  - `pub fn delta_document(spec: &DeltaSpec, change: &str, space: Space, prefix: &str) -> LoweredDocument`, with `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#DELTA-DOCUMENT")]`: `path` is `format!("{prefix}/{capability}")` (`prefix` is `changes/<name>` for an open change; POLY-OPENSPEC-ARCHIVE-1 passes `changes/archive/<archive name>`), `space` as given, `change: Some(change)`, `source` the delta spec, `doc.title = Some(Title { text: layout.title, id: None })`, no status, no preamble. First the payloads of the `add` operations, then those of the `replace` operations, each in operation order, skipping a payload whose id an earlier placed payload has; when the `add` group places at least one payload the document gets `Section { id: None, title: "ADDED Requirements".into(), sections: <those payloads>, ..Default::default() }`, then the same for `replace` with the title `MODIFIED Requirements`. `units` are the origins (from `spec.origins`) of the placed payloads, in that order. Nothing else enters the document.
  - `pub fn new_capability_purpose(spec: &DeltaSpec) -> Option<String>`, with `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#DELTA-PURPOSE-FOR-NEW-CAPABILITY")]`: for the section of kind `Purpose`, its body lines joined with `"\n"` and trimmed; `None` when there is no such section or the text is empty, contains `<!--`, or the body has an unmasked line that is a heading (`lexed.heading`) or a requirement header (`lexed.requirement_header`). POLY-WRITEBACK-OPENSPEC uses it for the skeleton of a new capability spec.
  - `pub fn is_loose_delta_heading(line: &str) -> bool`, the pattern of RULE-MISPLACED-DELTA `^##\s+(ADDED|MODIFIED|REMOVED|RENAMED)\s+Requirements(?:[ \t]+#+)?\s*$`, case-insensitive: `is_boundary_line(line)`; after `##` and whitespace one of the four words (ASCII case-insensitive); one or more whitespace characters; `Requirements` (ASCII case-insensitive); then a tail that is all whitespace, or spaces and tabs, one or more `#`, then only whitespace.
  - `pub fn delta_text_rules(spec: &DeltaSpec, capability_exists: bool, diagnostics: &mut Vec<Diagnostic>)`, with `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#UNAPPLIED-CONTENT")]`. It marks lines as unapplied (UNAPPLIED-CONTENT): the lines before the first section boundary except the frontmatter and the title line; every line of a section of kind `Other`, heading included, except a section that RULE-UNKNOWN-REQUIREMENTS-SECTION reports; the lines after the heading of an `Added` or `Modified` section before its first requirement header; the lines after the heading of a `Removed` section before its first entry; the lines after the heading of a `Renamed` section that `renamed_line` does not recognise (unmasked FROM and TO lines, paired or not, are not unapplied); and every line, heading included, of the section of kind `Purpose` when `capability_exists`. Each run of consecutive marked lines in which some line `has_text` gives a Warning `unsupported-construct` from the first to the last of its lines that `has_text`, message `this text of the delta spec belongs to no ADDED, MODIFIED, REMOVED or RENAMED entry, so it is not applied`. A section of kind `Other` whose title, with ASCII case ignored, ends with `requirement` or `requirements` preceded by the start of the title or a character that is not an ASCII letter, digit or `_`, and whose body has an unmasked requirement header, gives instead an Error `unsupported-construct` from its heading to `last_text_line` of the section with `format!("requirements under `## {title}` are not applied; only the ADDED, MODIFIED, REMOVED and RENAMED Requirements sections are")`. When `capability_exists` is false and there is a section of kind `Purpose` for which `new_capability_purpose` is `None`, a Warning `unsupported-construct` from its heading to `last_text_line` of the section, `the Purpose of this delta spec cannot become the Purpose of the new capability spec, so a placeholder takes its place`.
  - `pub fn misplaced_deltas(files: &[&SourceFile], specs_dir: &str, diagnostics: &mut Vec<Diagnostic>)`, with `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#RULE-MISPLACED-DELTA")]`: for every file below `specs_dir/` for which `capability_path(&file.path, specs_dir)` is `None`: the file `specs_dir/spec.md` always, and any other file whose name ends with `.md`, is UTF-8 and has an unmasked line with `is_loose_delta_heading`, gives an Error `unsupported-construct` without lines on that file, `format!("`{file}` is not read as a delta spec; move it to specs/<capability>/spec.md")`.
- `change.rs`: `lower_open_change` takes the extra parameter `files: &[&SourceFile]` (all files of the source tree) and returns `(LoweredChange, Vec<LoweredDocument>)`. For each delta spec of the change: `document::delta_text_rules(&spec, files.iter().any(|f| f.path == format!("specs/{}/spec.md", spec.capability)), diagnostics)`; when `spec.operations` is empty, an Error `unsupported-construct` on the delta spec without lines, `this delta spec holds no ADDED, MODIFIED, REMOVED or RENAMED entry, so nothing of it would be applied`; and `document::delta_document(&spec, &change.name, Space::Change, &change.directory)`. Then `document::misplaced_deltas(&change.files, &format!("{}/specs", change.directory), diagnostics)`. `openspec/mod.rs` pushes the returned documents into `lowered.documents`; `finish` settles path collisions between all documents with its existing rule (the file whose path comes first in byte order keeps the document; PROP-082 DOCUMENT-PATH-COLLISION).
- The operations of a delta spec whose document loses a collision stay in its change.
- Gates: no `unwrap`/`expect` in production code; `change/document.rs` ends near 260 lines, `change.rs` near 320, `change/delta.rs` near 475, `openspec_delta_documents.rs` near 210; no file over 600. `cargo test -p vibe-dialect` stays green (the earlier `openspec_*` tests have no unapplied text and keep their expectations). `cargo clippy -p vibe-dialect --all-targets -- -D warnings` and `cargo fmt --all --check` must pass. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Add the `origins` field to `DeltaSpec`; create `change/document.rs`; change `lower_open_change` and its call in `mod.rs`.
2. Create `crates/vibe-dialect/tests/openspec_delta_documents.rs` starting with `//! Delta documents and the text rules of delta specs (PROP-082 section 5).` and `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#DELTA-DOCUMENT");`, with the helpers of `openspec_deltas.rs`, the 21-line `SESSION` and 15-line `SHORTEN` constants of POLY-OPENSPEC-CHANGE-3, and `use vibe_specdoc::{from_xml, to_xml};`.
3. Test `delta_specs_become_change_documents`: lower `[("specs/session/spec.md", SESSION), ("changes/shorten-idle-timeout/specs/session/spec.md", SHORTEN)]`. The documents are `session` (baseline) and `changes/shorten-idle-timeout/session` with `space == Space::Change`, `change == Some("shorten-idle-timeout")`, `source == "changes/shorten-idle-timeout/specs/session/spec.md"`, units `[("Idle_timeout", 3, 15), ("Idle_timeout-s-Active_session_is_kept", 7, 10), ("Idle_timeout-s-Session_ends_when_idle", 12, 15)]`, no diagnostic, and `to_xml` of its `doc` equal to exactly (one final LF), which reads back equal with `from_xml`:
   ```
   <?xml version="1.0" encoding="UTF-8"?>
   <spec xmlns="https://vibevm.org/spec/1">
     <title>session</title>
     <section title="MODIFIED Requirements">
       <Idle_timeout title="Idle timeout" kind="req" key="Idle timeout">
         <p>The system SHALL end a session after 10 minutes without activity.</p>
         <Idle_timeout-s-Active_session_is_kept title="Active session is kept" kind="scenario" key="Active session is kept">
           <list ordered="false">
             <item>**WHEN** a request arrives within 10 minutes</item>
             <item>**THEN** the session stays open</item>
           </list>
         </Idle_timeout-s-Active_session_is_kept>
         <Idle_timeout-s-Session_ends_when_idle title="Session ends when idle" kind="scenario" key="Session ends when idle">
           <list ordered="false">
             <item>**WHEN** no request arrives for 10 minutes</item>
             <item>**THEN** the session is closed</item>
           </list>
         </Idle_timeout-s-Session_ends_when_idle>
       </Idle_timeout>
     </section>
   </spec>
   ```
   Then a collision: lowering `[("specs/changes/notes/other/spec.md", SESSION), ("changes/notes/specs/other/spec.md", "## ADDED Requirements\n### Requirement: X\nThe system SHALL x.\n#### Scenario: S\n- ok\n")]` gives one document `changes/notes/other` whose source is `changes/notes/specs/other/spec.md`, the change `notes` keeps its one operation `op-add-149c4559fc20`, and the only diagnostic is an Error `unsupported-construct` without lines on `specs/changes/notes/other/spec.md`: ``the document path `changes/notes/other` collides with the document of `changes/notes/specs/other/spec.md` when letter case is ignored, so this file gives no document``.
4. Test `text_rules_of_delta_specs`: the constant `MIXED` (a raw string, these 25 lines plus one final LF):
   ```
   Stray intro text.
   # Notes delta

   ## Purpose

   This purpose is not used because the capability exists.

   ## ADDED Requirements
   Text before the first header.
   ### Requirement: Fresh
   The system SHALL be fresh.
   #### Scenario: S
   - ok

   ## DEPRECATED Requirements
   ### Requirement: Old
   The system SHALL be old.

   ## Notes
   Free notes.

   ## RENAMED Requirements
   A line that is neither FROM nor TO.
   - FROM: ### Requirement: Fresh start
   - TO: ### Requirement: Fresher start
   ```
   Lower `[("specs/session/spec.md", SESSION), ("changes/mixed/specs/session/spec.md", MIXED), ("changes/notes/specs/other/spec.md", "# Other\n\n## Purpose\nOnly a purpose here, long enough to be used for a new capability spec.\n"), ("changes/notes/specs/third/spec.md", "## Purpose\n<!-- comment -->\n## ADDED Requirements\n### Requirement: Third\nThe system SHALL exist.\n#### Scenario: S\n- ok\n"), ("changes/notes/specs/spec.md", "## ADDED Requirements\n"), ("changes/notes/specs/third/notes.md", "## added   requirements\n"), ("changes/notes/specs/third/readme.txt", "## ADDED Requirements\n")]`. The diagnostics are exactly, in this order, as `(file, severity, start_line, end_line, message)` with code `unsupported-construct`: `(M, Warning, 1, 1, U)`, `(M, Warning, 4, 6, U)`, `(M, Warning, 9, 9, U)`, `(M, Error, 15, 17, "requirements under `## DEPRECATED Requirements` are not applied; only the ADDED, MODIFIED, REMOVED and RENAMED Requirements sections are")`, `(M, Warning, 19, 20, U)`, `(M, Warning, 23, 23, U)`, `("changes/notes/specs/other/spec.md", Error, None, None, "this delta spec holds no ADDED, MODIFIED, REMOVED or RENAMED entry, so nothing of it would be applied")`, `("changes/notes/specs/spec.md", Error, None, None, "`changes/notes/specs/spec.md` is not read as a delta spec; move it to specs/<capability>/spec.md")`, `("changes/notes/specs/third/notes.md", Error, None, None, "`changes/notes/specs/third/notes.md` is not read as a delta spec; move it to specs/<capability>/spec.md")`, `("changes/notes/specs/third/spec.md", Warning, 1, 2, "the Purpose of this delta spec cannot become the Purpose of the new capability spec, so a placeholder takes its place")`, where `M` is the file `changes/mixed/specs/session/spec.md` and `U` is the message `this text of the delta spec belongs to no ADDED, MODIFIED, REMOVED or RENAMED entry, so it is not applied`. The change `mixed` has exactly two operations, `op-add-7903a68b526f` (target `Fresh`, lines 10..13) and `op-rename-0d94d121ffdf` (target `Fresh_start`, `to_key` `Fresher start`, lines 24..25); the document `changes/notes/other` exists, has the title `Other` and no section and no unit. Also assert `new_capability_purpose` gives `Some("Only a purpose here, long enough to be used for a new capability spec.".into())` for the delta spec `other` read with `read_delta_spec` and `lex`, and `is_loose_delta_heading` is true for `"## added   requirements"` and `"##  REMOVED\tRequirements ##"`, false for `"## ADDED Requirement"` and `"### ADDED Requirements"`.
5. Run the check, `cargo test -p vibe-dialect`, `cargo clippy -p vibe-dialect --all-targets -- -D warnings` and `cargo fmt --all --check`.
6. In `PROP-082-openspec-dialect.xml` replace `status="spec/done"` by `status="impl/done"` in the opening tags of exactly: `DELTA-DOCUMENT`, `DOCUMENT-PATH-COLLISION`, `DELTA-SECTIONS`, `DELTA-DISCOVERY`, `DELTA-PURPOSE-FOR-NEW-CAPABILITY`, `UNAPPLIED-CONTENT`, `RULE-UNKNOWN-REQUIREMENTS-SECTION`, `RULE-MISPLACED-DELTA`, `RULE-DELTA-WITHOUT-OPERATIONS` (each reads `<NAME fact="true" status="spec/done">`). Change no other byte.

**Not in this entry.** The skeleton of a new capability spec (POLY-WRITEBACK-OPENSPEC), pins, near misses, conflicts, legacy deltas and `skip_specs` (POLY-OPENSPEC-CHANGE-6), archived changes (POLY-OPENSPEC-ARCHIVE-1).

Entries that write `crates/vibe-dialect/src/openspec/mod.rs`, `crates/vibe-dialect/src/openspec/change.rs`, `crates/vibe-dialect/src/openspec/change/delta.rs` or `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml` run one after another.
