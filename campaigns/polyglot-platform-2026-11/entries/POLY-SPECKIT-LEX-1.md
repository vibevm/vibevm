# POLY-SPECKIT-LEX-1

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe_dialect::speckit::lex::lex` turns the text of a Spec Kit file into numbered, normalised lines, masks fences, HTML comments and a front matter, marks separator lines, finds the title line and the heading lines (`##`/`###` for `spec.md` and the constitution, `##` to `######` otherwise) with their levels, parents and section ends, and reports an unclosed fence or comment with an `unsupported-construct` warning.

**Write.** `crates/vibe-dialect/src/lib.rs`, `crates/vibe-dialect/src/speckit/mod.rs` (new), `crates/vibe-dialect/src/speckit/lex.rs` (new), `crates/vibe-dialect/src/speckit/rules.rs` (new), `crates/vibe-dialect/src/speckit/lex_tests.rs` (new), `vibevm/vibespecs/common/PROP-083-speckit-dialect.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-dialect --lib speckit::lex_tests::`

**Depends on.** POLY-DIALECT-CRATE

**Read first.**
- `crates/vibe-dialect/src/lib.rs` (exists once POLY-DIALECT-CRATE is done): the `pub mod` lines (`pub mod diagnostic;`, `pub mod recipe;`, `pub mod registry;`, and `pub mod blocks;`/`pub mod openspec;` when those entries landed).
- `crates/vibe-dialect/src/diagnostic.rs` (exists once POLY-DIALECT-CRATE is done): `pub struct Diagnostic { severity, code, message, file, start_line, end_line, address, fix }`, `pub enum Severity { Error, Warning, Info }`, the constant `UNSUPPORTED_CONSTRUCT`.
- `crates/vibe-dialect/src/openspec/mod.rs` (exists once POLY-OPENSPEC-LEX is done; may be absent): the same layout idea, a public edition module with a public `lex` module. This entry shares no code with it.
- `vibevm/vibespecs/common/PROP-083-speckit-dialect.xml` section `<lines>`: LEXING-NORMALISATION (flipped in step 6), FENCE-MASKING, HTML-COMMENT-MASKING, FRONT-MATTER, SEPARATOR-LINE, OUTLINE-HEADINGS; section `<rules>`: RULE-UNCLOSED-REGION.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-083#LEXING-NORMALISATION`, and the lexer halves of `#FENCE-MASKING`, `#HTML-COMMENT-MASKING`, `#FRONT-MATTER`, `#SEPARATOR-LINE`, `#OUTLINE-HEADINGS` and `#RULE-UNCLOSED-REGION` (the entries that lower documents finish them). Status: LEXING-NORMALISATION becomes impl/done in this entry (step 6).

