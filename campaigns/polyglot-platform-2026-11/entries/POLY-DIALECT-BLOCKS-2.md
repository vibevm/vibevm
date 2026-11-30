# POLY-DIALECT-BLOCKS-2

Planned at commit `3bf4a7285`. Line numbers below are hints from that commit; find each place by the quoted text or the item name.

**Outcome.** `lower_blocks` maps a list whose every item holds exactly one paragraph (an ordered one starting at 1) to `Block::List`, a table to `Block::Table` (header row first, cell text trimmed), and a block quote holding exactly one paragraph to `Block::Quote`; a list, table or quote that breaks these rules, has a cell holding `|`, or has a text that begins with `@fact:`, `@fact/`, `@status:`, `@requires:` or `##` and a letter becomes a verbatim `text` fence with its `opaque-block` diagnostic.

**Write.** `crates/vibe-dialect/src/blocks.rs`, `crates/vibe-dialect/tests/blocks_containers.rs` (new), `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml`

**Check.** `bash tools/cargo-test-ran.sh -p vibe-dialect --test blocks_containers`

**Depends on.** POLY-DIALECT-BLOCKS-1

**Read first.**
- `crates/vibe-dialect/src/blocks.rs` (POLY-DIALECT-BLOCKS-1): `TopBlock`, `Opaque`, `map_block`, `text_lines`, `mints_fact`, `paragraph`, `verbatim`.
- `crates/vibe-dialect/tests/blocks_lowering.rs`: the test helpers to copy (`paragraph`, `fence`, `opaque`, `blocks_of`).
- `crates/vibe-specdoc/src/doc.rs`: `Block::List { ordered, items }`, `Block::Table { rows }`, `Block::Quote(Unit)`.
- `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml`: BLOCK-MAPPING, OPAQUE-BLOCKS, FACT-TOKENS-NEVER-MINTED.
- pulldown-cmark 0.13.6 (workspace pin) event shape, as this entry relies on it: a list is `Start(Tag::List(Option<u64>))` (`Some(n)` ordered with first number n) holding `Start(Tag::Item)` children; a tight item holds inline events directly, a loose item holds `Start(Tag::Paragraph)`; a table is `Start(Tag::Table(_))`, then `Start(Tag::TableHead)` holding `Start(Tag::TableCell)` directly, then one `Start(Tag::TableRow)` per body row holding cells; a cell's range lies between its pipes; a block quote is `Start(Tag::BlockQuote(_))`.

**Spec.** `spec://org.vibevm.core/vibevm/common/PROP-081#BLOCK-MAPPING`, `spec://org.vibevm.core/vibevm/common/PROP-081#OPAQUE-BLOCKS`, and the `lower_blocks` half of `#FACT-TOKENS-NEVER-MINTED` (its clause that a recipe writes no fact element or status binds the editions). Status: BLOCK-MAPPING and OPAQUE-BLOCKS become impl/done in this entry (step 4).

**Decisions already made.**
- The check before and after the work: no test target `blocks_containers` exists today, so cargo fails and the wrapper exits non-zero. After the work four tests run and pass.
- Precedence: the structural rule is checked first (a container that breaks it gets the message for every other case); only a container that maps is then checked for fact tokens (and gets the fact message). A paragraph keeps the rule of POLY-DIALECT-BLOCKS-1.
- `map_block` gains three arms, placed before `_ => Err(Opaque::Other)`:
  ```rust
          Some(Event::Start(Tag::List(start))) => list(markdown, top, *start),
          Some(Event::Start(Tag::Table(_))) => table(markdown, top),
          Some(Event::Start(Tag::BlockQuote(_))) => quote(markdown, top),
  ```
