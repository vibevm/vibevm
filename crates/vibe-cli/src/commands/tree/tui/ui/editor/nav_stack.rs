#![deny(unsafe_code)]
//! Bounded jump history, excluding the current location.

use super::{
    EditorPosition,
    anchors::{AnchorId, AnchorRegistry, AnchorState, Unit},
    anchors_l2_l3::{AnchorFingerprint, ResolvedAnchor, resolve_l3},
};
use ropey::Rope;
use std::{collections::VecDeque, path::PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NavLocation {
    pub(crate) path: PathBuf,
    pub(crate) position: EditorPosition,
}

#[derive(Clone, Debug)]
pub(crate) struct NavigationStack {
    capacity: usize,
    back: VecDeque<AnchoredNavLocation>,
    forward: Vec<AnchoredNavLocation>,
}

impl Default for NavigationStack {
    fn default() -> Self {
        Self::new(64)
    }
}

impl NavigationStack {
    pub(crate) fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            back: VecDeque::new(),
            forward: Vec::new(),
        }
    }

    pub(crate) fn push(&mut self, loc: NavLocation) {
        self.push_anchored(loc, None, None);
    }

    pub(crate) fn remove_path(&mut self, path: &std::path::Path) {
        self.back.retain(|loc| loc.location.path != path);
        self.forward.retain(|loc| loc.location.path != path);
    }
    pub(crate) fn peek(&self, back: bool) -> Option<NavLocation> {
        (if back {
            self.back.back()
        } else {
            self.forward.last()
        })
        .map(|e| e.location.clone())
    }
    pub(crate) fn retain_live(&self, registry: &mut AnchorRegistry) {
        registry.retain(|id| {
            self.back
                .iter()
                .chain(&self.forward)
                .any(|e| e.anchor_id == Some(id))
        });
    }
    pub(crate) fn pop_back_raw(&mut self) -> Option<NavLocation> {
        self.back.pop_back().map(|e| e.location)
    }
    pub(crate) fn pop_forward_raw(&mut self) -> Option<NavLocation> {
        self.forward.pop().map(|e| e.location)
    }
    pub(crate) fn push_back_raw(&mut self, loc: NavLocation) {
        self.back.push_back(loc.into());
    }
    pub(crate) fn push_forward_raw(&mut self, loc: NavLocation) {
        self.forward.push(loc.into());
    }

    pub(crate) fn back(&mut self, current: NavLocation) -> Option<NavLocation> {
        let target = self.pop_back_raw()?;
        self.push_forward_raw(current);
        Some(target)
    }

    pub(crate) fn forward(&mut self, current: NavLocation) -> Option<NavLocation> {
        let target = self.pop_forward_raw()?;
        self.push_back_raw(current);
        Some(target)
    }

    pub(crate) fn can_back(&self) -> bool {
        !self.back.is_empty()
    }
    pub(crate) fn can_forward(&self) -> bool {
        !self.forward.is_empty()
    }
    pub(crate) fn len(&self) -> usize {
        self.back.len() + self.forward.len()
    }
    pub(crate) fn clear(&mut self) {
        self.back.clear();
        self.forward.clear();
    }
}

