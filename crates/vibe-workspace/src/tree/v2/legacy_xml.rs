specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#TREE-RENAMED-ANCHORS");

use super::RenamedAnchor;
use anyhow::{Result, ensure};
use quick_xml::{
    Reader, XmlVersion,
    events::{BytesStart, Event},
};

// Only the spec root and sections may contain sections. A status inside a
// table, fact or other body element cannot rename the enclosing section.
enum Frame {
    Spec,
    Section(Option<String>),
    Other,
}

fn element(
    tag: &BytesStart<'_>,
    parent: Option<&Frame>,
    prefix: &str,
    rows: &mut Vec<RenamedAnchor>,
) -> Result<Frame> {
    let name = tag.name();
    let name = std::str::from_utf8(name.as_ref())?;
    let Some(parent) = parent else {
        return Ok(if name == "spec" {
            Frame::Spec
        } else {
            Frame::Other
        });
    };
    if matches!(parent, Frame::Other) {
        return Ok(Frame::Other);
    }
    let mut id = None;
    let mut title = false;
    let mut void = false;
    let mut heir = None;
    for attr in tag.attributes() {
        let attr = attr?;
        let value = attr.normalized_value(XmlVersion::Implicit1_0)?;
        match attr.key.as_ref() {
            b"fact" if value == "true" => return Ok(Frame::Other),
            b"id" => id = Some(value.into_owned()),
            b"title" => title = true,
            b"ref" => heir = Some(value.into_owned()),
            b"state" if name == "status" => void = value == "void",
            b"status" if name != "status" => {
                void = matches!(value.as_ref(), "spec/void" | "impl/void")
            }
            _ => (),
        }
    }
    let frame = match name {
        "status" => Frame::Other,
        "section" => Frame::Section(id),
        _ if title => Frame::Section(Some(name.to_string())),
        _ => Frame::Other,
    };
    let owner = if name == "status" { parent } else { &frame };
    if let Frame::Section(Some(id)) = owner
        && void
        && let Some(heir) = heir
    {
        rows.push(RenamedAnchor {
            old_uri: format!("{prefix}{id}"),
            heir_uri: heir
                .strip_prefix('#')
                .map(|frag| format!("{prefix}{frag}"))
                .unwrap_or(heir),
            document: prefix.trim_end_matches('#').to_owned(),
        });
    }
    Ok(frame)
}

pub(super) fn renames(text: &str, prefix: &str) -> Result<Vec<RenamedAnchor>> {
    // The existing XML 1.0 token validator checks names, attributes, entities
    // and character data that Reader alone does not reject. Its stream format
    // allows multiple roots, so enforce single-document framing here.
    let xml = vibe_spec::minify_emitted_xml(text.strip_prefix('\u{feff}').unwrap_or(text))?;
    let mut reader = Reader::from_str(&xml);
    reader.config_mut().check_end_names = true;
    let mut stack = Vec::new();
    let mut rows = Vec::new();
    let mut saw_root = false;
    loop {
        let offset = reader.buffer_position();
        let event = reader.read_event()?;
        let empty = matches!(event, Event::Empty(_));
        match event {
            Event::Start(tag) | Event::Empty(tag) => {
                if stack.is_empty() {
                    ensure!(!saw_root, "multiple XML roots");
                    saw_root = true;
                }
                let frame = element(&tag, stack.last(), prefix, &mut rows)?;
                if !empty {
                    stack.push(frame);
                }
            }
            Event::End(_) => ensure!(stack.pop().is_some(), "unexpected closing tag"),
            Event::Decl(_) => ensure!(offset == 0, "misplaced XML declaration"),
            Event::Eof => {
                ensure!(saw_root && stack.is_empty(), "incomplete XML document");
                return Ok(rows);
            }
            _ => (),
        }
    }
}
