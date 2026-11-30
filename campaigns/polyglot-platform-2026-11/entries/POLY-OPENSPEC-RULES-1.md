# POLY-OPENSPEC-RULES-1

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** Lowering capability specs with the recipe `openspec/2.2` reports the baseline rules of PROP-082 section 8 with their codes and severities: a missing or empty `Purpose`, a missing `Requirements` section or one without requirements, and a requirement without text (`unsupported-construct`, Error); a Purpose under 50 characters (`short-purpose`, Warning); a requirement without SHALL or MUST (`no-modal-word`, Warning); a requirement without scenario (`no-scenario`, Error).

**Write.** `crates/vibe-dialect/src/openspec/mod.rs`, `crates/vibe-dialect/src/openspec/rules.rs` (new), `crates/vibe-dialect/tests/openspec_rules.rs` (new), `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-dialect --test openspec_rules`

**Depends on.** POLY-OPENSPEC-BASELINE-3

**Read first.**
- `crates/vibe-dialect/src/openspec/mod.rs` (BASELINE-1..3): `diagnostic`, `lower`, the call of `baseline::lower_baseline`.
- `crates/vibe-dialect/src/openspec/baseline.rs`: `CapabilitySpec { doc, units, purpose, requirements_lines, requirements }`, `PurposeFacts`, `BaselineDocument`; `baseline/requirement.rs`: `RequirementFacts { key, text, scenarios, start_line, end_line }`.
- `crates/vibe-dialect/src/diagnostic.rs` (POLY-DIALECT-CRATE): `NO_MODAL_WORD`, `NO_SCENARIO`, `SHORT_PURPOSE`, `UNSUPPORTED_CONSTRUCT`, `Severity`. `SHORT_PURPOSE` and the 28-code `ALL_CODES` already exist: the planner applied the amendment of the closed list to PROP-081 in place, so this entry appends nothing to PROP-081.
- `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml` section `<rules>`: RULES-SCOPE, RULE-NO-MODAL-WORD, RULE-EMPTY-BODY, RULE-NO-SCENARIO, RULE-MISSING-SECTIONS, RULE-PURPOSE-LENGTH; PATTERN-MEANING (the meaning of `\b`).

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-082#RULE-MISSING-SECTIONS, spec://org.vibevm.core/vibevm/common/PROP-082#RULE-PURPOSE-LENGTH, spec://org.vibevm.core/vibevm/common/PROP-082#RULE-NO-MODAL-WORD, spec://org.vibevm.core/vibevm/common/PROP-082#RULE-EMPTY-BODY, spec://org.vibevm.core/vibevm/common/PROP-082#RULE-NO-SCENARIO. Status: RULE-MISSING-SECTIONS and RULE-PURPOSE-LENGTH become impl/done in this entry (step 6). RULE-NO-MODAL-WORD, RULE-EMPTY-BODY and RULE-NO-SCENARIO also govern the payload units of ADDED and MODIFIED blocks, so POLY-OPENSPEC-CHANGE-3, which calls `requirement_rules` on them, marks them done.

**Decisions already made.**
- `openspec/mod.rs` gains `pub mod rules;` after `pub mod baseline;`, and `lower` gains, directly after the call of `baseline::lower_baseline` and before the conversion to `LoweredDocument`, `for document in &baseline { lowered.diagnostics.extend(rules::capability_rules(&document.source, &document.spec)); }` (use the variable names of the existing code).
- `rules.rs` starts with `//! The rules of the edition openspec/2.2 that its grammar cannot express (PROP-082 section 8).` and `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#RULES-SCOPE");`. Its public items:
  - `pub fn has_modal_word(text: &str) -> bool`, with `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#RULE-NO-MODAL-WORD")]`: true when some line of `text` (split at `\n`) holds `SHALL` or `MUST` (case-sensitive) whose byte before (if any) and byte after (if any) are not an ASCII letter, ASCII digit or `_` (the `\b` of PATTERN-MEANING; a non-ASCII neighbour is "any other character").
  - `pub fn requirement_rules(file: &str, facts: &RequirementFacts) -> Vec<Diagnostic>`, with `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#RULE-EMPTY-BODY")]`: lines `(facts.start_line, facts.end_line)` for every diagnostic, in this order: when `facts.text` is empty, Error `unsupported-construct` with `format!("requirement `{key}` has no text; state it in a sentence with SHALL or MUST")` (RULE-EMPTY-BODY; no `no-modal-word` then); otherwise, when `!has_modal_word(&facts.text)`, Warning `no-modal-word` with `format!("requirement `{key}` should contain SHALL or MUST")`; then, when `facts.scenarios == 0`, Error `no-scenario` with `format!("requirement `{key}` has no scenario; add a `####` heading with a body below it")`.
  - `pub fn capability_rules(file: &str, spec: &CapabilitySpec) -> Vec<Diagnostic>`, with `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#RULE-MISSING-SECTIONS")]`, in this order: `spec.purpose == None` gives an Error `unsupported-construct` without lines, `this capability spec has no `## Purpose` section` (the message holds the backticks); a Purpose with empty `text` gives an Error `unsupported-construct` on `(start_line, start_line)`, `the Purpose section of this capability spec is empty`; a Purpose whose `text` is not empty and has fewer than 50 `char`s gives a Warning `short-purpose` on `(start_line, end_line)`, `format!("the Purpose has {count} characters; describe the capability in at least 50")` with `count = text.chars().count()`; `spec.requirements_lines == None` gives an Error `unsupported-construct` without lines, `this capability spec has no `## Requirements` section`; `Some((start, _))` with an empty `spec.requirements` gives an Error `unsupported-construct` on `(start, start)`, `the Requirements section of this capability spec holds no requirement`; then `requirement_rules` for every entry of `spec.requirements`, in order.
