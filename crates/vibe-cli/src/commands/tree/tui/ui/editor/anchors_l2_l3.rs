#![deny(unsafe_code)]
//! Snapshot operations: run outside paint and the keystroke path.
use super::super::diff::{
    DEFAULT_DIFF_MAX_BYTES, DEFAULT_DIFF_MAX_LINES, DiffDocument, DiffKind, DiffLimitState,
    WhitespaceMode,
};
use super::anchors::{Bias, Unit};
use ropey::Rope;
use sha2::{Digest, Sha256};
use std::ops::Range;

/// Line hints are zero-based. Columns and lengths use the anchor's unit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AnchorFingerprint {
    pub line_hint: usize,
    pub col_hint: usize,
    pub line_hash: u64,
    pub before_hash: u64,
    pub after_hash: u64,
    pub struct_path: String,
    pub file_sha256: [u8; 32],
    pub git_blob: Option<String>,
    pub snippet: Option<String>,
    pub bias: Bias,
    pub end_bias: Bias,
    pub range_len: usize,
    pub unit: Unit,
}

/// No source text is retained by default. Only pass approved metadata.
#[derive(Default)]
pub(crate) struct FpCtx<'a> {
    pub struct_path: Option<&'a str>,
    pub git_blob: Option<&'a str>,
    pub snippet: Option<&'a str>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ResolvedAnchor {
    Exact(Range<usize>),
    Shifted(Range<usize>),
    Uncertain(Range<usize>),
    Lost { line_hint: usize },
}
use ResolvedAnchor::*;

fn digest(text: &Rope) -> [u8; 32] {
    let mut sha = Sha256::new();
    for chunk in text.chunks() {
        sha.update(chunk.as_bytes());
    }
    sha.finalize().into()
}

// FNV-1a over the line without CRLF/LF. Zero denotes a missing neighbor.
fn hash(text: &Rope, line: usize) -> u64 {
    let Some(slice) = text.get_line(line) else {
        return 0;
    };
    slice
        .bytes()
        .take_while(|&b| b != b'\r' && b != b'\n')
        .fold(0xcbf29ce484222325u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
        })
}
fn offset(text: &Rope, line: usize, unit: Unit) -> usize {
    match unit {
        Unit::Bytes => text.line_to_byte(line),
        Unit::Chars => text.line_to_char(line),
    }
}
fn length(text: &Rope, unit: Unit) -> usize {
    match unit {
        Unit::Bytes => text.len_bytes(),
        Unit::Chars => text.len_chars(),
    }
}
fn boundary(text: &Rope, pos: usize, unit: Unit) -> usize {
    let pos = pos.min(length(text, unit));
    match unit {
        Unit::Bytes => text.char_to_byte(text.byte_to_char(pos)),
        Unit::Chars => pos,
    }
}
pub(crate) fn compute_fingerprint(
    range: Range<usize>,
    unit: Unit,
    bias: (Bias, Bias),
    rope: &Rope,
    ctx: &FpCtx<'_>,
) -> AnchorFingerprint {
    let start = boundary(rope, range.start, unit);
    let line = match unit {
        Unit::Bytes => rope.byte_to_line(start),
        Unit::Chars => rope.char_to_line(start),
    };
    AnchorFingerprint {
        line_hint: line,
        col_hint: start - offset(rope, line, unit),
        line_hash: hash(rope, line),
        before_hash: line.checked_sub(1).map_or(0, |i| hash(rope, i)),
        after_hash: hash(rope, line + 1),
        struct_path: ctx.struct_path.unwrap_or_default().into(),
        file_sha256: digest(rope),
        git_blob: ctx.git_blob.map(str::to_owned),
        snippet: ctx.snippet.map(str::to_owned),
        bias: bias.0,
        end_bias: bias.1,
        range_len: boundary(rope, range.end, unit).saturating_sub(start),
        unit,
    }
}

fn at(fp: &AnchorFingerprint, text: &Rope, line: usize) -> Range<usize> {
    let line = line.min(text.len_lines() - 1);
    let start = offset(text, line, fp.unit)
        .saturating_add(fp.col_hint)
        .min(offset(text, line + 1, fp.unit));
    let start = boundary(text, start, fp.unit);
    start..boundary(text, start.saturating_add(fp.range_len), fp.unit)
}