- New private functions in `blocks.rs`, exactly:
  ```rust
  type Events<'e, 'a> = &'e [(Event<'a>, Range<usize>)];

  /// The direct children of a container whose events (its own start and end
  /// included) are `events`, each child as the slice of its events.
  fn children<'e, 'a>(events: Events<'e, 'a>) -> Vec<Events<'e, 'a>> {
      let inner = events
          .get(1..events.len().saturating_sub(1))
          .unwrap_or(&[]);
      let mut out = Vec::new();
      let mut depth = 0usize;
      let mut begin = 0usize;
      for (at, (event, _)) in inner.iter().enumerate() {
          match event {
              Event::Start(_) => {
                  if depth == 0 {
                      begin = at;
                  }
                  depth += 1;
              }
              Event::End(_) => {
                  depth = depth.saturating_sub(1);
                  if depth == 0 {
                      out.push(&inner[begin..=at]);
                  }
              }
              _ if depth == 0 => out.push(&inner[at..=at]),
              _ => {}
          }
      }
      out
  }

  /// Whether a child is a block (anything but inline content).
  fn is_block(child: Events<'_, '_>) -> bool {
      match child.first() {
          Some((Event::Start(tag), _)) => !matches!(
              tag,
              Tag::Emphasis
                  | Tag::Strong
                  | Tag::Strikethrough
                  | Tag::Superscript
                  | Tag::Subscript
                  | Tag::Link { .. }
                  | Tag::Image { .. }
          ),
          Some((Event::Rule | Event::Html(_) | Event::DisplayMath(_), _)) => true,
          _ => false,
      }
  }

  /// The source range of a container's content, between its own start and end events.
  fn content_range(container: Events<'_, '_>) -> Option<Range<usize>> {
      let first = container.get(1)?;
      let last = container.get(container.len().checked_sub(2)?)?;
      Some(first.1.start..last.1.end.max(first.1.start))
  }

  fn list(markdown: &str, top: &TopBlock<'_>, start: Option<u64>) -> Result<Block, Opaque> {
      if start.is_some_and(|first| first != 1) {
          return Err(Opaque::Other);
      }
      let mut items = Vec::new();
      let mut tokens = false;
      for item in children(&top.events) {
          let parts = children(item);
          let paragraphs = parts
              .iter()
              .filter(|part| matches!(part.first(), Some((Event::Start(Tag::Paragraph), _))))
              .count();
          let blocks = parts.iter().filter(|part| is_block(part)).count();
          let inline = parts.len() - blocks;
          let one_paragraph =
              (paragraphs == 1 && blocks == 1 && inline == 0) || (blocks == 0 && inline > 0);
          let Some(range) = content_range(item).filter(|_| one_paragraph) else {
              return Err(Opaque::Other);
          };
          let lines = text_lines(&markdown[range]);
          tokens |= lines.iter().any(|line| mints_fact(line));
          items.push(Unit {
              fact: None,
              text: lines.join("\n").trim().to_string(),
          });
      }
      if tokens {
          return Err(Opaque::FactToken);
      }
      Ok(Block::List {
          ordered: start.is_some(),
          items,
      })
  }

  fn table(markdown: &str, top: &TopBlock<'_>) -> Result<Block, Opaque> {
      let mut rows: Vec<Vec<Unit>> = Vec::new();
      let mut tokens = false;
      for (event, range) in &top.events {
          match event {
              Event::Start(Tag::TableHead | Tag::TableRow) => rows.push(Vec::new()),
              Event::Start(Tag::TableCell) => {
                  let text = markdown[range.clone()].trim();
                  if text.contains('|') || text.contains('\n') {
                      return Err(Opaque::Other);
                  }
                  tokens |= mints_fact(text);
                  let Some(row) = rows.last_mut() else {
                      return Err(Opaque::Other);
                  };
                  row.push(Unit {
                      fact: None,
                      text: text.to_string(),
                  });
              }
              _ => {}
          }
      }
      if tokens {
          return Err(Opaque::FactToken);
      }
      Ok(Block::Table { rows })
  }

  fn quote(markdown: &str, top: &TopBlock<'_>) -> Result<Block, Opaque> {
      let parts = children(&top.events);
      let [paragraph] = parts.as_slice() else {
          return Err(Opaque::Other);
      };
      if !matches!(paragraph.first(), Some((Event::Start(Tag::Paragraph), _))) {
          return Err(Opaque::Other);
      }
      let Some(range) = paragraph.first().map(|(_, range)| range.clone()) else {
          return Err(Opaque::Other);
      };
      let lines: Vec<&str> = text_lines(&markdown[range])
          .into_iter()
          .map(|line| line.strip_prefix('>').unwrap_or(line).trim_start())
          .collect();
      if lines.iter().any(|line| mints_fact(line)) {
          return Err(Opaque::FactToken);
      }
      Ok(Block::Quote(Unit {
          fact: None,
          text: lines.join("\n").trim().to_string(),
      }))
  }
  ```
  In `quote`, the range of the paragraph's own start event covers the whole paragraph; its first line begins after the first `>` marker and every later line carries its own marker (or none, as a lazy continuation), so each line drops one leading `>` after its leading whitespace.
- Gates: gated crate (no `unwrap`/`expect`; `unwrap_or` and the slice indexing on computed bounds are allowed), no I/O; `blocks.rs` grows from about 190 to about 400 lines (budget 600). Run `cargo test -p vibe-dialect` (both block test files and the doctests), `cargo fmt --all`, `cargo clippy -p vibe-dialect --all-targets -- -D warnings`. `specmap.json` is regenerated by the lead.

