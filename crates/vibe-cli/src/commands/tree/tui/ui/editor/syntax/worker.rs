#![deny(unsafe_code)]

use super::super::minimap::{SEGMENTS, SOURCE_COLS, SegmentRow};
use super::{builtins, protocol::*};
use crate::commands::tree::tui::theme::SyntaxToken;
use ropey::Rope;
use std::{
    ops::{ControlFlow, Range},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, SyncSender, TrySendError},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use tree_sitter::{
    InputEdit, ParseOptions, Parser, Point, Query, QueryCursor, QueryCursorOptions,
    StreamingIterator, Tree,
};

#[derive(Default)]
struct Shared {
    epoch: AtomicU64,
    parses: AtomicU64,
    reply: Mutex<Option<SyntaxReply>>,
}

pub(super) struct SyntaxWorker {
    shared: Arc<Shared>,
    tx: Option<SyncSender<SyntaxRequest>>,
    pending: Option<SyntaxRequest>,
    thread: Option<JoinHandle<()>>,
}

impl SyntaxWorker {
    pub fn start() -> Option<Self> {
        let (tx, rx) = mpsc::sync_channel::<SyntaxRequest>(1);
        let shared = Arc::new(Shared::default());
        let state = shared.clone();
        let thread = thread::Builder::new()
            .name("editor-syntax".into())
            .spawn(move || {
                let mut engine: Option<Engine> = None;
                while let Ok(req) = rx.recv() {
                    let stale = || state.epoch.load(Ordering::Acquire) != req.epoch;
                    if stale() {
                        continue;
                    }
                    if engine.as_ref().is_none_or(|e| e.key != req.demand.key) {
                        engine = Engine::new(req.demand.key.clone());
                    }
                    let cache = engine.as_mut().and_then(|e| e.run(&req, &state, &stale));
                    if !stale() {
                        *state.reply.lock().unwrap() = Some(SyntaxReply {
                            demand: req.demand,
                            cache,
                        });
                    }
                }
            })
            .ok()?;
        Some(Self {
            shared,
            tx: Some(tx),
            pending: None,
            thread: Some(thread),
        })
    }
    pub fn cancel(&mut self) {
        self.shared.epoch.fetch_add(1, Ordering::AcqRel);
        self.pending = None;
    }
    pub fn submit(&mut self, mut req: SyntaxRequest) {
        req.epoch = self.shared.epoch.load(Ordering::Acquire);
        self.pending = Some(req);
        self.flush();
    }
    fn flush(&mut self) {
        if let Some(req) = self.pending.take() {
            if let Err(TrySendError::Full(req)) = self.tx.as_ref().unwrap().try_send(req) {
                self.pending = Some(req);
            }
        }
    }
    pub fn poll(&mut self) -> Option<SyntaxReply> {
        self.flush();
        self.shared.reply.try_lock().ok()?.take()
    }
    pub fn stopped(&self) -> bool {
        self.thread.as_ref().is_none_or(JoinHandle::is_finished)
    }
    pub fn parses(&self) -> u64 {
        self.shared.parses.load(Ordering::Relaxed)
    }
}
impl Drop for SyntaxWorker {
    fn drop(&mut self) {
        self.cancel();
        self.tx.take();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Engine {
    key: DocKey,
    parser: Parser,
    query: Arc<Query>,
    pure_lf_crlf: bool,
    cursor: QueryCursor,
    baseline: Option<(u64, Tree, Rope)>,
}

impl Engine {
    fn new(key: DocKey) -> Option<Self> {
        let language = builtins::grammar(&key.language)?;
        let mut parser = Parser::new();
        parser.set_language(&language).ok()?;
        let query = builtins::query(&key.language, &language).ok()?;
        let mut cursor = QueryCursor::new();
        cursor.set_match_limit(4096);
        Some(Self {
            key,
            parser,
            query,
            cursor,
            baseline: None,
            pure_lf_crlf: false,
        })
    }

    fn edited_tree(&mut self, req: &SyntaxRequest, stop: &dyn Fn() -> bool) -> Option<Tree> {
        let (version, tree, rope) = self.baseline.as_ref()?;
        let n = usize::try_from(req.demand.version.checked_sub(*version)?).ok()?;
        let edits = req.edits.get(req.edits.len().checked_sub(n)?..)?;
        let mut tree = tree.clone();
        let mut rope = rope.clone();
        for (i, e) in edits.iter().enumerate() {
            if stop() || e.version != version + i as u64 + 1 {
                return None;
            }
            let start_position = point(&rope, e.start_byte, self.pure_lf_crlf);
            let old_end_position = point(&rope, e.old_end_byte, self.pure_lf_crlf);
            rope.remove(e.start_char..e.old_end_char);
            rope.insert(e.start_char, &e.inserted);
            // Include the preceding CR in case the edit removed its LF.
            self.pure_lf_crlf &=
                standard_breaks(&rope, e.start_char.saturating_sub(1)..e.new_end_char);
            tree.edit(&InputEdit {
                start_byte: e.start_byte,
                old_end_byte: e.old_end_byte,
                new_end_byte: e.new_end_byte,
                start_position,
                old_end_position,
                new_end_position: point(&rope, e.new_end_byte, self.pure_lf_crlf),
            });
        }
        Some(tree)
    }

    fn run(
        &mut self,
        req: &SyntaxRequest,
        state: &Shared,
        stale: &dyn Fn() -> bool,
    ) -> Option<SyntaxLineCache> {
        let rope = &req.rope;
        let version = req.demand.version;
        let start = Instant::now();
        let cold_stop = || stale() || start.elapsed() >= Duration::from_secs(2);
        let mut cache = SyntaxLineCache::default();
        if self.baseline.as_ref().is_none_or(|(v, _, _)| *v != version) {
            let old = self.edited_tree(req, &cold_stop);
            let stop =
                || cold_stop() || (old.is_some() && start.elapsed() >= Duration::from_millis(500));
            if stop() {
                return None;
            }
            let mut ticks = 0u8;
            let mut progress = |_: &tree_sitter::ParseState| {
                ticks = ticks.wrapping_add(1);
                if ticks == 0 && stop() {
                    ControlFlow::Break(())
                } else {
                    ControlFlow::Continue(())
                }
            };
            let options = ParseOptions::new().progress_callback(&mut progress);
            state.parses.fetch_add(1, Ordering::Relaxed);
            let parsed = self.parser.parse_with_options(
                &mut |offset, _| {
                    if offset >= rope.len_bytes() {
                        return &[][..];
                    }
                    let (chunk, base, _, _) = rope.chunk_at_byte(offset);
                    &chunk.as_bytes()[offset - base..]
                },
                old.as_ref(),
                Some(options),
            );
            let Some(tree) = parsed else {
                self.parser.reset();
                return None;
            };
            if old.is_none() {
                self.pure_lf_crlf = standard_breaks(rope, 0..rope.len_chars());
            }
            self.baseline = Some((version, tree, rope.clone()));
            if stop() {
                return None;
            }
        }
        let tree = &self.baseline.as_ref()?.1;
        let rows = req.visible.start.saturating_sub(8).min(rope.len_lines())
            ..req.visible.end.saturating_add(8).min(rope.len_lines());
        if !rows.is_empty() {
            let visible = rope.line_to_byte(rows.start)..rope.line_to_byte(rows.end);
            self.cursor.set_byte_range(visible.clone());
            let mut ticks = 0u8;
            let mut progress = |_: &tree_sitter::QueryCursorState| {
                ticks = ticks.wrapping_add(1);
                if ticks == 0 && cold_stop() {
                    ControlFlow::Break(())
                } else {
                    ControlFlow::Continue(())
                }
            };
            let options = QueryCursorOptions::new().progress_callback(&mut progress);
            let mut captures = self.cursor.captures_with_options(
                &self.query,
                tree.root_node(),
                |node: tree_sitter::Node| {
                    rope.byte_slice(node.byte_range())
                        .chunks()
                        .map(str::as_bytes)
                },
                options,
            );
            // Compute scalar bounds once per visible line rather than walking
            // the rope for each capture (and each overlapping query rule).
            let bounds: Vec<_> = rows
                .clone()
                .map(|row| rope.line_to_char(row)..content_end(rope, row))
                .collect();
            let ascii = rope.len_bytes() == rope.len_chars();
            let scalar = |byte| if ascii { byte } else { rope.byte_to_char(byte) };
            let mut candidates = vec![Vec::new(); rows.len()];
            let mut count = 0;
            let mut islands = super::injections::Islands::default();
            let mut emit = |bytes: Range<usize>, token, rule| {
                let from = scalar(bytes.start);
                let to = scalar(bytes.end);
                let first = bounds.partition_point(|r| r.end <= from);
                for (i, bound) in bounds
                    .iter()
                    .enumerate()
                    .skip(first)
                    .take_while(|(_, r)| r.start < to)
                {
                    let range = from.saturating_sub(bound.start)..to.min(bound.end) - bound.start;
                    if !range.is_empty() {
                        count += 1;
                        if count > 100_000 {
                            return None;
                        }
                        candidates[i].push(Candidate {
                            range,
                            token,
                            size: to - from,
                            rule,
                        });
                    }
                }
                Some(())
            };
            let mut seen = 0;
            while let Some((m, index)) = captures.next() {
                if seen % 256 == 0 && cold_stop() {
                    return None;
                }
                seen += 1;
                let c = m.captures()[*index];
                let node = c.node;
                if node.is_error() || node.is_missing() || node.start_byte() >= node.end_byte() {
                    continue;
                }
                let name = self.query.capture_names()[c.index as usize];
                if name == "injection.content" && self.key.language.as_str() == "builtin.html" {
                    islands.add(node, &visible);
                    continue;
                }
                let token = match (self.key.language.as_str(), name) {
                    ("builtin.xml", "property")
                        if node.parent().is_some_and(|p| p.kind() == "Attribute") =>
                    {
                        Some(SyntaxToken::Attribute)
                    }
                    ("builtin.xml", "punctuation.delimiter")
                        if node.parent().is_some_and(|p| p.kind() == "AttValue") =>
                    {
                        Some(SyntaxToken::String)
                    }
                    _ => builtins::token(name),
                };
                let Some(token) = token else {
                    continue;
                };
                // Specific Kotlin roles precede fallbacks. YAML key captures
                // precede the upstream scalar rules on identical ranges.
                let rule = match self.key.language.as_str() {
                    "builtin.kotlin" | "builtin.yaml" => usize::MAX - m.pattern_index,
                    _ => m.pattern_index,
                };
                emit(node.byte_range(), token, rule)?;
            }
            drop(captures);
            if self.cursor.did_exceed_match_limit() || cold_stop() {
                return None;
            }
            islands.highlight(rope, visible, &cold_stop, emit)?;
            for (row, spans) in rows.zip(candidates) {
                cache
                    .lines
                    .insert(row, normalize(spans, self.key.language.as_str()));
            }
        }
        let colors = Arc::make_mut(&mut cache.sampled);
        colors.lines = rope.len_lines();
        for (&line, runs) in &cache.lines {
            let mut segments = Segments::default();
            for run in runs
                .iter()
                .take_while(|r| r.local_chars.start < SOURCE_COLS)
            {
                segments.add(run.local_chars.clone(), run.token);
            }
            colors.exact.insert(line, segments.tokens);
        }
        // Refresh every representative even when an edit leaves the line count
        // unchanged: opening a comment can invalidate the entire suffix.
        let root = tree.root_node();
        let mut cursor = root.walk();
        for row in representatives(colors.lines) {
            if stale() {
                return None;
            }
            colors
                .buckets
                .push(colors.exact.get(&row).copied().unwrap_or_else(|| {
                    cursor.reset(root);
                    sample_line(&mut cursor, rope, row)
                }));
        }
        Some(cache)
    }
}

#[derive(Default)]
struct Segments {
    tokens: SegmentRow,
    weights: [usize; SEGMENTS],
}
impl Segments {
    fn add(&mut self, range: Range<usize>, token: SyntaxToken) {
        let bonus = if matches!(token, SyntaxToken::Variable | SyntaxToken::Punctuation) {
            0
        } else {
            SOURCE_COLS
        };
        let mut start = range.start;
        while start < range.end.min(SOURCE_COLS) {
            let i = start * SEGMENTS / SOURCE_COLS;
            let end = range.end.min(((i + 1) * SOURCE_COLS).div_ceil(SEGMENTS));
            let weight = end - start + bonus;
            if weight > self.weights[i] {
                self.tokens[i] = Some(token);
                self.weights[i] = weight;
            }
            start = end;
        }
    }
}

fn sample_line(cursor: &mut tree_sitter::TreeCursor<'_>, rope: &Rope, row: usize) -> SegmentRow {
    use SyntaxToken::*;
    let base = rope.line_to_byte(row);
    let limit = rope.line_to_byte(row + 1).min(base + SOURCE_COLS * 4);
    let mut segments = Segments::default();
    let line = rope.line(row);
    let ascii = line.len_bytes() == line.len_chars();
    let col = |byte: usize| {
        let local = byte.clamp(base, limit) - base;
        if ascii {
            local
        } else {
            line.byte_to_char(local)
        }
    };
    'walk: while base < limit {
        // Rust comments can have delimiter children but no content child.
        // Descending into a missing closing delimiter would skip every interior row.
        while cursor.node().child_count() != 0
            && !cursor.node().kind().contains("comment")
            && cursor.goto_first_child_for_byte(base).is_some()
        {}
        let node = cursor.node();
        if node.start_byte() >= limit || col(node.start_byte()) >= SOURCE_COLS {
            break;
        }
        let kind = node.kind();
        let token = if kind.contains("comment") || kind == "/*" || kind == "*/" {
            Comment
        } else if kind.contains("string") || kind.contains("char_literal") {
            String
        } else if kind.contains("integer") || kind.contains("float") || kind == "number" {
            Number
        } else if kind.contains("type_identifier") || kind == "primitive_type" {
            Type
        } else if kind.contains("identifier") {
            Variable
        } else if !node.is_named() && kind.starts_with(char::is_alphabetic) {
            Keyword
        } else if matches!(
            kind,
            "=" | "->" | "=>" | "&" | "+" | "-" | "*" | "/" | "!" | ">" | "<" | "&&" | "||"
        ) {
            Operator
        } else {
            Punctuation
        };
        segments.add(col(node.start_byte())..col(node.end_byte()), token);
        if node.end_byte() >= limit {
            break;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                break 'walk;
            }
        }
    }
    segments.tokens
}

