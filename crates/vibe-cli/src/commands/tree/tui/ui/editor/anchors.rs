#![deny(unsafe_code)]

use super::{TextDocument, document::SpliceRecord};
use std::{collections::HashMap, ops::Range};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Bias {
    Left,
    Right,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unit {
    Bytes,
    Chars,
}

/// Coordinates in the caller's unit; `to` is in the resulting document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MoveHint {
    pub from: Range<usize>,
    pub to: usize,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Edit<'a> {
    pub rec: &'a SpliceRecord,
    pub undo_of: Option<u64>,
    pub moved: Option<&'a MoveHint>,
}
impl<'a> Edit<'a> {
    pub(crate) fn new(rec: &'a SpliceRecord) -> Self {
        Self {
            rec,
            undo_of: None,
            moved: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Shifted {
    Live(Range<usize>),
    Deleted { at: usize, version: u64 },
}

/// A point uses its first bias: attachment to the deleted side detaches it.
/// A surviving range excludes replacement text at a clipped edge.
pub(crate) fn shift(r: Range<usize>, unit: Unit, bias: (Bias, Bias), e: &Edit<'_>) -> Shifted {
    use Bias::{Left, Right};
    use Shifted::{Deleted, Live};
    if let Some(h) = e.moved
        && h.from.start <= r.start
        && r.end <= h.from.end
    {
        let translate = |p| h.to + (p - h.from.start);
        return Live(translate(r.start)..translate(r.end));
    }
    let rec = e.rec;
    let (a, b, c) = match unit {
        Unit::Bytes => (rec.start_byte, rec.old_end_byte, rec.new_end_byte),
        Unit::Chars => (rec.start_char, rec.old_end_char, rec.new_end_char),
    };
    let deleted = Deleted {
        at: a,
        version: rec.version,
    };
    let after = |p| c + (p - b);
    if a == b {
        let map = |p, side| {
            if p < a || (p == a && side == Left) {
                p
            } else {
                after(p)
            }
        };
        let start = map(r.start, bias.0);
        return Live(
            start..if r.is_empty() {
                start
            } else {
                map(r.end, bias.1)
            },
        );
    }
    if r.is_empty() {
        let p = r.start;
        if p < a || (p == a && bias.0 == Left) {
            return Live(r);
        }
        if p > b || (p == b && bias.0 == Right) {
            return Live(after(p)..after(p));
        }
        return deleted;
    }
    if r.end <= a {
        return Live(r);
    }
    if r.start >= b {
        return Live(after(r.start)..after(r.end));
    }
    let start = if r.start < a { r.start } else { c };
    let end = if r.end > b { after(r.end) } else { a };
    if start < end {
        Live(start..end)
    } else {
        deleted
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct AnchorId(u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AnchorState {
    Live,
    Deleted { at: usize, version: u64 },
    NeedsRemap,
}

#[derive(Debug)]
pub(crate) struct AnchorEntry {
    pub range: Range<usize>,
    pub unit: Unit,
    pub bias: (Bias, Bias),
    pub state: AnchorState,
    deleted_snapshot: Option<(Range<usize>, u64)>,
}

/// One registry per document lifetime. On a gap the last known ranges stay
/// in the old snapshot's coordinates until the caller supplies L2 results.
#[derive(Default)]
pub(crate) struct AnchorRegistry {
    entries: HashMap<AnchorId, AnchorEntry>,
    next: u64,
    version: u64,
}
pub(crate) type AnchorSet = AnchorRegistry;

impl AnchorRegistry {
    pub fn new(version: u64) -> Self {
        Self {
            version,
            ..Self::default()
        }
    }
    pub fn insert(&mut self, range: Range<usize>, unit: Unit, bias: (Bias, Bias)) -> AnchorId {
        let id = AnchorId(self.next);
        self.next += 1;
        self.entries.insert(
            id,
            AnchorEntry {
                range,
                unit,
                bias,
                state: AnchorState::Live,
                deleted_snapshot: None,
            },
        );
        id
    }
    pub fn get(&self, id: AnchorId) -> Option<&AnchorEntry> {
        self.entries.get(&id)
    }
    pub fn retain(&mut self, mut keep: impl FnMut(AnchorId) -> bool) {
        self.entries.retain(|id, _| keep(*id));
    }
    pub fn reset_document(&mut self, version: u64) {
        self.entries.clear();
        self.version = version;
    }
    pub fn remove(&mut self, id: AnchorId) {
        self.entries.remove(&id);
    }
    pub fn rebind(&mut self, id: AnchorId, range: Range<usize>) {
        if let Some(entry) = self.entries.get_mut(&id) {
            entry.range = range;
            entry.state = AnchorState::Live;
            entry.deleted_snapshot = None;
        }
    }
    fn gap(&mut self, version: u64) {
        self.version = version;
        for entry in self.entries.values_mut() {
            entry.state = AnchorState::NeedsRemap;
            entry.deleted_snapshot = None;
        }
    }
    pub fn sync(&mut self, doc: &TextDocument) -> bool {
        let Some(edits) = doc.edits_since(self.version) else {
            self.gap(doc.version());
            return false;
        };
        for edit in edits {
            self.apply_edit(&edit);
        }
        true
    }
    /// A move hint in a mixed registry is byte-based. Char anchors consume
    /// the ordinary splice; a producer can instead shift them with char hints.
    pub fn apply_edit(&mut self, edit: &Edit<'_>) {
        if edit.rec.version != self.version + 1 {
            self.gap(edit.rec.version);
            return;
        }
        self.version = edit.rec.version;
        for entry in self.entries.values_mut() {
            if let Some((range, version)) = &entry.deleted_snapshot {
                if edit.undo_of == Some(*version) {
                    entry.range = range.clone();
                    entry.state = AnchorState::Live;
                    entry.deleted_snapshot = None;
                }
                continue;
            }
            if entry.state != AnchorState::Live {
                continue;
            }
            let mut edit = *edit;
            if entry.unit == Unit::Chars {
                edit.moved = None;
            }
            match shift(entry.range.clone(), entry.unit, entry.bias, &edit) {
                Shifted::Live(range) => entry.range = range,
                Shifted::Deleted { at, version } => {
                    entry.deleted_snapshot = Some((entry.range.clone(), version));
                    entry.range = at..at;
                    entry.state = AnchorState::Deleted { at, version };
                }
            }
        }
    }
}