**Decisions already made.**
- The check before and after the work: today `vibe-dialect` has no module `speckit`, so the filter matches no test and the wrapper exits non-zero. After the work eight unit tests run and pass.
- The rules this lexer implements, restated so no PROP has to be read. Normalisation: a byte order mark at the start is removed; every CR LF pair becomes LF, a CR not followed by LF stays; the text is split at LF; a last line without LF is a line and a file that ends with LF has no empty line after it (an empty file has no line); lines are numbered from 1; trailing spaces and tabs (only U+0020 and U+0009) are removed from every line. A blank line is empty after that. Front matter: when line 1 is exactly `---` and a later line is exactly `---`, lines 1 to the first such later line are masked and the lines between become the YAML text, joined by LF; without a later `---` there is no front matter. Fences and comments are found in one pass after the front matter: a fence opens at a line whose text after leading spaces and tabs starts with three or more backticks (the rest of the line holds no backtick) or three or more tildes, and closes at the first later line whose text after leading spaces and tabs is only a run of the same character at least as long; an HTML comment opens at a line whose text after leading spaces and tabs starts with `<!--` and closes on the first line that holds `-->` after that opening (the opening line itself when `-->` follows the `<!--` there); inside a fence no comment opens and inside a comment no fence opens; every line of a region is masked; a region that never closes masks every line to the end of the file and gives the diagnostic of RULE-UNCLOSED-REGION, whose lines are the opening line and the last line of the file. The title line is the first unmasked line of the form `# <text>` with non-empty text. A heading line is an unmasked line of `#` characters, one space and non-empty text, with 2 or 3 `#` under `Outline::Spec` and 2 to 6 under `Outline::Plain`; its section ends before the next heading line of the same or a lower level, and its parent is the nearest open heading of a lower level. A separator line is an unmasked line exactly `---` whose previous line is blank, is the title line or a heading line, or does not exist.
- Module layout. `crates/vibe-dialect/src/lib.rs` gains the line `pub mod speckit;` directly after its last `pub mod` line. The edition module and its modules are public, as `openspec` is, so that their items are not dead code before the recipe uses them; nothing is re-exported at the crate root. DESIGN section 18 "Lexing rule": this lexer belongs to `speckit/1.4` alone; no code of `crates/vibe-dialect/src/openspec/` calls it and it calls nothing there. It uses no regular expression.
- `rules.rs` is the one home of the messages of PROP-083 section 10; later entries append one function per rule. It imports the code constants through the module alias `codes`, so later entries never edit its `use` line.
- Gates the focused check does not run: `vibe-dialect` is gated, so production code (`mod.rs`, `lex.rs`, `rules.rs`) has no `unwrap` or `expect` (tests may use them); every new file starts with `specmark::scope!`; `lex` carries a `#[spec]` edge; no public item of `lib.rs` is added, so no doctest is due. File budget 600: `lex.rs` ends near 270 lines, `lex_tests.rs` near 170, `rules.rs` near 45. Run `cargo test -p vibe-dialect`, `cargo fmt --all` and `cargo clippy -p vibe-dialect --all-targets -- -D warnings`. `specmap.json` is regenerated by the lead on the main tree.

**Tests and steps.**
1. Add `pub mod speckit;` to `crates/vibe-dialect/src/lib.rs` directly after its last `pub mod` line. Create `crates/vibe-dialect/src/speckit/mod.rs` with exactly this text:
   ```rust
   //! The edition `speckit/1.4` of the dialect `speckit` (PROP-083): the files
   //! of a Spec Kit project read as lowered documents, lowered changes and
   //! diagnostics. The edition owns its lexer; no other edition uses it
   //! (PROP-081 #EDITION-ADDRESS-IMMUTABILITY).

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#EDITION-IDENTITY");

   pub mod lex;
   pub mod rules;

   #[cfg(test)]
   mod lex_tests;
   ```
2. Create `crates/vibe-dialect/src/speckit/rules.rs` with exactly this text:
   ```rust
   //! The diagnostics of the edition `speckit/1.4` (PROP-083 section 10).
   //!
   //! One function per rule, each with the code, the severity and the exact
   //! message of its fact; in a message a name in braces is the value the rule
   //! names and every other character is literal. `file` is the source file,
   //! relative to the declared directory. A recipe never sets `address` or
   //! `fix`, and a diagnostic never stops lowering (#DIAGNOSTIC-FORM).

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#DIAGNOSTIC-FORM");

   use crate::diagnostic::{self as codes, Diagnostic, Severity};

   /// One diagnostic of this edition; `lines` are its first and last line.
   fn make(
       severity: Severity,
       code: &'static str,
       file: &str,
       lines: Option<(u32, u32)>,
       message: String,
   ) -> Diagnostic {
       Diagnostic {
           severity,
           code,
           message,
           file: Some(file.to_string()),
           start_line: lines.map(|(first, _)| first),
           end_line: lines.map(|(_, last)| last),
           address: None,
           fix: None,
       }
   }

   /// #RULE-UNCLOSED-REGION for a fence opened at `line`; the file ends at `last`.
   pub fn unclosed_fence(file: &str, line: u32, last: u32) -> Diagnostic {
       make(
           Severity::Warning,
           codes::UNSUPPORTED_CONSTRUCT,
           file,
           Some((line, last)),
           format!("the fence opened at line {line} is never closed; every later line of the file is its content"),
       )
   }

   /// #RULE-UNCLOSED-REGION for an HTML comment opened at `line`.
   pub fn unclosed_comment(file: &str, line: u32, last: u32) -> Diagnostic {
       make(
           Severity::Warning,
           codes::UNSUPPORTED_CONSTRUCT,
           file,
           Some((line, last)),
           format!("the comment opened at line {line} is never closed; every later line of the file is its content"),
       )
   }
   ```