fn standard_breaks(rope: &Rope, range: Range<usize>) -> bool {
    let mut chars = rope
        .slice(range.start..)
        .chunks()
        .flat_map(str::chars)
        .peekable();
    for _ in range {
        match chars.next().unwrap() {
            '\r' if chars.peek() != Some(&'\n') => return false,
            '\u{b}' | '\u{c}' | '\u{85}' | '\u{2028}' | '\u{2029}' => return false,
            _ => {}
        }
    }
    true
}

// Tree-sitter counts LF only. Ropey can additionally recognize lone CR and
// Unicode separators, so never use its logical row as a parser point blindly.
fn point(rope: &Rope, byte: usize, pure_lf_crlf: bool) -> Point {
    if pure_lf_crlf {
        let row = rope.byte_to_line(byte);
        return Point::new(row, byte - rope.line_to_byte(row));
    }
    let mut p = Point::new(0, 0);
    for chunk in rope.byte_slice(..byte).chunks() {
        if let Some(i) = chunk.rfind('\n') {
            p.row += chunk.matches('\n').count();
            p.column = chunk.len() - i - 1;
        } else {
            p.column += chunk.len();
        }
    }
    p
}

#[derive(Clone)]
struct Candidate {
    range: Range<usize>,
    token: SyntaxToken,
    size: usize,
    rule: usize,
}