#[derive(Clone, Debug)]
pub(crate) struct AnchoredNavLocation {
    pub location: NavLocation,
    pub anchor_id: Option<AnchorId>,
    pub fingerprint: Option<AnchorFingerprint>,
}
impl From<NavLocation> for AnchoredNavLocation {
    fn from(location: NavLocation) -> Self {
        Self {
            location,
            anchor_id: None,
            fingerprint: None,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NavResolution {
    Exact,
    Shifted,
    Approximate,
    Lost,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ResolvedNav {
    pub location: NavLocation,
    pub resolution: NavResolution,
}
impl AnchoredNavLocation {
    /// Call with the registry belonging to the target path, never the source tab.
    pub fn resolve(self, rope: &Rope, registry: Option<&AnchorRegistry>) -> ResolvedNav {
        let mut location = self.location;
        let pos = &mut location.position;
        let live = self
            .anchor_id
            .and_then(|id| registry?.get(id))
            .filter(|e| e.state == AnchorState::Live);
        let (offset, unit, mut resolution) = if let Some(entry) = live {
            (entry.range.start, entry.unit, NavResolution::Exact)
        } else if let Some(fp) = self.fingerprint {
            let (offset, status) = match resolve_l3(&fp, rope, None, None) {
                ResolvedAnchor::Exact(r) => (r.start, NavResolution::Exact),
                ResolvedAnchor::Shifted(r) => (r.start, NavResolution::Shifted),
                ResolvedAnchor::Uncertain(r) => (r.start, NavResolution::Approximate),
                ResolvedAnchor::Lost { .. } => {
                    return ResolvedNav {
                        location,
                        resolution: NavResolution::Lost,
                    };
                }
            };
            (offset, fp.unit, status)
        } else {
            return ResolvedNav {
                location,
                resolution: NavResolution::Lost,
            };
        };
        let point = match unit {
            Unit::Bytes if offset <= rope.len_bytes() => rope.byte_to_char(offset),
            Unit::Chars if offset <= rope.len_chars() => offset,
            _ => {
                return ResolvedNav {
                    location,
                    resolution: NavResolution::Lost,
                };
            }
        };
        let line = rope.char_to_line(point);
        let col = point - rope.line_to_char(line);
        if resolution == NavResolution::Exact && (line, col) != (pos.line, pos.col) {
            resolution = NavResolution::Shifted;
        }
        pos.scroll_top = line.saturating_sub(pos.line.saturating_sub(pos.scroll_top));
        pos.line = line;
        pos.col = col;
        ResolvedNav {
            location,
            resolution,
        }
    }
}
impl NavigationStack {
    pub fn push_anchored(
        &mut self,
        location: NavLocation,
        anchor_id: Option<AnchorId>,
        fingerprint: Option<AnchorFingerprint>,
    ) {
        self.forward.clear();
        let entry = AnchoredNavLocation {
            location,
            anchor_id,
            fingerprint,
        };
        if let Some(last) = self.back.back_mut()
            && last.location == entry.location
        {
            if anchor_id.is_some() || entry.fingerprint.is_some() {
                *last = entry;
            }
            return;
        }
        if self.back.len() >= self.capacity {
            self.back.pop_front();
        }
        self.back.push_back(entry);
    }
    pub fn detach_path_to_fingerprints(
        &mut self,
        path: &std::path::Path,
        make_fp: impl Fn(AnchorId, EditorPosition) -> Option<AnchorFingerprint>,
    ) {
        for entry in self.back.iter_mut().chain(&mut self.forward) {
            if entry.location.path == path
                && let Some(id) = entry.anchor_id.take()
                && let Some(fp) = make_fp(id, entry.location.position.clone())
            {
                entry.fingerprint = Some(fp);
            }
        }
    }
    pub fn back_resolved(
        &mut self,
        current: impl Into<AnchoredNavLocation>,
        resolve: impl FnOnce(AnchoredNavLocation) -> ResolvedNav,
    ) -> Option<ResolvedNav> {
        let target = self.back.pop_back()?;
        self.forward.push(current.into());
        Some(resolve(target))
    }
    pub fn forward_resolved(
        &mut self,
        current: impl Into<AnchoredNavLocation>,
        resolve: impl FnOnce(AnchoredNavLocation) -> ResolvedNav,
    ) -> Option<ResolvedNav> {
        let target = self.forward.pop()?;
        self.back.push_back(current.into());
        Some(resolve(target))
    }
}

#[cfg(test)]
mod tests {
    use super::super::{
        SelectionSet, TextDocument,
        anchors::Bias,
        anchors_l2_l3::{FpCtx, compute_fingerprint},
    };
    use super::*;
    fn loc(line: usize) -> NavLocation {
        NavLocation {
            path: "file".into(),
            position: EditorPosition {
                line,
                col: 0,
                scroll_top: 0,
                view_mode: 0,
            },
        }
    }
    #[test]
    fn live_then_detached_in_both_directions() {
        let mut doc = TextDocument::from_str("a\nb\nc", None);
        doc.set_splice_journal(true);
        let mut registry = AnchorRegistry::new(doc.version());
        let bias = (Bias::Right, Bias::Right);
        let id = registry.insert(2..2, Unit::Chars, bias);
        let mut stack = NavigationStack::default();
        stack.push_anchored(loc(1), Some(id), None);
        doc.replace_range(
            0..0,
            "α\n",
            SelectionSet::point(0),
            SelectionSet::point(2),
            "insert",
        );
        assert!(registry.sync(&doc));
        let current = AnchoredNavLocation {
            location: loc(2),
            anchor_id: Some(id),
            fingerprint: None,
        };
        let resolved = stack
            .back_resolved(current, |e| e.resolve(doc.rope(), Some(&registry)))
            .unwrap();
        assert_eq!(resolved.resolution, NavResolution::Shifted);
        assert_eq!(resolved.location.position.line, 2);
        stack.detach_path_to_fingerprints(&loc(0).path, |id, _| {
            Some(compute_fingerprint(
                registry.get(id)?.range.clone(),
                Unit::Chars,
                bias,
                doc.rope(),
                &FpCtx::default(),
            ))
        });
        let result = stack
            .forward_resolved(loc(0), |e| {
                assert!(e.anchor_id.is_none());
                e.resolve(doc.rope(), None)
            })
            .unwrap();
        assert_eq!(result.resolution, NavResolution::Exact);
    }
    #[test]
    fn reopen_with_changed_context() {
        let fp = compute_fingerprint(
            2..2,
            Unit::Chars,
            (Bias::Right, Bias::Right),
            &Rope::from_str("a\nb\nc"),
            &FpCtx::default(),
        );
        for (text, resolution) in [
            ("x\na\nb\nc", NavResolution::Shifted),
            ("a\nx\nc", NavResolution::Approximate),
            ("missing", NavResolution::Lost),
        ] {
            let mut stack = NavigationStack::default();
            stack.push_anchored(loc(1), None, Some(fp.clone()));
            let target = stack
                .back_resolved(loc(0), |e| e.resolve(&Rope::from_str(text), None))
                .unwrap();
            assert_eq!(target.resolution, resolution);
        }
    }
    #[test]
    fn bounded_anchored_entries() {
        let mut stack = NavigationStack::default();
        for line in 0..100 {
            stack.push_anchored(loc(line), None, None);
        }
        assert_eq!(stack.len(), 64);
        for line in (36..100).rev() {
            assert_eq!(stack.back(loc(0)), Some(loc(line)));
        }
        assert!(!stack.can_back());
        assert_eq!(stack.len(), 64);
    }
}

impl NavLocation {
    fn same_line(&self, other: &Self) -> bool {
        self.path == other.path && self.position.line == other.position.line
    }
}

#[derive(Clone, Debug)]
pub(crate) struct EditLocationStack {
    entries: VecDeque<NavLocation>,
    capacity: usize,
    // Exclusive upper bound of the entries still to visit.
    cursor: usize,
}

impl Default for EditLocationStack {
    fn default() -> Self {
        Self::new(64)
    }
}

impl EditLocationStack {
    pub(crate) fn new(capacity: usize) -> Self {
        Self {
            entries: VecDeque::new(),
            capacity,
            cursor: 0,
        }
    }

    pub(crate) fn record(&mut self, loc: NavLocation) {
        if self.capacity == 0 {
            return;
        }
        if let Some(last) = self.entries.back_mut()
            && last.same_line(&loc)
        {
            *last = loc;
        } else {
            if self.entries.len() == self.capacity {
                self.entries.pop_front();
            }
            self.entries.push_back(loc);
        }
        self.reset_cursor();
    }

    pub(crate) fn step_back(&mut self, current: &NavLocation) -> Option<NavLocation> {
        while self.cursor > 0 {
            self.cursor -= 1;
            let loc = &self.entries[self.cursor];
            if !loc.same_line(current) {
                return Some(loc.clone());
            }
        }
        None
    }

    pub(crate) fn reset_cursor(&mut self) {
        self.cursor = self.entries.len();
    }
    pub(crate) fn remove_path(&mut self, path: &std::path::Path) {
        self.cursor -= self
            .entries
            .iter()
            .take(self.cursor)
            .filter(|loc| loc.path == path)
            .count();
        self.entries.retain(|loc| loc.path != path);
    }
    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }
    pub(crate) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}
