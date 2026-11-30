# POLY-DIALECT-BLOCKS-1

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `vibe_dialect::blocks::lower_blocks(markdown, file, first_line)` turns the CommonMark body of a unit into pivot blocks: each paragraph becomes `Block::Paragraph` with its source lines left-trimmed and joined, each fenced code block becomes `Block::Fence` with its trimmed info string and its content, and every HTML block, heading, indented code block, thematic break and paragraph that begins like a Vibe fact becomes a `Block::Fence` with `lang = "text"` holding its source lines verbatim, with one `opaque-block` Info diagnostic naming the file, the lines and the exact message.

**Write.** `crates/vibe-dialect/src/blocks.rs` (new), `crates/vibe-dialect/src/lib.rs`, `crates/vibe-dialect/tests/blocks_lowering.rs` (new), `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml`, `vibevm/vibespecs/common/PROP-045-xml-spec-sources.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-dialect --test blocks_lowering`

**Depends on.** POLY-DIALECT-CRATE-1

**Read first.**
- `crates/vibe-dialect/src/lib.rs`, `crates/vibe-dialect/src/diagnostic.rs` (`Diagnostic`, `Severity`, `OPAQUE_BLOCK`).
- `crates/vibe-specdoc/src/doc.rs`: `Block` (variants `Paragraph(Unit)`, `List { ordered, items }`, `Table { rows }`, `Fence { lang, fact, text }`, `Quote(Unit)`), `BlockNode::plain`, `Unit { fact, text }`, `Section` and `SpecDoc` (both derive `Default`).
- `crates/vibe-specdoc/src/commonmark/parse.rs`: how this workspace already drives `Parser::new_ext(source, Options::ENABLE_TABLES).into_offset_iter()`.
- `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml`: section `<block-content>` (BLOCK-LOWERING, BLOCK-MAPPING, OPAQUE-BLOCKS, FACT-TOKENS-NEVER-MINTED) and AMEND-PROP-045-ORDINARY-COMMONMARK-LAW.
- `vibevm/vibespecs/common/PROP-045-xml-spec-sources.xml`: the fact ORDINARY-COMMONMARK-LAW (it ends with `durable names and byte witnesses remain host responsibilities.</ORDINARY-COMMONMARK-LAW>`).

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-081#BLOCK-LOWERING`, `spec://org.vibevm.core/vibevm/common/PROP-081#AMEND-PROP-045-ORDINARY-COMMONMARK-LAW`, and in part `#BLOCK-MAPPING`, `#OPAQUE-BLOCKS` and `#FACT-TOKENS-NEVER-MINTED` (lists, tables and block quotes come in POLY-DIALECT-BLOCKS-2). Status: BLOCK-LOWERING and AMEND-PROP-045-ORDINARY-COMMONMARK-LAW become impl/done in this entry (step 5).