3. Create `crates/vibe-dialect/src/speckit/lex.rs` with exactly this text:
   ````rust
   //! The lexer of the edition `speckit/1.4` (PROP-083 section 3).
   //!
   //! It turns the text of one file into numbered, normalised lines, masks the
   //! lines that can never be structure (a fence, an HTML comment, a front
   //! matter), finds the separator lines, the title line and the heading lines,
   //! and links every heading to its parent and to the end of its section.

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#LEXING-NORMALISATION");

   use std::ops::Range;

   use specmark::spec;

   use super::rules;
   use crate::diagnostic::Diagnostic;

   /// Which heading lines open sections (PROP-083 #OUTLINE-HEADINGS).
   #[derive(Debug, Clone, Copy, PartialEq, Eq)]
   pub enum Outline {
       /// `spec.md` and the constitution: `##` and `###`.
       Spec,
       /// Every other lowered file: `##` to `######`.
       Plain,
   }

   /// One line of a file after #LEXING-NORMALISATION.
   #[derive(Debug, Clone, PartialEq, Eq)]
   pub struct Line {
       /// The number of the line in the file, counted from 1.
       pub number: u32,
       /// The text without its line ending and without trailing spaces and tabs.
       pub text: String,
       /// The line lies in a fence, an HTML comment or the front matter.
       pub masked: bool,
       /// The line is a separator line (#SEPARATOR-LINE).
       pub separator: bool,
   }

   impl Line {
       /// The line is empty after normalisation.
       pub fn is_blank(&self) -> bool {
           self.text.is_empty()
       }
   }

   /// One heading line and the section it opens (#OUTLINE-HEADINGS).
   #[derive(Debug, Clone, PartialEq, Eq)]
   pub struct Heading {
       /// Index of the heading line in `Lexed::lines`.
       pub line: usize,
       /// The number of `#` characters.
       pub level: usize,
       /// The heading text: the line after the `#` run and one space.
       pub text: String,
       /// Index in `Lexed::lines` of the first line after the section.
       pub end: usize,
       /// Index in `Lexed::headings` of the nearest enclosing heading.
       pub parent: Option<usize>,
   }

   /// The front matter of a file (#FRONT-MATTER).
   #[derive(Debug, Clone, PartialEq, Eq)]
   pub struct FrontMatter {
       /// Index in `Lexed::lines` of the closing `---` line.
       pub end: usize,
       /// The lines between the two `---` lines, joined by LF.
       pub yaml: String,
   }

   /// Everything the lexer finds in one file.
   #[derive(Debug, Clone, PartialEq, Eq)]
   pub struct Lexed {
       pub lines: Vec<Line>,
       pub front_matter: Option<FrontMatter>,
       /// Index in `lines` of the title line.
       pub title: Option<usize>,
       /// The heading lines in source order.
       pub headings: Vec<Heading>,
       /// What #RULE-UNCLOSED-REGION reports.
       pub diagnostics: Vec<Diagnostic>,
   }

   impl Lexed {
       /// The lines of the body of the preamble (`None`) or of heading `heading`:
       /// after its heading line, up to its first child heading line or the end
       /// of its section (#BODY-TEXT).
       pub fn body(&self, heading: Option<usize>) -> Range<usize> {
           let Some(index) = heading else {
               return 0..self.headings.first().map_or(self.lines.len(), |first| first.line);
           };
           let Some(own) = self.headings.get(index) else {
               return 0..0;
           };
           let stop = self
               .headings
               .get(index + 1)
               .filter(|next| next.line < own.end)
               .map_or(own.end, |next| next.line);
           own.line + 1..stop
       }
   }

   /// Lex the text of `file` for the outline `outline` (PROP-083 section 3).
   #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-083#LEXING-NORMALISATION")]
   pub fn lex(file: &str, text: &str, outline: Outline) -> Lexed {
       let mut lines = normalise(text);
       let front_matter = front_matter(&mut lines);
       let start = front_matter.as_ref().map_or(0, |front| front.end + 1);
       let mut diagnostics = Vec::new();
       mask_regions(file, &mut lines, start, &mut diagnostics);
       let title = lines.iter().position(|line| {
           !line.masked && line.text.strip_prefix("# ").is_some_and(|rest| !rest.is_empty())
       });
       let mut headings = Vec::new();
       for (index, line) in lines.iter().enumerate() {
           if line.masked {
               continue;
           }
           if let Some((level, text)) = heading_parts(&line.text, outline) {
               headings.push(Heading {
                   line: index,
                   level,
                   text: text.to_string(),
                   end: lines.len(),
                   parent: None,
               });
           }
       }
       link_outline(&mut headings);
       mark_separators(&mut lines, title, &headings);
       Lexed {
           lines,
           front_matter,
           title,
           headings,
           diagnostics,
       }
   }

   /// #LEXING-NORMALISATION: drop a byte order mark, turn CR LF into LF,
   /// split at LF and strip trailing spaces and tabs from every line.
   fn normalise(text: &str) -> Vec<Line> {
       let text = text.strip_prefix('\u{feff}').unwrap_or(text);
       if text.is_empty() {
           return Vec::new();
       }
       let text = text.replace("\r\n", "\n");
       let body = text.strip_suffix('\n').unwrap_or(&text);
       body.split('\n')
           .enumerate()
           .map(|(index, raw)| Line {
               number: u32::try_from(index + 1).unwrap_or(u32::MAX),
               text: raw.trim_end_matches([' ', '\t']).to_string(),
               masked: false,
               separator: false,
           })
           .collect()
   }

   /// #FRONT-MATTER: line 1 is `---` and a later line is `---`.
   fn front_matter(lines: &mut [Line]) -> Option<FrontMatter> {
       if lines.first()?.text != "---" {
           return None;
       }
       let end = lines.iter().skip(1).position(|line| line.text == "---")? + 1;
       let yaml = lines
           .get(1..end)
           .unwrap_or_default()
           .iter()
           .map(|line| line.text.as_str())
           .collect::<Vec<_>>()
           .join("\n");
       for line in lines.iter_mut().take(end + 1) {
           line.masked = true;
       }
       Some(FrontMatter { end, yaml })
   }

   /// What opens a masked region at a line (#FENCE-MASKING, #HTML-COMMENT-MASKING).
   #[derive(Debug, Clone, Copy, PartialEq, Eq)]
   enum Opening {
       /// A fence of `run` times `mark`.
       Fence { mark: char, run: usize },
       /// An HTML comment.
       Comment,
   }

   /// The region that opens at `text`, if any.
   fn opening(text: &str) -> Option<Opening> {
       let rest = text.trim_start_matches([' ', '\t']);
       if rest.starts_with("<!--") {
           return Some(Opening::Comment);
       }
       let mark = rest.chars().next().filter(|first| *first == '`' || *first == '~')?;
       let run = rest.chars().take_while(|c| *c == mark).count();
       if run < 3 || (mark == '`' && rest.chars().skip(run).any(|c| c == '`')) {
           return None;
       }
       Some(Opening::Fence { mark, run })
   }

   /// Whether `text` closes a fence of `run` times `mark`.
   fn closes_fence(text: &str, mark: char, run: usize) -> bool {
       let rest = text.trim_start_matches([' ', '\t']);
       rest.chars().count() >= run && rest.chars().all(|c| c == mark)
   }

   /// Mask every fence and HTML comment from line index `start` on, in one
   /// pass: inside a fence no comment opens, inside a comment no fence opens.
   fn mask_regions(file: &str, lines: &mut [Line], start: usize, diagnostics: &mut Vec<Diagnostic>) {
       let mut index = start;
       while let Some(line) = lines.get(index) {
           let Some(open) = opening(&line.text) else {
               index += 1;
               continue;
           };
           let close = match open {
               Opening::Fence { mark, run } => (index + 1..lines.len()).find(|&later| {
                   lines
                       .get(later)
                       .is_some_and(|candidate| closes_fence(&candidate.text, mark, run))
               }),
               Opening::Comment => {
                   let after = line
                       .text
                       .trim_start_matches([' ', '\t'])
                       .get(4..)
                       .unwrap_or_default();
                   if after.contains("-->") {
                       Some(index)
                   } else {
                       (index + 1..lines.len()).find(|&later| {
                           lines
                               .get(later)
                               .is_some_and(|candidate| candidate.text.contains("-->"))
                       })
                   }
               }
           };
           let last = close.unwrap_or(lines.len().saturating_sub(1));
           if close.is_none() {
               let opened = line.number;
               let end = lines.get(last).map_or(opened, |final_line| final_line.number);
               diagnostics.push(match open {
                   Opening::Fence { .. } => rules::unclosed_fence(file, opened, end),
                   Opening::Comment => rules::unclosed_comment(file, opened, end),
               });
           }
           for masked in lines.iter_mut().take(last + 1).skip(index) {
               masked.masked = true;
           }
           index = last + 1;
       }
   }

   /// The level and the text of a heading line of `outline` (#OUTLINE-HEADINGS).
   fn heading_parts(text: &str, outline: Outline) -> Option<(usize, &str)> {
       let level = text.chars().take_while(|c| *c == '#').count();
       let levels = match outline {
           Outline::Spec => 2..=3,
           Outline::Plain => 2..=6,
       };
       if !levels.contains(&level) {
           return None;
       }
       let rest = text.get(level..)?.strip_prefix(' ')?;
       (!rest.is_empty()).then_some((level, rest))
   }

   /// Give every heading the end of its section and its parent: a section
   /// ends before the next heading of the same or a lower level.
   fn link_outline(headings: &mut [Heading]) {
       let mut open: Vec<usize> = Vec::new();
       for index in 0..headings.len() {
           let Some(heading) = headings.get(index) else {
               break;
           };
           let (level, line) = (heading.level, heading.line);
           while let Some(&top) = open.last() {
               let Some(enclosing) = headings.get_mut(top) else {
                   break;
               };
               if enclosing.level < level {
                   break;
               }
               enclosing.end = line;
               open.pop();
           }
           if let Some(heading) = headings.get_mut(index) {
               heading.parent = open.last().copied();
           }
           open.push(index);
       }
   }

   /// #SEPARATOR-LINE: `---` outside a masked region whose previous line is
   /// blank, the title line or a heading line, or does not exist.
   fn mark_separators(lines: &mut [Line], title: Option<usize>, headings: &[Heading]) {
       for index in 0..lines.len() {
           let after_structure = match index.checked_sub(1) {
               None => true,
               Some(previous) => {
                   lines.get(previous).is_some_and(Line::is_blank)
                       || title == Some(previous)
                       || headings.iter().any(|heading| heading.line == previous)
               }
           };
           if let Some(line) = lines.get_mut(index) {
               line.separator = !line.masked && line.text == "---" && after_structure;
           }
       }
   }
   ````