**Tests and steps.**
1. Add the three arms and the functions to `blocks.rs`.
2. Create `crates/vibe-dialect/tests/blocks_containers.rs` exactly:
   ```rust
   //! Lists, tables and block quotes of a unit body (PROP-081 #BLOCK-MAPPING, #OPAQUE-BLOCKS).

   specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-081#BLOCK-MAPPING");

   use vibe_dialect::blocks::lower_blocks;
   use vibe_dialect::{Diagnostic, Severity};
   use vibe_specdoc::doc::{Block, BlockNode, Section, SpecDoc, Unit};

   const FILE: &str = "specs/session/spec.md";
   const OTHER: &str = "a block that the lowered model cannot hold is kept verbatim as text";
   const FACT: &str = "a block that begins like a Vibe fact is kept verbatim as text, so that no reader mints a fact from it";

   fn unit(text: &str) -> Unit {
       Unit {
           fact: None,
           text: text.to_string(),
       }
   }

   fn fence(text: &str) -> Block {
       Block::Fence {
           lang: Some("text".to_string()),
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
       nodes.iter().map(|node| node.block.clone()).collect()
   }

   const CONTAINERS: &str = "- **WHEN** a request arrives\n- **THEN** the session\n  stays open\n\n1. first\n2. second\n\n| Name | Value |\n| ---- | ----- |\n| a    | `x`   |\n\n> Quoted line\n> continues here.\n";

   #[test]
   fn lists_tables_and_quotes_map_to_pivot_blocks() {
       let (nodes, diagnostics) = lower_blocks(CONTAINERS, FILE, 1);
       assert_eq!(
           blocks_of(&nodes),
           vec![
               Block::List {
                   ordered: false,
                   items: vec![
                       unit("**WHEN** a request arrives"),
                       unit("**THEN** the session\nstays open"),
                   ],
               },
               Block::List {
                   ordered: true,
                   items: vec![unit("first"), unit("second")],
               },
               Block::Table {
                   rows: vec![
                       vec![unit("Name"), unit("Value")],
                       vec![unit("a"), unit("`x`")],
                   ],
               },
               Block::Quote(unit("Quoted line\ncontinues here.")),
           ]
       );
       assert!(diagnostics.is_empty(), "{diagnostics:?}");
   }

   #[test]
   fn containers_the_model_cannot_hold_are_opaque() {
       let (nodes, diagnostics) = lower_blocks(
           "3. starts at three\n4. four\n\n- outer\n  - nested\n\n> # Heading in a quote\n\n| A |\n| - |\n| x \\| y |\n",
           FILE,
           1,
       );
       assert_eq!(
           blocks_of(&nodes),
           vec![
               fence("3. starts at three\n4. four"),
               fence("- outer\n  - nested"),
               fence("> # Heading in a quote"),
               fence("| A |\n| - |\n| x \\| y |"),
           ]
       );
       assert_eq!(
           diagnostics,
           vec![
               opaque(OTHER, 1, 2),
               opaque(OTHER, 4, 5),
               opaque(OTHER, 7, 7),
               opaque(OTHER, 9, 11),
           ]
       );
   }

   #[test]
   fn containers_with_fact_tokens_are_opaque() {
       let (nodes, diagnostics) = lower_blocks(
           "- plain item\n- @status:impl/done claimed\n\n| Cell |\n| ---- |\n| ##Anchor |\n\n> quoted\n> @requires: x\n",
           FILE,
           1,
       );
       assert_eq!(
           blocks_of(&nodes),
           vec![
               fence("- plain item\n- @status:impl/done claimed"),
               fence("| Cell |\n| ---- |\n| ##Anchor |"),
               fence("> quoted\n> @requires: x"),
           ]
       );
       assert_eq!(
           diagnostics,
           vec![opaque(FACT, 1, 2), opaque(FACT, 4, 6), opaque(FACT, 8, 9)]
       );
   }

   #[test]
   fn mapped_containers_survive_the_xml_round_trip() {
       let doc = SpecDoc {
           sections: vec![Section {
               id: Some("Unit".to_string()),
               title: "Unit".to_string(),
               blocks: lower_blocks(CONTAINERS, FILE, 1).0,
               ..Default::default()
           }],
           ..Default::default()
       };
       let xml = vibe_specdoc::to_xml(&doc);
       assert_eq!(vibe_specdoc::from_xml(&xml).unwrap(), doc);
   }
   ```
3. Run the check (4 passed), then `cargo test -p vibe-dialect`, `cargo fmt --all`, `cargo clippy -p vibe-dialect --all-targets -- -D warnings`.
4. In `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml` change `status="spec/done"` to `status="impl/done"` in `<BLOCK-MAPPING fact="true" status="spec/done">` and `<OPAQUE-BLOCKS fact="true" status="spec/done">` (each once). Change no other byte. Commit the Write list together.

**Not in this entry.** Nested lists as pivot lists, task-list syntax, GFM alerts, footnotes or any further pulldown-cmark option; rendering or rewriting inline Markdown; the status of FACT-TOKENS-NEVER-MINTED (its recipe clause binds the editions).

Entries that write `crates/vibe-dialect/src/blocks.rs` or `vibevm/vibespecs/common/PROP-081-dialects-and-lowering.xml` run one after another.