**Decisions already made.**
- The check before and after the work: no test target `blocks_lowering` exists today, so cargo fails and the wrapper exits non-zero. After the work four tests run and pass.
- In this entry a list, a table and a block quote are still carried as opaque blocks with the message for every other case; POLY-DIALECT-BLOCKS-2 maps them. No test of this entry asserts how they are carried.
- Line handling: a `\r` directly before a `\n` belongs to the line break and is removed from every produced text; the line of a byte offset `o` is `first_line` plus the number of `\n` in `markdown[..o]`.
- `crates/vibe-dialect/src/blocks.rs`, exactly:
  ````rust
  //! Lowering the CommonMark body of a unit to pivot blocks (PROP-081 §5). One
  //! function for every edition; inline text stays literal Markdown.

  specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#BLOCK-LOWERING");

  use std::ops::Range;

  use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag};
  use specmark::spec;
  use vibe_specdoc::doc::{Block, BlockNode, Unit};

  use crate::diagnostic::{Diagnostic, OPAQUE_BLOCK, Severity};

  /// One top-level block of the body: its source range and its events, the
  /// outer start and end included.
  struct TopBlock<'a> {
      range: Range<usize>,
      events: Vec<(Event<'a>, Range<usize>)>,
  }

  /// Why a block is carried verbatim; each reason has one message.
  #[derive(Debug, Clone, Copy, PartialEq, Eq)]
  enum Opaque {
      Html,
      Heading,
      FactToken,
      Other,
  }

  impl Opaque {
      fn message(self) -> &'static str {
          match self {
              Opaque::Html => "an HTML block is kept verbatim as text",
              Opaque::Heading => "a heading inside the body of a unit is kept verbatim as text",
              Opaque::FactToken => {
                  "a block that begins like a Vibe fact is kept verbatim as text, so that no reader mints a fact from it"
              }
              Opaque::Other => "a block that the lowered model cannot hold is kept verbatim as text",
          }
      }
  }

  /// Lower the CommonMark `markdown`, the body of a unit that begins on line
  /// `first_line` of `file`, to pivot blocks and `opaque-block` diagnostics.
  /// Parses with `Options::ENABLE_TABLES` only, renders no HTML, never panics,
  /// and every returned block has `when: None`.
  ///
  /// ```
  /// use vibe_dialect::blocks::lower_blocks;
  /// use vibe_specdoc::doc::Block;
  /// let (blocks, diagnostics) = lower_blocks("The system SHALL log in.\n", "specs/a/spec.md", 4);
  /// assert!(matches!(&blocks[0].block, Block::Paragraph(unit) if unit.text == "The system SHALL log in."));
  /// assert!(diagnostics.is_empty());
  /// ```
  #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-081#BLOCK-LOWERING")]
  pub fn lower_blocks(markdown: &str, file: &str, first_line: u32) -> (Vec<BlockNode>, Vec<Diagnostic>) {
      let mut blocks = Vec::new();
      let mut diagnostics = Vec::new();
      for top in top_blocks(markdown) {
          match map_block(markdown, &top) {
              Ok(block) => blocks.push(BlockNode::plain(block)),
              Err(reason) => {
                  let (text, lines) = verbatim(markdown, &top.range);
                  blocks.push(BlockNode::plain(Block::Fence {
                      lang: Some("text".to_string()),
                      fact: None,
                      text,
                  }));
                  diagnostics.push(Diagnostic {
                      severity: Severity::Info,
                      code: OPAQUE_BLOCK,
                      message: reason.message().to_string(),
                      file: Some(file.to_string()),
                      start_line: Some(first_line.saturating_add(lines.start)),
                      end_line: Some(first_line.saturating_add(lines.end)),
                      address: None,
                      fix: None,
                  });
              }
          }
      }
      (blocks, diagnostics)
  }

  /// Split the body into its top-level blocks.
  fn top_blocks(markdown: &str) -> Vec<TopBlock<'_>> {
      let mut out: Vec<TopBlock<'_>> = Vec::new();
      let mut depth = 0usize;
      for (event, range) in Parser::new_ext(markdown, Options::ENABLE_TABLES).into_offset_iter() {
          match &event {
              Event::Start(_) => {
                  if depth == 0 {
                      out.push(TopBlock { range: range.clone(), events: Vec::new() });
                  }
                  depth += 1;
              }
              Event::End(_) => depth = depth.saturating_sub(1),
              _ if depth == 0 => out.push(TopBlock { range: range.clone(), events: Vec::new() }),
              _ => {}
          }
          if let Some(last) = out.last_mut() {
              last.events.push((event, range));
          }
      }
      out
  }

  /// Map one top-level block, or name why it is carried verbatim.
  fn map_block(markdown: &str, top: &TopBlock<'_>) -> Result<Block, Opaque> {
      match top.events.first().map(|(event, _)| event) {
          Some(Event::Start(Tag::Paragraph)) => paragraph(markdown, &top.range),
          Some(Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info)))) => {
              Ok(fence(info.as_ref(), &top.events))
          }
          Some(Event::Start(Tag::HtmlBlock)) => Err(Opaque::Html),
          Some(Event::Start(Tag::Heading { .. })) => Err(Opaque::Heading),
          _ => Err(Opaque::Other),
      }
  }

  /// The lines of a source slice, each without its trailing `\r` and its leading whitespace.
  fn text_lines(slice: &str) -> Vec<&str> {
      slice
          .split('\n')
          .map(|line| line.strip_suffix('\r').unwrap_or(line).trim_start())
          .collect()
  }

  /// FACT-TOKENS-NEVER-MINTED: a text that begins like Vibe fact syntax.
  fn mints_fact(text: &str) -> bool {
      let text = text.trim_start();
      ["@fact:", "@fact/", "@status:", "@requires:"]
          .iter()
          .any(|token| text.starts_with(token))
          || text
              .strip_prefix("##")
              .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_alphabetic()))
  }

  fn paragraph(markdown: &str, range: &Range<usize>) -> Result<Block, Opaque> {
      let lines = text_lines(&markdown[range.clone()]);
      if lines.iter().any(|line| mints_fact(line)) {
          return Err(Opaque::FactToken);
      }
      Ok(Block::Paragraph(Unit {
          fact: None,
          text: lines.join("\n").trim().to_string(),
      }))
  }

  fn fence(info: &str, events: &[(Event<'_>, Range<usize>)]) -> Block {
      let mut text: String = events
          .iter()
          .filter_map(|(event, _)| match event {
              Event::Text(text) => Some(text.as_ref()),
              _ => None,
          })
          .collect::<String>()
          .replace("\r\n", "\n");
      if text.ends_with('\n') {
          text.pop();
      }
      let lang = info.trim();
      Block::Fence {
          lang: (!lang.is_empty()).then(|| lang.to_string()),
          fact: None,
          text,
      }
  }

  /// The source lines a block covers, from the start of its first line to the
  /// end of its last line, verbatim, and their 0-based line indexes.
  fn verbatim(markdown: &str, range: &Range<usize>) -> (String, Range<u32>) {
      let start = markdown[..range.start].rfind('\n').map_or(0, |at| at + 1);
      let mut end = range.end.max(start);
      while end > start && matches!(markdown.as_bytes()[end - 1], b'\n' | b'\r') {
          end -= 1;
      }
      end += markdown[end..].find('\n').unwrap_or(markdown.len() - end);
      let text = markdown[start..end]
          .split('\n')
          .map(|line| line.strip_suffix('\r').unwrap_or(line))
          .collect::<Vec<_>>()
          .join("\n");
      (text, line_index(markdown, start)..line_index(markdown, end))
  }

  fn line_index(markdown: &str, offset: usize) -> u32 {
      u32::try_from(markdown[..offset].matches('\n').count()).unwrap_or(u32::MAX)
  }
  ````
- `src/lib.rs` gains `pub mod blocks;` after `pub mod diagnostic;` (no root re-export: the PROP calls it as `vibe_dialect::blocks::lower_blocks`).
- Gates: gated crate; no `unwrap`/`expect` in production code (`unwrap_or` and slice indexing within the computed bounds are allowed); `lower_blocks` carries a doctest and an edge; the file starts with `specmark::scope!`; no I/O. File budget: `blocks.rs` ends near 190 lines here and near 400 after POLY-DIALECT-BLOCKS-2. Run `cargo test -p vibe-dialect`, `cargo fmt --all`, `cargo clippy -p vibe-dialect --all-targets -- -D warnings`. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Create `src/blocks.rs` as given and add `pub mod blocks;` to `src/lib.rs`.
2. Create `crates/vibe-dialect/tests/blocks_lowering.rs` exactly:
   ```rust
   //! Paragraphs, fences and opaque blocks of a unit body (PROP-081 §5).

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#BLOCK-LOWERING");

   use vibe_dialect::blocks::lower_blocks;
   use vibe_dialect::{Diagnostic, Severity};
   use vibe_specdoc::doc::{Block, BlockNode, Section, SpecDoc, Unit};

   const FILE: &str = "specs/session/spec.md";

   fn paragraph(text: &str) -> Block {
       Block::Paragraph(Unit {
           fact: None,
           text: text.to_string(),
       })
   }

   fn fence(lang: &str, text: &str) -> Block {
       Block::Fence {
           lang: Some(lang.to_string()),
           fact: None,
           text: text.to_string(),
       }
   }

   fn opaque(message: &str, start: u32, end: u32) -> Diagnostic {
       Diagnostic {
           severity: Severity::Info,
           code: "opaque-block",
           message: message.to_string(),
           file: Some(FILE.to_string()),
           start_line: Some(start),
           end_line: Some(end),
           address: None,
           fix: None,
       }
   }

   fn blocks_of(nodes: &[BlockNode]) -> Vec<Block> {
       assert!(nodes.iter().all(|node| node.when.is_none()));
       nodes.iter().map(|node| node.block.clone()).collect()
   }

   const PLAIN: &str = "The system SHALL end a session\n  after 15 minutes without activity.\n\n```toml \nkey = \"value\"\n```\n\nSecond paragraph with *emphasis* and `code`.\n";

   const OTHERS: &str = "Intro.\n\n<div>\nraw\n</div>\n\n### Notes\n\n    indented code\n\n---\n";

   #[test]
   fn paragraphs_and_fences_map_to_pivot_blocks() {
       let (nodes, diagnostics) = lower_blocks(PLAIN, FILE, 1);
       assert_eq!(
           blocks_of(&nodes),
           vec![
               paragraph("The system SHALL end a session\nafter 15 minutes without activity."),
               fence("toml", "key = \"value\""),
               paragraph("Second paragraph with *emphasis* and `code`."),
           ]
       );
       assert!(diagnostics.is_empty());
   }

   #[test]
   fn other_blocks_are_carried_verbatim_with_a_diagnostic() {
       let (nodes, diagnostics) = lower_blocks(OTHERS, FILE, 10);
       assert_eq!(
           blocks_of(&nodes),
           vec![
               paragraph("Intro."),
               fence("text", "<div>\nraw\n</div>"),
               fence("text", "### Notes"),
               fence("text", "    indented code"),
               fence("text", "---"),
           ]
       );
       assert_eq!(
           diagnostics,
           vec![
               opaque("an HTML block is kept verbatim as text", 12, 14),
               opaque("a heading inside the body of a unit is kept verbatim as text", 16, 16),
               opaque("a block that the lowered model cannot hold is kept verbatim as text", 18, 18),
               opaque("a block that the lowered model cannot hold is kept verbatim as text", 20, 20),
           ]
       );
   }

   #[test]
   fn a_paragraph_that_begins_like_a_fact_is_opaque() {
       let fact = "a block that begins like a Vibe fact is kept verbatim as text, so that no reader mints a fact from it";
       let (nodes, diagnostics) = lower_blocks(
           "@fact:X claims something.\n\nPlain.\n\nText\n##Anchor line\n\n  @status:spec/done here\n",
           FILE,
           1,
       );
       assert_eq!(
           blocks_of(&nodes),
           vec![
               fence("text", "@fact:X claims something."),
               paragraph("Plain."),
               fence("text", "Text\n##Anchor line"),
               fence("text", "  @status:spec/done here"),
           ]
       );
       assert_eq!(
           diagnostics,
           vec![opaque(fact, 1, 1), opaque(fact, 5, 6), opaque(fact, 8, 8)]
       );
   }

   #[test]
   fn lowered_blocks_survive_the_xml_round_trip() {
       let mut blocks = lower_blocks(PLAIN, FILE, 1).0;
       blocks.extend(lower_blocks(OTHERS, FILE, 10).0);
       let doc = SpecDoc {
           sections: vec![Section {
               id: Some("Unit".to_string()),
               title: "Unit".to_string(),
               blocks,
               ..Default::default()
           }],
           ..Default::default()
       };
       let xml = vibe_specdoc::to_xml(&doc);
       assert_eq!(vibe_specdoc::from_xml(&xml).unwrap(), doc);
   }
   ```
3. Run the check (4 passed), then `cargo test -p vibe-dialect`, `cargo fmt --all`, `cargo clippy -p vibe-dialect --all-targets -- -D warnings`.
4. In `vibevm/vibespecs/common/PROP-045-xml-spec-sources.xml` replace `durable names and byte witnesses remain host responsibilities.</ORDINARY-COMMONMARK-LAW>` (once) with:
   ```
   durable names and byte witnesses remain host responsibilities. This law is unchanged for every Markdown file, and the file keeps this reader when it has it; a file in the area of a declared dialect directory is in addition read by the recipe of its edition, which may produce units, and its block content is lowered by `vibe_dialect::blocks::lower_blocks` with the same pulldown-cmark pin and with tables enabled (PROP-081#BLOCK-LOWERING).</ORDINARY-COMMONMARK-LAW>
   ```
5. In `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml` change `status="spec/done"` to `status="impl/done"` in `<BLOCK-LOWERING fact="true" status="spec/done">` and `<AMEND-PROP-045-ORDINARY-COMMONMARK-LAW fact="true" status="spec/done">` (each once). Change no other byte. Commit the Write list together.

**Not in this entry.** Mapping lists, tables and block quotes and their fact-token rule (POLY-DIALECT-BLOCKS-2); any edition's lexer or heading grammar; rendering HTML; changing `vibe-specdoc`.

Entries that write `crates/vibe-dialect/src/lib.rs`, `crates/vibe-dialect/src/blocks.rs`, `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml` or `vibevm/vibespecs/common/PROP-045-xml-spec-sources.xml` run one after another.