/// Distance breaks ties for navigation, never for confidence. A changed
/// line bracketed by both original neighbors is only a weak candidate.
fn scan(fp: &AnchorFingerprint, text: &Rope, lines: Range<usize>) -> Option<ResolvedAnchor> {
    let mut best = None;
    let mut score = 0;
    let mut tied = false;
    let mut before = lines.start.checked_sub(1).map_or(0, |i| hash(text, i));
    let mut current = hash(text, lines.start);
    for i in lines {
        let after = hash(text, i + 1);
        let context = usize::from(before != 0 && before == fp.before_hash)
            + usize::from(after != 0 && after == fp.after_hash);
        let rank = if current == fp.line_hash {
            3 + context
        } else if context == 2 {
            1
        } else {
            0
        };
        if rank > score {
            score = rank;
            best = Some(i);
            tied = false;
        } else if rank > 0 && rank == score {
            tied = true;
            if i.abs_diff(fp.line_hint) < best.unwrap().abs_diff(fp.line_hint) {
                best = Some(i);
            }
        }
        before = current;
        current = after;
    }
    let range = at(fp, text, best?);
    Some(if tied || score < 3 || fp.range_len != range.len() {
        Uncertain(range)
    } else {
        Shifted(range)
    })
}
fn fallback(fp: &AnchorFingerprint, text: &Rope) -> ResolvedAnchor {
    scan(fp, text, 0..text.len_lines()).unwrap_or(Lost {
        line_hint: fp.line_hint.min(text.len_lines() - 1),
    })
}
fn bounded(text: &Rope) -> bool {
    text.len_bytes() <= DEFAULT_DIFF_MAX_BYTES
        && text.len_lines()
            - usize::from(text.len_chars() > 0 && text.char(text.len_chars() - 1) == '\n')
            <= DEFAULT_DIFF_MAX_LINES
}

pub(crate) fn remap_l2(fp: &AnchorFingerprint, old: &Rope, new: &Rope) -> ResolvedAnchor {
    if !bounded(old) || !bounded(new) || digest(old) != fp.file_sha256 {
        return fallback(fp, new);
    }
    let DiffLimitState::Ready(diff) = DiffDocument::compare(
        &old.to_string(),
        &new.to_string(),
        WhitespaceMode::None, // exact: ignore no whitespace
        false,
    ) else {
        return fallback(fp, new);
    };
    let Some((idx, pair)) = diff
        .pairs
        .iter()
        .enumerate()
        .find(|(_, p)| p.old_idx == Some(fp.line_hint))
    else {
        return fallback(fp, new);
    };
    if pair.kind == DiffKind::Context
        && let Some(line) = pair.new_idx
        && hash(new, line) == fp.line_hash
    {
        let range = at(fp, new, line);
        let previous = at(fp, old, fp.line_hint);
        let chars = |text: &Rope, pos| match fp.unit {
            Unit::Chars => pos,
            Unit::Bytes => text.byte_to_char(pos),
        };
        // Do not claim a precise match if a multiline selection changed inside.
        if old.slice(chars(old, previous.start)..chars(old, previous.end))
            == new.slice(chars(new, range.start)..chars(new, range.end))
        {
            return Shifted(range);
        }
        return Uncertain(range);
    }
    if let Some(block) = diff.changes.iter().find(|b| b.pairs.contains(&idx)) {
        let start = block.start_new.saturating_sub(1);
        let lines = start..(start + block.new_count).min(new.len_lines());
        if let Some(Shifted(range)) = scan(fp, new, lines) {
            return Shifted(range);
        }
    }
    fallback(fp, new)
}

/// Look up local history by digest first, then Git by blob if available.
pub(crate) type OldText<'a> = dyn Fn(&[u8; 32], Option<&str>) -> Option<Rope> + 'a;
pub(crate) type Structure<'a> = dyn Fn(&str, Unit) -> Option<Range<usize>> + 'a;
pub(crate) fn resolve_l3(
    fp: &AnchorFingerprint,
    current: &Rope,
    old: Option<&OldText<'_>>,
    structure: Option<&Structure<'_>>,
) -> ResolvedAnchor {
    if digest(current) == fp.file_sha256 {
        return Exact(at(fp, current, fp.line_hint));
    }
    if bounded(current)
        && let Some(previous) = old.and_then(|get| get(&fp.file_sha256, fp.git_blob.as_deref()))
        && bounded(&previous)
        && digest(&previous) == fp.file_sha256
    {
        return remap_l2(fp, &previous, current);
    }
    if !fp.struct_path.is_empty()
        && let Some(range) = structure.and_then(|get| get(&fp.struct_path, fp.unit))
        && range.start <= range.end
        && boundary(current, range.start, fp.unit) == range.start
        && boundary(current, range.end, fp.unit) == range.end
    {
        return Shifted(range);
    }
    fallback(fp, current)
}

/// The adapter owns the durable record, document key and error types. No
/// session-local AnchorId needs to cross the persistence boundary.
pub(crate) trait MarkStore {
    type Record;
    type DocKey;
    type Id;
    type Error;
    fn put(&self, record: Self::Record) -> Result<(), Self::Error>;
    fn list(&self, doc: &Self::DocKey) -> Result<Vec<Self::Record>, Self::Error>;
    fn remove(&self, id: &Self::Id) -> Result<(), Self::Error>;
}
