specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-090#HEADING-BRACE-BLOCK-GRAMMAR");

use crate::Result;
use crate::md_attrs::{HeadingAttrs, heading_attrs};
use progress_core::doc::{BlockKind, ParsedDoc};
use progress_core::parse::parse_document;
use std::collections::BTreeMap;

pub(super) type Headings = BTreeMap<usize, HeadingAttrs>;

/// The block lexer handles single-line comments. A standalone HTML comment
/// spanning lines can contain ATX headings too; hide it before indexing them.
fn mask_comments(text: &str, doc: &ParsedDoc) -> Option<String> {
    if !text.contains("<!--") {
        return None;
    }
    let mut scan = None;
    let mut blocks = doc.blocks.iter().peekable();
    let mut offset = 0;
    let mut inside = false;
    for (i, line) in text.split_inclusive('\n').enumerate() {
        let start = offset;
        offset += line.len();
        let line = line.trim_end_matches(['\r', '\n']);
        while blocks.peek().is_some_and(|b| b.line_end < i + 1) {
            blocks.next();
        }
        if !inside {
            if blocks.peek().is_some_and(|b| {
                b.line_start <= i + 1 && matches!(b.kind, BlockKind::Code | BlockKind::Comment)
            }) || !line.trim_start().starts_with("<!--")
                || line.contains("-->")
            {
                continue;
            }
            inside = true;
        }
        let end = line.find("-->").map_or(line.len(), |pos| {
            inside = false;
            pos + 3
        });
        scan.get_or_insert_with(|| text.to_owned())
            .replace_range(start..start + end, &" ".repeat(end));
    }
    scan
}

/// With no attributes the initial parse is already final. Otherwise a
/// same-width scan copy lets the ordinary anchor laws see just the ID.
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-090#HEADING-BRACE-BLOCK-GRAMMAR"
)]
pub(super) fn parse(text: &str) -> Result<(ParsedDoc, Headings)> {
    let mut parsed = parse_document("<specdoc>", text);
    let comments = mask_comments(text, &parsed);
    if let Some(scan) = &comments {
        parsed = parse_document("<specdoc>", scan);
    }
    let text = comments.as_deref().unwrap_or(text);
    let mut headings = Headings::new();
    let mut scan = None;
    let mut offset = 0;
    let mut lines = text.split_inclusive('\n').enumerate().map(|(i, line)| {
        let start = offset;
        offset += line.len();
        (i + 1, start, line)
    });
    for block in parsed
        .blocks
        .iter()
        .filter(|b| b.kind == BlockKind::Heading)
    {
        let Some((number, start, line)) = lines.find(|(n, _, _)| *n == block.line_start) else {
            break;
        };
        // Scan only visible heading text, but decode quoted values from the
        // source, not a copy in which inline Markdown has been masked.
        let end = block.scan_text.trim_end().len();
        let Some((range, attrs)) = heading_attrs(&line[..end], number)? else {
            continue;
        };
        if attrs.kind.is_some() || attrs.key.is_some() || !attrs.label.is_empty() {
            let copy = scan.get_or_insert_with(|| text.to_owned());
            let close = start + range.start + 2 + attrs.id.len();
            let end = start + range.end;
            copy.replace_range(close..end, &format!("}}{}", " ".repeat(end - close - 1)));
            headings.insert(number, attrs);
        }
    }
    Ok((
        scan.map_or(parsed, |scan| parse_document("<specdoc>", &scan)),
        headings,
    ))
}
