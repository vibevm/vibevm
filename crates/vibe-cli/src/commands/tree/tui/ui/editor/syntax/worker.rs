#![deny(unsafe_code)]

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
    last_sampled: Arc<Vec<Option<SyntaxToken>>>,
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
            last_sampled: Arc::default(),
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
            let mut progress = |_: &tree_sitter::ParseState| {
                if stop() {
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
            // Advancing the baseline invalidates previous samples even on capture cancellation.
            let samples = std::mem::take(&mut self.last_sampled);
            if samples.len() == rope.len_lines()
                && let Some(prev) = &old
            {
                let mut changed = 0;
                if prev.changed_ranges(&tree).all(|r| {
                    changed += r.end_point.row - r.start_point.row + 1;
                    changed <= 8
                }) {
                    cache.sampled = samples;
                }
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
            self.cursor
                .set_byte_range(rope.line_to_byte(rows.start)..rope.line_to_byte(rows.end));
            let mut progress = |_: &tree_sitter::QueryCursorState| {
                if cold_stop() {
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
            let mut candidates = vec![Vec::new(); rows.len()];
            let mut count = 0;
            while let Some((m, index)) = captures.next() {
                if cold_stop() {
                    return None;
                }
                let c = m.captures()[*index];
                let node = c.node;
                if node.is_error() || node.is_missing() || node.start_byte() >= node.end_byte() {
                    continue;
                }
                let Some(token) = builtins::token(self.query.capture_names()[c.index as usize])
                else {
                    continue;
                };
                let from = rope.byte_to_char(node.start_byte());
                let to = rope.byte_to_char(node.end_byte());
                let first = rows.start.max(rope.char_to_line(from));
                let last = rows.end.min(rope.char_to_line(to) + 1);
                for row in first..last {
                    let base = rope.line_to_char(row);
                    let range = from.saturating_sub(base)
                        ..to.min(content_end(rope, row)).saturating_sub(base);
                    if !range.is_empty() {
                        count += 1;
                        if count > 100_000 {
                            return None;
                        }
                        candidates[row - rows.start].push(Candidate {
                            range,
                            token,
                            size: to - from,
                            rule: m.pattern_index,
                        });
                    }
                }
            }
            drop(captures);
            if self.cursor.did_exceed_match_limit() || cold_stop() {
                return None;
            }
            for (row, spans) in rows.zip(candidates) {
                cache.lines.insert(row, normalize(spans));
            }
        }
        let reuse = !cache.sampled.is_empty();
        cache.summarize(rope.len_lines());
        if reuse {
            self.last_sampled = cache.sampled.clone();
            return Some(cache);
        }
        // Only the viewport needs full query captures. Elsewhere use the first
        // leaf of each representative line to tint its minimap bucket.
        let lines = rope.len_lines();
        let buckets = lines.min(280);
        let colors = Arc::make_mut(&mut cache.sampled);
        let root = tree.root_node();
        let mut cursor = root.walk();
        let covered = req.visible.start.saturating_sub(8)..req.visible.end.saturating_add(8);
        for i in 0..buckets {
            if stale() {
                return None;
            }
            let start = (i as u64 * lines as u64 / buckets as u64) as usize;
            let end = ((i + 1) as u64 * lines as u64 / buckets as u64) as usize;
            let row = start + (end - start) / 2;
            let token = if cache.lines.contains_key(&row) {
                colors[row]
            } else {
                let byte = rope.line_to_byte(row);
                let limit = rope.line_to_byte(row + 1);
                cursor.reset(root);
                while cursor.goto_first_child_for_byte(byte).is_some() {}
                let node = cursor.node();
                if node.start_byte() >= limit || node.is_error() || node.is_missing() {
                    continue;
                }
                let kind = node.kind();
                Some(if kind.contains("comment") {
                    SyntaxToken::Comment
                } else if kind.contains("string") || kind.contains("char_literal") {
                    SyntaxToken::String
                } else if kind.contains("integer") || kind.contains("float") || kind == "number" {
                    SyntaxToken::Number
                } else if kind.contains("type_identifier") {
                    SyntaxToken::Type
                } else if kind.contains("identifier") {
                    SyntaxToken::Variable
                } else if !node.is_named() && kind.starts_with(char::is_alphabetic) {
                    SyntaxToken::Keyword
                } else {
                    continue;
                })
            };
            // Preserve exact viewport summaries, including uncolored lines.
            colors[start..end.min(covered.start).max(start)].fill(token);
            colors[start.max(covered.end).min(end)..end].fill(token);
        }
        self.last_sampled = cache.sampled.clone();
        Some(cache)
    }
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

fn normalize(spans: Vec<Candidate>) -> Vec<TokenRun> {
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
                SyntaxToken::Constant
                | SyntaxToken::Number
                | SyntaxToken::Function
                | SyntaxToken::Method => 0,
                SyntaxToken::Variable => 2,
                _ => 1,
            };
            active.push(Reverse((s.size, rank, s.rule, i)));
        }
        previous = pos;
    }
    result
}
