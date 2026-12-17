#![deny(unsafe_code)]

use super::{LanguageId, builtins};
use crate::commands::tree::tui::theme::SyntaxToken;
use ropey::Rope;
use std::ops::{ControlFlow, Range};
use tree_sitter::{Node, ParseOptions, Parser, QueryCursor, StreamingIterator};

// Only the HTML host can schedule children. Parse whole small islands for
// lexical context, but never scan an arbitrarily large off-screen script.
#[derive(Default)]
pub(super) struct Islands {
    regions: Vec<(&'static str, Range<usize>)>,
    bytes: usize,
}

impl Islands {
    pub(super) fn add(&mut self, node: Node, visible: &Range<usize>) {
        let range = node.byte_range();
        if node.kind() != "raw_text"
            || range.start >= visible.end
            || range.end <= visible.start
            || self.regions.len() >= 32
            || range.len() > 128 * 1024 - self.bytes
        {
            return;
        }
        let id = match node.parent().map(|n| n.kind()) {
            Some("script_element") => "builtin.javascript",
            Some("style_element") => "builtin.css",
            _ => return,
        };
        self.bytes += range.len();
        self.regions.push((id, range));
    }

    pub(super) fn highlight(
        self,
        rope: &Rope,
        visible: Range<usize>,
        stop: &dyn Fn() -> bool,
        mut emit: impl FnMut(Range<usize>, SyntaxToken, usize) -> Option<()>,
    ) -> Option<()> {
        for (id, range) in self.regions {
            if stop() {
                return None;
            }
            let id = LanguageId::new(id.to_owned());
            let Some(lang) = builtins::grammar(&id) else {
                continue;
            };
            let Ok(query) = builtins::query(&id, &lang) else {
                continue;
            };
            let mut parser = Parser::new();
            if parser.set_language(&lang).is_err() {
                continue;
            }
            let base = range.start;
            let source = rope.byte_slice(range).to_string();
            let bytes = source.as_bytes();
            let mut progress = |_: &tree_sitter::ParseState| {
                if stop() {
                    ControlFlow::Break(())
                } else {
                    ControlFlow::Continue(())
                }
            };
            let tree = parser.parse_with_options(
                &mut |offset, _| bytes.get(offset..).unwrap_or_default(),
                None,
                Some(ParseOptions::new().progress_callback(&mut progress)),
            )?;
            let mut cursor = QueryCursor::new();
            cursor.set_match_limit(4096);
            cursor.set_byte_range(
                visible.start.saturating_sub(base)..(visible.end - base).min(bytes.len()),
            );
            let mut captures = cursor.captures(&query, tree.root_node(), bytes);
            while let Some((m, i)) = captures.next() {
                if stop() {
                    return None;
                }
                let c = m.captures()[*i];
                let n = c.node;
                if !n.is_error()
                    && !n.is_missing()
                    && n.start_byte() < n.end_byte()
                    && let Some(token) = builtins::token(query.capture_names()[c.index as usize])
                {
                    emit(
                        base + n.start_byte()..base + n.end_byte(),
                        token,
                        m.pattern_index,
                    )?;
                }
            }
        }
        Some(())
    }
}
