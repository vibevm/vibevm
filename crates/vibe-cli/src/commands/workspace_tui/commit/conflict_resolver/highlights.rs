#![deny(unsafe_code)]
use super::{ResolverChunk, ResolverChunkKind};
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
    pub fn new(path: &str, chunks: &[ResolverChunk]) -> Self {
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
            .map(|c| {
                let mut ours = tokenize(&mut parser, &c.ours);
                let mut theirs = tokenize(&mut parser, &c.theirs);
                if c.kind == ResolverChunkKind::Conflict {
                    for (i, (a, b)) in c.ours.iter().zip(&c.theirs).enumerate() {
                        if a != b {
                            [ours[i].words, theirs[i].words] =
                                intraline::changed(a, b, WhitespaceMode::None);
                        }
                    }
                }
                [ours, result(&mut parser, c), theirs]
            })
            .collect();
        Self { parser, chunks }
    }

    pub fn refresh(&mut self, index: usize, chunk: &ResolverChunk) {
        self.chunks[index][1] = result(&mut self.parser, chunk);
    }
}

fn tokenize(parser: &mut SyntaxCache, lines: &[String]) -> Vec<Highlights> {
    lines
        .iter()
        .map(|text| {
            // Move each run list into modal storage before reusing the scratch key.
            parser.runs(false, 0, text);
            Highlights {
                syntax: parser.lines.remove(&(false, 0)).unwrap_or_default(),
                words: vec![],
            }
        })
        .collect()
}

fn result(parser: &mut SyntaxCache, c: &ResolverChunk) -> Vec<Highlights> {
    let mut rows = tokenize(parser, &c.result);
    if c.kind == ResolverChunkKind::Conflict {
        for (i, text) in c.result.iter().enumerate() {
            // Compare an accepted side with its counterpart, not with itself.
            if let Some(other) = [c.ours.get(i), c.theirs.get(i)]
                .into_iter()
                .flatten()
                .find(|line| *line != text)
            {
                let [_, words] = intraline::changed(other, text, WhitespaceMode::None);
                rows[i].words = words;
            }
        }
    }
    rows
}
