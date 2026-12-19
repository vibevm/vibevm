#![deny(unsafe_code)]
use super::ResolverChunk;
use crate::commands::tree::tui::{
    theme::SyntaxToken,
    ui::diff::{DiffDocument, SourceLine, WhitespaceMode, intraline, syntax::SyntaxCache},
};
use std::{ops::Range, path::Path};

#[derive(Default)]
pub(super) struct Highlights {
    pub syntax: Vec<(Range<usize>, SyntaxToken)>,
    pub words: Vec<Range<usize>>,
}

pub(super) struct Cache {
    parser: SyntaxCache,
    pub chunks: Vec<[Vec<Highlights>; 3]>,
}

impl Cache {
    pub fn new(path: &str, chunks: &[ResolverChunk], bases: &[Vec<String>]) -> Self {
        // SyntaxCache detects the language from the path and first source line only.
        let first = chunks
            .iter()
            .find_map(|c| c.ours.first().or(c.theirs.first()));
        let seed = DiffDocument {
            rev: 0,
            whitespace: WhitespaceMode::None,
            old: vec![],
            new: first
                .map(|text| SourceLine {
                    number: 1,
                    text: text.clone(),
                })
                .into_iter()
                .collect(),
            pairs: vec![],
            changes: vec![],
        };
        let mut parser = SyntaxCache::new(Path::new(path), &seed);
        let chunks = chunks
            .iter()
            .zip(bases)
            .map(|(c, base)| {
                [&c.ours, &c.result, &c.theirs].map(|lines| tokenize(&mut parser, lines, base))
            })
            .collect();
        Self { parser, chunks }
    }

    pub fn refresh(&mut self, index: usize, chunk: &ResolverChunk, base: &[String]) {
        self.chunks[index][1] = tokenize(&mut self.parser, &chunk.result, base);
    }
}

fn tokenize(parser: &mut SyntaxCache, lines: &[String], base: &[String]) -> Vec<Highlights> {
    lines
        .iter()
        .enumerate()
        .map(|(i, text)| {
            // Move each run list into modal storage before reusing the scratch key.
            parser.runs(false, 0, text);
            Highlights {
                syntax: parser.lines.remove(&(false, 0)).unwrap_or_default(),
                words: match base.get(i) {
                    Some(old) if old != text => {
                        let [_, words] = intraline::changed(old, text, WhitespaceMode::None);
                        words
                    }
                    _ => vec![],
                },
            }
        })
        .collect()
}
