# POLY-OPENSPEC-LEX-1

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe_dialect::openspec::lex::lex` turns the bytes of an OpenSpec Markdown file into numbered, normalised lines with their fence masks, its helpers recognise headings, section boundaries, requirement headers and scenario headers with the titles PROP-082 defines, and `lines_to_blocks` turns a range of lines into pivot blocks, carrying chosen lines verbatim as `text` fences.

**Write.** `crates/vibe-dialect/src/lib.rs`, `crates/vibe-dialect/src/openspec/mod.rs` (new), `crates/vibe-dialect/src/openspec/lex.rs` (new), `crates/vibe-dialect/src/openspec/lex_tests.rs` (new), `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-dialect --lib openspec::lex_tests::`

**Depends on.** POLY-DIALECT-CRATE, POLY-DIALECT-BLOCKS

**Read first.**
- `crates/vibe-dialect/src/lib.rs` (exists once POLY-DIALECT-CRATE is done): the `pub mod` lines and the crate doc.
- `crates/vibe-dialect/src/diagnostic.rs` (exists once POLY-DIALECT-CRATE is done): `Diagnostic` with the fields `severity`, `code`, `message`, `file`, `start_line`, `end_line`, `address`, `fix`; `Severity { Error, Warning, Info }`; the code constants such as `OPAQUE_BLOCK`.
- `crates/vibe-dialect/src/blocks.rs` (exists once POLY-DIALECT-BLOCKS is done): `pub fn lower_blocks(markdown: &str, file: &str, first_line: u32) -> (Vec<BlockNode>, Vec<Diagnostic>)`.
- `crates/vibe-specdoc/src/doc.rs`: `BlockNode { when, block }`, `BlockNode::plain`, `Block::Paragraph(Unit)`, `Block::Fence { lang, fact, text }`, `Unit { fact, text }`.
- `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml` section `<lexing>`: LEXING-NORMALISATION, PATTERN-MEANING, FENCE-MASKING, HEADING-LINE, HEADING-CLOSING-SEQUENCE, LINES-TO-BLOCKS; section `<baseline>`: REQUIREMENT-HEADER, SCENARIO-HEADER, SCENARIO-KEY (only the line patterns are used here).

**Spec.** spec://org.vibevm.core/vibevm/common/PROP-082#HEADING-LINE, spec://org.vibevm.core/vibevm/common/PROP-082#HEADING-CLOSING-SEQUENCE, spec://org.vibevm.core/vibevm/common/PROP-082#LEXING-NORMALISATION, spec://org.vibevm.core/vibevm/common/PROP-082#FENCE-MASKING, spec://org.vibevm.core/vibevm/common/PROP-082#PATTERN-MEANING, spec://org.vibevm.core/vibevm/common/PROP-082#LINES-TO-BLOCKS. Status: HEADING-LINE and HEADING-CLOSING-SEQUENCE become impl/done in this entry (step 6). LEXING-NORMALISATION waits until the recipe reads every Markdown file it names, capability specs, `tasks.md` and delta specs, with its UTF-8 diagnostic (POLY-OPENSPEC-CHANGE-3), LINES-TO-BLOCKS for its callers (POLY-OPENSPEC-BASELINE-2), FENCE-MASKING and PATTERN-MEANING for the last line patterns (POLY-OPENSPEC-CHANGE-6).

**Decisions already made.**
- Module layout. `crates/vibe-dialect/src/lib.rs` gains the line `pub mod openspec;` after its last `pub mod` line. The module is public so that its items are not dead code before the recipe uses them; nothing is re-exported at the crate root. `crates/vibe-dialect/src/openspec/mod.rs` is new with exactly this text:
  ```rust
  //! The edition `openspec/2.2` of the dialect `openspec` (PROP-082): the
  //! files of an OpenSpec directory read into lowered documents, lowered
  //! changes and diagnostics. The module owns its lexer; no other edition
  //! uses it (PROP-081 EDITION-ADDRESS-IMMUTABILITY).

  specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#EDITION-IDENTITY");

  pub mod lex;

  #[cfg(test)]
  mod lex_tests;
  ```
- Lexing rule (DESIGN section 18): this lexer belongs to the edition alone. No code of `crates/vibe-dialect/src/speckit/` may call it, and it calls nothing of `speckit/`. It uses no regular expression crate: every pattern is a hand-written function with the meanings of PATTERN-MEANING, quoted below.
- `lex.rs` starts with `//! The lexer of the edition openspec/2.2 (PROP-082 section 2): normalised lines, masked fences, headings with line numbers.` and then `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#LEXING-NORMALISATION");`. Imports: `use std::ops::Range;`, `use vibe_specdoc::doc::{Block, BlockNode};`, `use crate::blocks::lower_blocks;`, `use crate::diagnostic::Diagnostic;` (the module paths POLY-DIALECT-CRATE-1 and POLY-DIALECT-BLOCKS-1 create; the signature `lower_blocks(markdown: &str, file: &str, first_line: u32) -> (Vec<BlockNode>, Vec<Diagnostic>)` is the one PROP-081 BLOCK-LOWERING owns).
- Pattern meanings (PROP-082 PATTERN-MEANING), which every function below follows: a pattern is applied to one normalised line; `\s` is one character for which `char::is_whitespace` is true; `\d` is one ASCII digit; `.` is any character; "case-insensitive" folds ASCII letters only (`str::eq_ignore_ascii_case` on the bytes of the prefix, never `to_lowercase`).
- Public items of `lex.rs`, with exactly these signatures and meanings:
  - `#[derive(Debug, Clone, PartialEq, Eq)] pub struct Lexed { pub lines: Vec<String>, pub masked: Vec<bool> }`. `lines[i]` is line `i + 1`; `masked[i]` says whether that line is masked by a fence. Methods, each `false`/`None` for a masked line or an index out of range: `pub fn len(&self) -> usize`, `pub fn is_empty(&self) -> bool`, `pub fn heading(&self, index: usize) -> Option<Heading>`, `pub fn is_boundary(&self, index: usize) -> bool`, `pub fn requirement_header(&self, index: usize) -> Option<String>`, `pub fn is_scenario_header(&self, index: usize) -> bool`, `pub fn ends_scenario_body(&self, index: usize) -> bool`; each applies the free function of the same meaning below to `lines[index]` when the line is not masked.
  - `pub fn lex(bytes: &[u8]) -> Option<Lexed>`: `None` when the bytes are not valid UTF-8 (`std::str::from_utf8`); otherwise `normalise`, `split_lines`, `mask_fences`.
  - `pub fn normalise(text: &str) -> String`: removes one U+FEFF at the start; replaces every CR LF pair by LF; a CR not followed by LF stays as an ordinary character.
  - `pub fn split_lines(text: &str) -> Vec<String>`: splits at every LF; an LF at the very end starts no further line; the empty text has no line. So `"a\nb\n"` and `"a\nb"` give `["a", "b"]`, `"\n"` gives `[""]`, `""` gives `[]`.
  - `pub fn mask_fences(lines: &[String]) -> Vec<bool>`: reads the lines from the first. Outside a fence, a line opens one when, after its leading whitespace, it starts with a run of 3 or more `` ` `` or 3 or more `~` (the whole run of that character), except that a backtick run does not open a fence when the rest of the line contains a backtick. Inside a fence a line closes it when, after its leading whitespace, it is a run of the opening character at least as long as the opening run (and at least 3), followed only by whitespace. The opening line, the closing line and every line between are masked; an unclosed fence masks to the end.
  - `#[derive(Debug, Clone, PartialEq, Eq)] pub struct Heading { pub level: usize, pub title: String }` and `pub fn heading(line: &str) -> Option<Heading>`: the pattern `^(#{1,6})\s+(.+)$`. The `#` run has 1 to 6 characters and the next character is whitespace, and at least two characters follow the run (one for `\s+`, one for `.+`); `level` is the run length; `title` is `heading_title` of the rest after the run with its leading whitespace removed.
  - `pub fn heading_title(captured: &str) -> String` (HEADING-CLOSING-SEQUENCE): let `t` be `captured` without trailing spaces and tabs; let `u` be `t` without its trailing `#` characters; when `u` is as long as `t` (no `#`), or `u` does not end with a space or a tab, the result is `captured` trimmed (`str::trim`); otherwise it is `u` without trailing spaces and tabs, then trimmed.
  - `pub fn is_boundary_line(line: &str) -> bool`: `^##\s+`, that is the line starts with `##` and its third character is whitespace (`"## "` is a boundary although it is not a heading).
  - `pub fn requirement_header_key(line: &str) -> Option<String>`: `^###\s*Requirement:\s*(.+)\s*$`, case-insensitive. The line starts with `###`; after optional whitespace comes `Requirement:` (ASCII case-insensitive); the rest after it must not be empty; the key is `heading_title` of that rest with its leading whitespace removed (so `"### Requirement: "` gives `Some("")` and `"### Requirement:"` gives `None`).
  - `pub fn is_scenario_header_line(line: &str) -> bool`: `^####\s+`.
  - `pub fn scenario_key(line: &str) -> String` (SCENARIO-KEY, for a line that is a scenario header): the text after `####` with leading whitespace removed, made a title by `heading_title`; then a leading `Scenario:` (ASCII case-insensitive) is removed; then the result is trimmed.
  - `pub fn ends_scenario_body_line(line: &str) -> bool`: `^#{1,4}\s`: a `#` run of 1 to 4 characters followed by a whitespace character.
  - `pub fn is_blank(line: &str) -> bool`: every character is a space or a tab (the empty line is blank); the blank line of PROP-081 UNIT-ORIGIN.
  - `pub fn has_text(line: &str) -> bool`: some character is not whitespace (`char::is_whitespace`).
  - `pub fn starts_with_ignore_ascii_case(text: &str, prefix: &str) -> bool`.
  - `pub fn line_number(index: usize) -> u32`: `index + 1` as `u32` through `u32::try_from(..).unwrap_or(u32::MAX)`.
  - `#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum LineRole { Markdown, Text, Omit }` and `pub fn lines_to_blocks(lexed: &Lexed, file: &str, range: Range<usize>, role: impl Fn(usize) -> LineRole) -> (Vec<BlockNode>, Vec<Diagnostic>)` (LINES-TO-BLOCKS): walks `range` in order. Consecutive `Markdown` lines form a run; a run is joined with `"\n"` (masked lines included) and passed to `lower_blocks(text, file, line_number(first index of the run))`, whose blocks and diagnostics are appended in order; a run in which no line `has_text` is skipped and gives nothing. A `Text` line ends the current run and becomes `BlockNode::plain(Block::Fence { lang: Some("text".to_string()), fact: None, text: <the line verbatim> })`. An `Omit` line ends the current run and gives nothing. Indexes outside `0..lexed.len()` are ignored.
