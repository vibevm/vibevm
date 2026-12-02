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
pub fn lower_blocks(
    markdown: &str,
    file: &str,
    first_line: u32,
) -> (Vec<BlockNode>, Vec<Diagnostic>) {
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
                    out.push(TopBlock {
                        range: range.clone(),
                        events: Vec::new(),
                    });
                }
                depth += 1;
            }
            Event::End(_) => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(TopBlock {
                range: range.clone(),
                events: Vec::new(),
            }),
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
