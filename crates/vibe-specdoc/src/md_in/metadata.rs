specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-090#HEADING-BRACE-BLOCK-GRAMMAR");

use crate::Result;
use crate::doc::{Relation, StatusEl};
use crate::md_attrs::{HeadingAttrs, heading_attrs, parse_status_line, relation_line};
use progress_core::doc::{BlockKind, ParsedDoc};
use progress_core::parse::parse_document;
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Metadata {
    pub headings: BTreeMap<usize, HeadingAttrs>,
    // Original heading line; zero denotes the document (with or without title).
    pub statuses: BTreeMap<usize, StatusEl>,
    pub relations: BTreeMap<usize, Vec<Relation>>,
    pub literals: std::collections::BTreeSet<usize>,
}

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

/// Index metadata by its heading and mask it without shifting source offsets.
/// The final block parse sees ordinary anchors and no standalone metadata.
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-090#HEADING-BRACE-BLOCK-GRAMMAR"
)]
pub(super) fn parse(text: &str) -> Result<(ParsedDoc, Metadata)> {
    let mut parsed = parse_document("<specdoc>", text);
    let comments = mask_comments(text, &parsed);
    if let Some(scan) = &comments {
        parsed = parse_document("<specdoc>", scan);
    }
    let text = comments.as_deref().unwrap_or(text);
    let mut metadata = Metadata::default();
    let mut scan = None;
    let mut offset = 0;
    let mut blocks = parsed.blocks.iter().peekable();
    let mut units = parsed.units.iter().enumerate();
    let (mut owner, mut id, mut body, mut seen) = (0, None, false, false);
    for (i, raw) in text.split_inclusive('\n').enumerate() {
        let number = i + 1;
        let start = offset;
        offset += raw.len();
        let line = raw.trim_end_matches(['\n', '\r']);
        while blocks.peek().is_some_and(|b| b.line_end < number) {
            blocks.next();
        }
        let Some(block) = blocks.peek().filter(|b| b.line_start <= number) else {
            continue;
        };
        match block.kind {
            BlockKind::Heading => {
                let Some((idx, u)) = units.next() else {
                    continue;
                };
                let title = idx == 0 && u.level == 1;
                if !title {
                    owner = number;
                    body = false;
                    seen = false;
                }
                id.clone_from(&u.anchor);
                let end = block.scan_text.trim_end().len();
                if let Some((range, attrs)) = heading_attrs(&line[..end], number)? {
                    id = Some(attrs.id.clone());
                    if attrs.kind.is_some() || attrs.key.is_some() || !attrs.label.is_empty() {
                        let copy = scan.get_or_insert_with(|| text.to_owned());
                        let close = start + range.start + 2 + attrs.id.len();
                        let end = start + range.end;
                        copy.replace_range(
                            close..end,
                            &format!("}}{}", " ".repeat(end - close - 1)),
                        );
                        metadata.headings.insert(number, attrs);
                    }
                }
            }
            BlockKind::Comment => (),
            BlockKind::Code => body = true,
            BlockKind::Text | BlockKind::MarkerOnly => {
                if crate::md_attrs::literal_prefix(line) {
                    let marker = start + line.len() - line.trim_start_matches('\\').len();
                    scan.get_or_insert_with(|| text.to_owned())
                        .replace_range(marker..marker + 1, "x");
                    metadata.literals.insert(number);
                    body = true;
                    continue;
                }
                if let Some(rel) = relation_line(line, number)? {
                    let Some(id) = id.as_deref().filter(|_| owner != 0) else {
                        return Err(crate::Error::at(
                            number,
                            "a relation requires a section with an id",
                        ));
                    };
                    if body {
                        return Err(crate::Error::at(
                            number,
                            format!(
                                "a `@relates:` line of `{id}` must come before the blocks and child sections of its section"
                            ),
                        ));
                    }
                    metadata.relations.entry(owner).or_default().push(rel);
                    scan.get_or_insert_with(|| text.to_owned())
                        .replace_range(start..start + line.len(), &" ".repeat(line.len()));
                    continue;
                }
                let id = id.as_deref().unwrap_or("root");
                let status = parse_status_line(line, number)?;
                // A late bare marker may have no Marker in the initial parse:
                // it is still a status line for placement and duplicate errors.
                let bare = line.trim();
                let legacy = block.kind == BlockKind::MarkerOnly
                    && progress_core::element::lex_shorthand(bare, 0)
                        .is_some_and(|s| s.len == bare.len());
                if status.is_none() && !legacy {
                    body |= !line.trim().is_empty();
                    continue;
                }
                if seen {
                    return Err(crate::Error::at(
                        number,
                        format!("the unit `{id}` has more than one status line"),
                    ));
                }
                if metadata.relations.contains_key(&owner) {
                    return Err(crate::Error::at(
                        number,
                        format!("the status line of `{id}` must come before its relations"),
                    ));
                }
                if body {
                    return Err(crate::Error::at(
                        number,
                        format!(
                            "the status line of `{id}` must come before the blocks and child sections of its section"
                        ),
                    ));
                }
                seen = true;
                if let Some(st) = status {
                    metadata.statuses.insert(owner, st);
                    scan.get_or_insert_with(|| text.to_owned())
                        .replace_range(start..start + line.len(), &" ".repeat(line.len()));
                }
            }
        }
    }
    Ok((
        scan.map_or(parsed, |scan| parse_document("<specdoc>", &scan)),
        metadata,
    ))
}