fn normalize(spans: Vec<Candidate>, language: &str) -> Vec<TokenRun> {
    use std::{cmp::Reverse, collections::BinaryHeap};
    let mut events = Vec::with_capacity(spans.len() * 2);
    for (i, s) in spans.iter().enumerate() {
        events.push((s.range.start, Some(i)));
        events.push((s.range.end, None));
    }
    events.sort_unstable();
    let mut active = BinaryHeap::new();
    let mut result: Vec<TokenRun> = vec![];
    let mut previous = 0;
    for (pos, add) in events {
        while let Some(&Reverse((_, _, _, i))) = active.peek() {
            let s: &Candidate = &spans[i];
            if s.range.end <= previous {
                active.pop();
                continue;
            }
            if pos > previous {
                if let Some(last) = result
                    .last_mut()
                    .filter(|r| r.token == s.token && r.local_chars.end == previous)
                {
                    last.local_chars.end = pos;
                } else {
                    result.push(TokenRun {
                        local_chars: previous..pos,
                        token: s.token,
                    });
                }
            }
            break;
        }
        if let Some(i) = add {
            let s = &spans[i];
            let rank = match s.token {
                SyntaxToken::Attribute if language == "builtin.kotlin" => 0,
                SyntaxToken::Type
                | SyntaxToken::Constant
                | SyntaxToken::Number
                | SyntaxToken::Function
                | SyntaxToken::Method => 0,
                SyntaxToken::Variable => 2,
                _ => 1,
            };
            active.push(Reverse((s.size, rank, Reverse(s.rule), i)));
        }
        previous = pos;
    }
    result
}
