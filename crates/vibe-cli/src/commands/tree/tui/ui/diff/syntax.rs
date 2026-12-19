#![deny(unsafe_code)]
//! Synchronous viewport cache. Each instance belongs to one immutable document;
//! changing the path/language drops the entire cache, including both sides.
use super::super::editor::syntax::LanguageRegistry;
use super::{DiffDocument, SyntaxToken};
use std::{collections::HashMap, ops::Range, path::Path};
use tree_sitter::Parser;

pub(super) type Runs = Vec<(Range<usize>, SyntaxToken)>;
#[derive(Default)]
pub(crate) struct SyntaxCache {
    parser: Option<Parser>,
    pub lines: HashMap<(bool, usize), Runs>,
}
impl SyntaxCache {
    pub fn new(path: &Path, doc: &DiffDocument) -> Self {
        let registry = LanguageRegistry::builtin_core();
        let first = doc.new.first().or(doc.old.first()).map_or("", |s| &s.text);
        let parser = registry
            .detect(Some(path), first)
            .and_then(|id| registry.builtin_grammar(&id))
            .and_then(|lang| {
                let mut p = Parser::new();
                p.set_language(&lang).ok()?;
                Some(p)
            });
        Self {
            parser,
            lines: HashMap::new(),
        }
    }
    pub fn runs(&mut self, old: bool, index: usize, text: &str) -> &[(Range<usize>, SyntaxToken)] {
        let Some(parser) = &mut self.parser else {
            return &[];
        };
        if self.lines.len() >= 1024 {
            self.lines.clear();
        }
        self.lines.entry((old, index)).or_insert_with(|| {
            let mut out = Runs::new();
            // Never feed an entire minified blob to the parser in a frame.
            let input = &text[..text.floor_char_boundary(8192.min(text.len()))];
            let Some(tree) = parser.parse(input, None) else {
                return out;
            };
            let mut cursor = tree.walk();
            'walk: loop {
                let node = cursor.node();
                let k = node.kind();
                let token = if k.contains("comment") {
                    Some(SyntaxToken::Comment)
                } else if k.contains("string") || k == "char_literal" {
                    Some(SyntaxToken::String)
                } else if k.contains("integer") || k.contains("float") || k == "number" {
                    Some(SyntaxToken::Number)
                } else if k == "type_identifier" || k == "primitive_type" {
                    Some(SyntaxToken::Type)
                } else if k == "identifier"
                    && node.parent().is_some_and(|p| {
                        p.child_by_field_name("name") == Some(node) && p.kind().contains("function")
                    })
                {
                    Some(SyntaxToken::Function)
                } else if !node.is_named() && k.starts_with(char::is_alphabetic) {
                    Some(SyntaxToken::Keyword)
                } else {
                    None
                };
                if let Some(t) = token {
                    let span = node.byte_range();
                    if let Some((last, token)) = out.last_mut()
                        && *token == t
                        && last.end == span.start
                    {
                        last.end = span.end;
                    } else {
                        out.push((span, t));
                    }
                } else if cursor.goto_first_child() {
                    continue;
                }
                while !cursor.goto_next_sibling() {
                    if !cursor.goto_parent() {
                        break 'walk;
                    }
                }
            }
            out
        })
    }
}