- Every diagnostic is built with `super::diagnostic(..)` and the file `file`. The recipe sorts all diagnostics in `finish` (DIAGNOSTIC-ORDER).
- Gates: no `unwrap`/`expect` in production code; `rules.rs` ends near 110 lines (POLY-OPENSPEC-CHANGE-6 adds the delta rules to it), `openspec_rules.rs` near 170; no file over 600. `cargo clippy -p vibe-dialect --all-targets -- -D warnings` and `cargo fmt --all --check` must pass. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Create `rules.rs` with the items above and wire `capability_rules` into `lower`.
2. Create `crates/vibe-dialect/tests/openspec_rules.rs` starting with `//! The baseline rules of the recipe openspec/2.2 (PROP-082 section 8).` and `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#RULES-SCOPE");`, using `vibe_dialect::{Severity, SourceFile, SourceTree, recipe}`, with `SESSION`, a byte copy of the 21-line constant `SESSION` in `crates/vibe-dialect/tests/openspec_baseline.rs` (POLY-OPENSPEC-BASELINE-3), a helper that lowers `&[(&str, &str)]` (path, text) through `recipe("openspec", "2.2").unwrap()`, and a helper that maps the diagnostics to `(file, severity, code, start_line, end_line, message)` tuples in the returned order.
3. Constant `RULES` (27 lines, one final LF):
   ```
   # Rules

   ## Purpose

   This capability exists to show every rule of the edition at once.

   ## Requirements

   ### Requirement: Silent
   The system logs in.

   #### Scenario: Works
   - ok

   ### Requirement: Empty

   #### Scenario: Has body
   - ok

   ### Requirement: Lonely
   The system SHALL stay alone.

   ### Requirement: Shallow
   The system SHALLOW does not count, nor does MUSTARD or must.

   #### Scenario: S
   - ok
   ```
   Test `requirement_rules_name_each_requirement`: lowering `[("specs/session/spec.md", SESSION), ("specs/rules/spec.md", RULES)]` gives exactly these four diagnostics, in this order, all with file `specs/rules/spec.md`: Warning `no-modal-word` lines 9..13 ``requirement `Silent` should contain SHALL or MUST``; Error `unsupported-construct` lines 15..18 ``requirement `Empty` has no text; state it in a sentence with SHALL or MUST``; Error `no-scenario` lines 20..21 ``requirement `Lonely` has no scenario; add a `####` heading with a body below it``; Warning `no-modal-word` lines 23..27 ``requirement `Shallow` should contain SHALL or MUST``. (The opening example and the Purpose of `RULES`, 65 characters, give none.)
4. Test `section_rules_name_the_heading_lines`: lowering three files, each text with one final LF — `specs/a/spec.md` = `"# X\n\nText.\n"`, `specs/b/spec.md` = `"## Purpose\n\n## Requirements\n\nNo requirement here.\n"`, `specs/c/spec.md` = `"## Purpose\nToo short.\n## Requirements\n### Requirement: A\nThe system SHALL a.\n#### Scenario: S\n- ok\n"` — gives exactly, in this order: `specs/a/spec.md` Error `unsupported-construct` no lines ``this capability spec has no `## Purpose` section``; `specs/a/spec.md` Error `unsupported-construct` no lines ``this capability spec has no `## Requirements` section``; `specs/b/spec.md` Error `unsupported-construct` lines 1..1 `the Purpose section of this capability spec is empty`; `specs/b/spec.md` Error `unsupported-construct` lines 3..3 `the Requirements section of this capability spec holds no requirement`; `specs/c/spec.md` Warning `short-purpose` lines 1..2 `the Purpose has 10 characters; describe the capability in at least 50`. Also assert `has_modal_word("x SHALL y")`, `has_modal_word("MUST.")`, `!has_modal_word("SHALL_NOT")`, `!has_modal_word("eMUST")` through `vibe_dialect::openspec::rules::has_modal_word`.
5. Run the check, `cargo clippy -p vibe-dialect --all-targets -- -D warnings` and `cargo fmt --all --check`.
6. In `PROP-082-openspec-dialect.xml` replace `<RULE-MISSING-SECTIONS fact="true" status="spec/done">` with `<RULE-MISSING-SECTIONS fact="true" status="impl/done">` and `<RULE-PURPOSE-LENGTH fact="true" status="spec/done">` with `<RULE-PURPOSE-LENGTH fact="true" status="impl/done">`. Change no other byte.

**Not in this entry.** The rules on delta specs and changes (`near-miss-key`, the delta half of `duplicate-key`, `conflicting-operations`, unpaired renames, unknown or misplaced delta sections, deltas without operations), running `requirement_rules` on payload units (the POLY-OPENSPEC-CHANGE entries), and the severities of archived changes (POLY-OPENSPEC-ARCHIVE-1).

Entries that write `crates/vibe-dialect/src/openspec/mod.rs`, `crates/vibe-dialect/src/openspec/rules.rs` or `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml` run one after another.