4. Create `crates/vibe-dialect/src/speckit/lex_tests.rs` with exactly this text:
   ````rust
   //! Unit tests of the lexer of `speckit/1.4` (PROP-083 section 3).

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-083#LEXING-NORMALISATION");

   use super::lex::{Lexed, Outline, lex};
   use crate::diagnostic::{Diagnostic, Severity};

   fn texts(text: &str) -> Vec<String> {
       lex("specs/f/plan.md", text, Outline::Plain)
           .lines
           .into_iter()
           .map(|line| line.text)
           .collect()
   }

   fn masked(lexed: &Lexed) -> Vec<u32> {
       lexed.lines.iter().filter(|line| line.masked).map(|line| line.number).collect()
   }

   fn separators(lexed: &Lexed) -> Vec<u32> {
       lexed.lines.iter().filter(|line| line.separator).map(|line| line.number).collect()
   }

   /// (line number, level, text, parent, end index) of every heading.
   fn headings(lexed: &Lexed) -> Vec<(u32, usize, &str, Option<usize>, usize)> {
       lexed
           .headings
           .iter()
           .map(|h| (lexed.lines[h.line].number, h.level, h.text.as_str(), h.parent, h.end))
           .collect()
   }

   fn unclosed(message: &str, start: u32, end: u32) -> Diagnostic {
       Diagnostic {
           severity: Severity::Warning,
           code: "unsupported-construct",
           message: message.to_string(),
           file: Some("specs/f/spec.md".to_string()),
           start_line: Some(start),
           end_line: Some(end),
           address: None,
           fix: None,
       }
   }

   #[test]
   fn normalisation_numbers_lines_and_strips_trailing_blanks() {
       let lexed = lex("f.md", "\u{feff}# Title  \r\nA\tB \t\r\n\r\nlast\rline", Outline::Plain);
       let lines: Vec<(u32, &str)> =
           lexed.lines.iter().map(|line| (line.number, line.text.as_str())).collect();
       assert_eq!(lines, vec![(1, "# Title"), (2, "A\tB"), (3, ""), (4, "last\rline")]);
       assert!(texts("").is_empty());
       assert_eq!(texts("\n"), vec![String::new()]);
       assert_eq!(texts("a\n"), vec!["a".to_string()]);
       assert_eq!(texts("a\n\n"), vec!["a".to_string(), String::new()]);
       assert_eq!(texts("  lead\r\r\n"), vec!["  lead\r".to_string()]);
   }

   #[test]
   fn fences_mask_their_lines() {
       let text = "## A\n```text\n## not a heading\n```\n~~~~\n## also not\n~~~\n~~~~~\n## B\n``` x ` y\n## C\n  ```\n## in an indented fence\n  ```\n";
       let lexed = lex("specs/f/spec.md", text, Outline::Spec);
       assert_eq!(masked(&lexed), vec![2, 3, 4, 5, 6, 7, 8, 12, 13, 14]);
       assert_eq!(
           headings(&lexed),
           vec![(1, 2, "A", None, 8), (9, 2, "B", None, 10), (11, 2, "C", None, 14)]
       );
       assert!(lexed.diagnostics.is_empty());
   }

   #[test]
   fn comments_mask_their_lines_in_one_pass_with_fences() {
       let text = "<!-- one line -->\n## A\n  <!--\n## hidden\n```\n-->\n```\n<!--\n```\n## B\ntext <!-- no opening\n## C\n";
       let lexed = lex("specs/f/spec.md", text, Outline::Spec);
       assert_eq!(masked(&lexed), vec![1, 3, 4, 5, 6, 7, 8, 9]);
       let found: Vec<(u32, &str)> = headings(&lexed).into_iter().map(|h| (h.0, h.2)).collect();
       assert_eq!(found, vec![(2, "A"), (10, "B"), (12, "C")]);
       assert!(lexed.diagnostics.is_empty());
   }

   #[test]
   fn unclosed_regions_mask_to_the_end_and_are_reported() {
       let fence = lex("specs/f/spec.md", "## A\n```\n## B\n", Outline::Spec);
       assert_eq!(masked(&fence), vec![2, 3]);
       assert_eq!(headings(&fence), vec![(1, 2, "A", None, 3)]);
       assert_eq!(
           fence.diagnostics,
           vec![unclosed(
               "the fence opened at line 2 is never closed; every later line of the file is its content",
               2,
               3
           )]
       );
       let comment = lex("specs/f/spec.md", "# T\n<!--\n## A\n", Outline::Spec);
       assert_eq!(masked(&comment), vec![2, 3]);
       assert!(comment.headings.is_empty());
       assert_eq!(
           comment.diagnostics,
           vec![unclosed(
               "the comment opened at line 2 is never closed; every later line of the file is its content",
               2,
               3
           )]
       );
   }

   #[test]
   fn front_matter_is_masked_and_kept_as_yaml() {
       let text = "---\ndescription: \"Task list\"\nkind: tasks\n---\n# Tasks\n---\n\n---\n";
       let lexed = lex("specs/f/tasks.md", text, Outline::Plain);
       let front = lexed.front_matter.clone().expect("a front matter");
       assert_eq!(front.end, 3);
       assert_eq!(front.yaml, "description: \"Task list\"\nkind: tasks");
       assert_eq!(masked(&lexed), vec![1, 2, 3, 4]);
       assert_eq!(lexed.title, Some(4));
       assert_eq!(separators(&lexed), vec![6, 8]);
       let without = lex("specs/f/plan.md", "---\ntext\n", Outline::Plain);
       assert_eq!(without.front_matter, None);
       assert!(masked(&without).is_empty());
       assert_eq!(separators(&without), vec![1]);
   }

   #[test]
   fn separator_lines_follow_blank_title_or_heading_lines() {
       let text = "## A\n---\ntext\n---\n\n---\n```\n\n---\n```\n";
       let lexed = lex("specs/f/spec.md", text, Outline::Spec);
       assert_eq!(separators(&lexed), vec![2, 6]);
   }

   #[test]
   fn the_outline_has_two_levels_in_spec_and_five_in_plain_files() {
       let text = "# Title\n## A\n### B\n#### four\n## C\n##### five\n##x\n## \n";
       let spec = lex("specs/f/spec.md", text, Outline::Spec);
       assert_eq!(spec.title, Some(0));
       assert_eq!(
           headings(&spec),
           vec![(2, 2, "A", None, 4), (3, 3, "B", Some(0), 4), (5, 2, "C", None, 8)]
       );
       assert_eq!(spec.body(None), 0..1);
       assert_eq!(spec.body(Some(0)), 2..2);
       assert_eq!(spec.body(Some(1)), 3..4);
       assert_eq!(spec.body(Some(2)), 5..8);
       let plain = lex("specs/f/plan.md", text, Outline::Plain);
       assert_eq!(
           headings(&plain),
           vec![
               (2, 2, "A", None, 4),
               (3, 3, "B", Some(0), 4),
               (4, 4, "four", Some(1), 4),
               (5, 2, "C", None, 8),
               (6, 5, "five", Some(3), 8)
           ]
       );
       assert_eq!(plain.body(Some(1)), 3..3);
       assert_eq!(plain.body(Some(2)), 4..4);
       assert_eq!(plain.body(Some(4)), 6..8);
   }

   #[test]
   fn the_title_line_is_the_first_hash_line_outside_masks() {
       let lexed = lex(
           "specs/f/spec.md",
           "```\n# Not the title\n```\n#  Spaced\n# Later\n",
           Outline::Spec,
       );
       assert_eq!(lexed.title, Some(3));
       assert_eq!(lexed.lines[3].text, "#  Spaced");
       assert_eq!(lex("specs/f/spec.md", "#\n# \n#x\n", Outline::Spec).title, None);
   }
   ````
5. Run the check (8 passed), then `cargo test -p vibe-dialect`, `cargo fmt --all`, `cargo clippy -p vibe-dialect --all-targets -- -D warnings`. A clippy finding inside `lex.rs` (for example `needless_range_loop`) is fixed inside `lex.rs` without changing what the functions return.
6. In `vibevm/vibespecs/common/PROP-083-speckit-dialect.xml` change `<LEXING-NORMALISATION fact="true" status="spec/done">` to `<LEXING-NORMALISATION fact="true" status="impl/done">` (it occurs once). Change no other byte. Commit the Write list together.

**Not in this entry.** The recipe and its registration (POLY-SPECKIT-SPEC-1), body lowering (POLY-SPECKIT-SPEC-2), regular expressions (POLY-SPECKIT-SPEC-5), any code shared with `openspec/lex.rs` or a crate-level `src/lex.rs`.

Entries that write `crates/vibe-dialect/src/lib.rs`, `crates/vibe-dialect/src/speckit/mod.rs`, `crates/vibe-dialect/src/speckit/lex.rs`, `crates/vibe-dialect/src/speckit/rules.rs` or `vibevm/vibespecs/common/PROP-083-speckit-dialect.xml` run one after another.
