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
    Other,
}

impl Opaque {
    fn message(self) -> &'static str {
        match self {
            Opaque::Html => "an HTML block is kept verbatim as text",
            Opaque::Heading => "a heading inside the body of a unit is kept verbatim as text",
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
    let result = lower_blocks_with_origins(markdown, file, first_line);
    (result.blocks, result.diagnostics)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoweredBlocks {
    pub blocks: Vec<BlockNode>,
    pub fact_origins: Vec<crate::DialectFactOrigin>,
    pub diagnostics: Vec<Diagnostic>,
}

pub fn lower_blocks_with_origins(markdown: &str, file: &str, first_line: u32) -> LoweredBlocks {
    use crate::diagnostic::{DUPLICATE_KEY, INVALID_KEY, UNSUPPORTED_CONSTRUCT};
    use vibe_specdoc::dialect_fragment::{
        FragmentIssueKind, has_vibe_carrier_directive, lower_vibe_carrier,
    };
    let mut blocks = Vec::new();
    let mut diagnostics = Vec::new();
    let mut fact_origins = Vec::new();
    let mut tops = top_blocks(markdown).into_iter().peekable();
    while let Some(top) = tops.next() {
        let source = &markdown[top.range.clone()];
        let mapped = map_block(markdown, &top);
        let carrier = matches!(
            top.events.first(),
            Some((
                Event::Start(Tag::Paragraph | Tag::Table(_) | Tag::List(_) | Tag::BlockQuote(_)),
                _
            ))
        ) || matches!(top.events.first(), Some((Event::Start(Tag::HtmlBlock), _)) if source.trim_start().starts_with("<status "));
        if carrier && has_vibe_carrier_directive(source) {
            let start = line_index(markdown, top.range.start);
            let physical = |local: u32| {
                first_line
                    .saturating_add(start)
                    .saturating_add(local.saturating_sub(1))
            };
            let next = tops.peek().and_then(|next| {
                let (Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info))), _) =
                    next.events.first()?
                else {
                    return None;
                };
                let Block::Fence { lang, text, .. } = fence(info, &next.events) else {
                    return None;
                };
                let (_, range) = verbatim(markdown, &next.range);
                Some((lang, text, (range.start - start + 1, range.end - start + 1)))
            });
            let result = if mapped == Err(Opaque::Other) {
                Err(vec![vibe_specdoc::dialect_fragment::FragmentIssue {
                    kind: FragmentIssueKind::UnsupportedConstruct,
                    local_start_line: 1,
                    local_end_line: u32::try_from(source.lines().count()).unwrap_or(u32::MAX),
                    message: Opaque::Other.message().into(),
                }])
            } else {
                lower_vibe_carrier(
                    source,
                    next.as_ref()
                        .map(|(lang, text, range)| (lang.as_deref(), text.as_str(), *range)),
                )
            };
            match result {
                Ok((rich, consumed, origins)) => {
                    blocks.extend(rich.into_iter().map(BlockNode::plain));
                    if consumed {
                        tops.next();
                    }
                    fact_origins.extend(origins.into_iter().map(|o| crate::DialectFactOrigin {
                        id: o.id,
                        start_line: physical(o.local_start_line),
                        end_line: physical(o.local_end_line),
                    }));
                }
                Err(issues) => {
                    blocks.push(BlockNode::plain(Block::Fence {
                        lang: Some("text".into()),
                        fact: None,
                        text: verbatim(markdown, &top.range).0,
                    }));
                    for issue in issues {
                        let (code, message) = match issue.kind {
                            FragmentIssueKind::InvalidId => (INVALID_KEY, issue.message),
                            FragmentIssueKind::DuplicateId { first_local_line } => (
                                DUPLICATE_KEY,
                                format!(
                                    "{}; first definition at line {}",
                                    issue.message,
                                    physical(first_local_line)
                                ),
                            ),
                            FragmentIssueKind::UnsupportedConstruct => {
                                (UNSUPPORTED_CONSTRUCT, issue.message)
                            }
                        };
                        diagnostics.push(Diagnostic {
                            severity: Severity::Error,
                            code,
                            message,
                            file: Some(file.into()),
                            start_line: Some(physical(issue.local_start_line)),
                            end_line: Some(physical(issue.local_end_line)),
                            address: None,
                            fix: None,
                        });
                    }
                }
            }
            continue;
        }
        match mapped {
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
    LoweredBlocks {
        blocks,
        fact_origins,
        diagnostics,
    }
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
        Some(Event::Start(Tag::List(start))) => list(markdown, top, *start),
        Some(Event::Start(Tag::Table(_))) => table(markdown, top),
        Some(Event::Start(Tag::BlockQuote(_))) => quote(markdown, top),
        _ => Err(Opaque::Other),
    }
}

type Events<'e, 'a> = &'e [(Event<'a>, Range<usize>)];

/// The direct children of a container whose events (its own start and end
/// included) are `events`, each child as the slice of its events.
fn children<'e, 'a>(events: Events<'e, 'a>) -> Vec<Events<'e, 'a>> {
    let inner = events.get(1..events.len().saturating_sub(1)).unwrap_or(&[]);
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

        items.push(Unit {
            fact: None,
            text: lines.join("\n").trim().to_string(),
        });
    }
    Ok(Block::List {
        ordered: start.is_some(),
        items,
    })
}

fn table(markdown: &str, top: &TopBlock<'_>) -> Result<Block, Opaque> {
    let mut rows: Vec<Vec<Unit>> = Vec::new();
    for (event, range) in &top.events {
        match event {
            Event::Start(Tag::TableHead | Tag::TableRow) => rows.push(Vec::new()),
            Event::Start(Tag::TableCell) => {
                let text = markdown[range.clone()].trim();
                if text.contains('|') || text.contains('\n') {
                    return Err(Opaque::Other);
                }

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
    Ok(Block::Quote(Unit {
        fact: None,
        text: lines.join("\n").trim().to_string(),
    }))
}

/// The lines of a source slice, each without its trailing `\r` and its leading whitespace.
fn text_lines(slice: &str) -> Vec<&str> {
    slice
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line).trim_start())
        .collect()
}

fn paragraph(markdown: &str, range: &Range<usize>) -> Result<Block, Opaque> {
    let lines = text_lines(&markdown[range.clone()]);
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