- Every pattern function looks only at its one line. None of them consults `masked`; the `Lexed` methods do.
- Gates the focused check does not run: `vibe-dialect` is in `gated` of `conform.toml` (POLY-DIALECT-CRATE put it there), so production code has no `unwrap` or `expect` (use `unwrap_or`, `strip_prefix` and `get`), no `#[allow]` without a reason, and every new file starts with `specmark::scope!`. Public items outside `src/lib.rs` need no doctest; `pub mod openspec;` in `lib.rs` is not an item that needs one. Every file stays under 600 lines (`lex.rs` ends near 330 lines, `lex_tests.rs` near 230). `cargo clippy -p vibe-dialect --all-targets -- -D warnings` and `cargo fmt --all --check` must pass. `specmap.json` is regenerated by the lead, never by the executor.

**Tests and steps.**
1. Add `pub mod openspec;` to `crates/vibe-dialect/src/lib.rs`; create `openspec/mod.rs` with the text above.
2. Create `openspec/lex.rs` with the items above; put `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#HEADING-LINE")]` on `heading`, `is_boundary_line`, `requirement_header_key`, `is_scenario_header_line` and `ends_scenario_body_line`; `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#HEADING-CLOSING-SEQUENCE")]` on `heading_title` and `scenario_key`; `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#FENCE-MASKING")]` on `mask_fences`; `#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#LINES-TO-BLOCKS")]` on `lines_to_blocks`.
3. Create `openspec/lex_tests.rs` starting with `//! The lexer of the edition openspec/2.2 (PROP-082 section 2).` and `specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#LEXING-NORMALISATION");`, then `use super::lex::*;`, `use vibe_specdoc::doc::{Block, BlockNode, Unit};` and these tests (each `#[test]`):
   - `normalisation_numbers_lines`: `lex(b"\xEF\xBB\xBF# T\r\nA\rB\nC\n").unwrap().lines == ["# T", "A\rB", "C"]`; `lex(b"").unwrap().lines` is empty; `lex(b"\n").unwrap().lines == [""]`; `lex(b"a").unwrap().lines == ["a"]`; `lex(&[0xFF]).is_none()`; `line_number(0) == 1`.
   - `fences_mask_their_lines`: with exactly these 18 lines (the Rust source to write; line 14 is four spaces then four backticks, line 17 is four backticks then two spaces)
     ```rust
     let lines: Vec<String> = [
         "Intro",
         "```markdown",
         "## Requirements",
         "```",
         "## Purpose",
         "~~~~",
         "### Requirement: Hidden",
         "~~~",
         "#### Scenario: Hidden",
         "~~~~~",
         "After",
         "``` not `a fence`",
         "## Visible",
         "    ````",
         "```",
         "still masked",
         "````  ",
         "end",
     ]
     .iter()
     .map(|line| line.to_string())
     .collect();
     ```
     `mask_fences(&lines)` is `[false, true, true, true, false, true, true, true, true, true, false, false, false, true, true, true, true, false]`.
   - `headings_and_titles`: `heading("## Purpose") == Some(Heading { level: 2, title: "Purpose".into() })`; `heading("###### Six").unwrap().level == 6`; `heading("##\tTab").unwrap().title == "Tab"`; `heading("#x")`, `heading("####### x")`, `heading(" # x")` and `heading("## ")` are `None`; `heading("##  ") == Some(Heading { level: 2, title: String::new() })`; `heading_title` gives `"C#"` for `"C#"`, `"Login"` for `"Login ##"`, `"Login ## "` and `"Login\t#"`, `"##"` for `"##"`, `"Login #x"` for `"Login #x"`, `"Purpose #"` for `"Purpose # #"`; `is_boundary_line` is true for `"## x"`, `"##\tx"`, `"## "` and false for `"### x"`, `"##x"`, `"##"`.
   - `requirement_and_scenario_headers`: `requirement_header_key` gives `Some("Idle timeout")` for `"### Requirement: Idle timeout"`, `Some("X")` for `"###Requirement: X"`, `"### requirement: X"` and `"### REQUIREMENT:X"`, `Some("")` for `"### Requirement: "`, `Some("C#")` for `"### Requirement: C#"`, `Some("Login")` for `"### Requirement: Login ##"`, `Some("Spaced  name")` for `"###  Requirement:  Spaced  name  "`, and `None` for `"#### Requirement: X"`, `"### Requirement:"`, `"### Notes"`. `is_scenario_header_line` is true for `"#### Scenario: Active session is kept"` and `"#### "`, false for `"####x"` and `"##### x"`; `scenario_key` gives `"Active session is kept"`, `"x"` for `"#### scenario:x"`, `"Plain name"` for `"#### Plain name ##"` and `""` for `"#### Scenario:"`. `ends_scenario_body_line` is true for `"# x"`, `"### x"`, `"#### x"`, `"## "` and false for `"##### x"`, `"#x"`.
   - `masked_lines_are_never_structure`: `let lexed = lex(b"## Purpose\n```\n## Requirements\n### Requirement: Hidden\n#### Scenario: Hidden\n```\n#### Scenario: Seen\n").unwrap();` then `lexed.is_boundary(0)`, not `lexed.is_boundary(2)`, `lexed.heading(2) == None`, `lexed.requirement_header(3) == None`, not `lexed.is_scenario_header(4)`, `lexed.is_scenario_header(6)`, `lexed.ends_scenario_body(6)`, not `lexed.ends_scenario_body(4)`, and `lexed.heading(99) == None`.
   - `lines_to_blocks_carries_text_and_omits_lines`: with `let lexed = lex(b"First paragraph\n\n### Notes\nSecond\n**Refines**: spec://org.acme/x/common/A#B\nThird\n   \n").unwrap();` and `let role = |i: usize| match i { 2 => LineRole::Text, 4 => LineRole::Omit, _ => LineRole::Markdown };`, `lines_to_blocks(&lexed, "specs/s/spec.md", 0..lexed.len(), role)` returns no diagnostic and exactly these four blocks: `BlockNode::plain(Block::Paragraph(Unit { fact: None, text: "First paragraph".into() }))`, `BlockNode::plain(Block::Fence { lang: Some("text".into()), fact: None, text: "### Notes".into() })`, `BlockNode::plain(Block::Paragraph(Unit { fact: None, text: "Second".into() }))`, `BlockNode::plain(Block::Paragraph(Unit { fact: None, text: "Third".into() }))`.
   - `lines_to_blocks_numbers_diagnostics_from_the_run`: `let lexed = lex(b"skip\nskip\ntext\n\n##### Deep\n").unwrap();` and `lines_to_blocks(&lexed, "f.md", 2..5, |_| LineRole::Markdown)` gives two blocks, the paragraph `text` and `Block::Fence { lang: Some("text".into()), fact: None, text: "##### Deep".into() }`, and exactly one diagnostic with `code == "opaque-block"`, `file == Some("f.md".into())`, `start_line == Some(5)` and `end_line == Some(5)` (the run starts at line 3, so `lower_blocks` received `first_line = 3`).
4. Declare the test module in `mod.rs` (already in the text above) and run the check.
5. Run `cargo clippy -p vibe-dialect --all-targets -- -D warnings` and `cargo fmt --all --check`; fix only files of the Write area.
6. In `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml` replace `<HEADING-LINE fact="true" status="spec/done">` with `<HEADING-LINE fact="true" status="impl/done">` and `<HEADING-CLOSING-SEQUENCE fact="true" status="spec/done">` with `<HEADING-CLOSING-SEQUENCE fact="true" status="impl/done">`. Change no other byte of the file.

**Not in this entry.** Reading requirement blocks, sections or deltas (the baseline and change entries), a recipe or a registry entry, any lexer shared with `speckit/`, and the regular expression crate.

Entries that write `crates/vibe-dialect/src/lib.rs`, `crates/vibe-dialect/src/openspec/mod.rs` or `vibevm/vibespecs/common/PROP-082-openspec-dialect.xml` run one after another.
