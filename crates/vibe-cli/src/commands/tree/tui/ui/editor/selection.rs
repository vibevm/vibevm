#![deny(unsafe_code)]

use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Selection {
    pub(crate) anchor: usize,
    pub(crate) head: usize,
}

impl Selection {
    pub(crate) fn point(pos: usize) -> Self {
        Self {
            anchor: pos,
            head: pos,
        }
    }

    pub(crate) fn start(&self) -> usize {
        self.anchor.min(self.head)
    }
    pub(crate) fn end(&self) -> usize {
        self.anchor.max(self.head)
    }
    pub(crate) fn range(&self) -> Range<usize> {
        self.start()..self.end()
    }
    pub(crate) fn is_empty(&self) -> bool {
        self.anchor == self.head
    }
    pub(crate) fn len(&self) -> usize {
        self.anchor.abs_diff(self.head)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SelectionSet {
    selections: Vec<Selection>,
    primary: usize,
}

impl SelectionSet {
    pub(crate) fn point(pos: usize) -> Self {
        Self {
            selections: vec![Selection::point(pos)],
            primary: 0,
        }
    }

    pub(crate) fn from_selections(
        iter: impl IntoIterator<Item = Selection>,
        primary: usize,
    ) -> Self {
        let mut selections: Vec<_> = iter.into_iter().collect();
        if selections.is_empty() {
            return Self::point(0);
        }
        selections.sort_unstable_by_key(|s| (s.start(), s.end()));
        // Adjacent half-open spans stay distinct, but duplicate carets coalesce.
        selections.dedup_by(|next, prev| {
            if next.start() < prev.end() || next.start() == prev.start() {
                *prev = Selection {
                    anchor: prev.start(),
                    head: prev.end().max(next.end()),
                };
                true
            } else {
                false
            }
        });
        Self {
            primary: primary.min(selections.len() - 1),
            selections,
        }
    }

    pub(crate) fn primary(&self) -> Selection {
        self.selections[self.primary]
    }

    pub(crate) fn set_primary(&mut self, sel: Selection) {
        self.selections[self.primary] = sel;
        *self = Self::from_selections(std::mem::take(&mut self.selections), self.primary);
        self.primary = self
            .selections
            .partition_point(|s| s.start() <= sel.start())
            - 1;
    }

    pub(crate) fn len(&self) -> usize {
        self.selections.len()
    }
    pub(crate) fn is_empty(&self) -> bool {
        self.selections.is_empty()
    }
    pub(crate) fn iter(&self) -> impl Iterator<Item = Selection> + '_ {
        self.selections.iter().copied()
    }
    pub(crate) fn as_slice(&self) -> &[Selection] {
        &self.selections
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn primary_follows_replacement_and_merge() {
        let backwards = Selection { anchor: 8, head: 5 };
        let mut set = SelectionSet::from_selections([backwards, Selection::point(1)], 99);
        assert_eq!(set.primary(), backwards);
        set.set_primary(Selection::point(0));
        assert_eq!(set.primary(), Selection::point(0));
        set.set_primary(Selection::point(1));
        assert_eq!(set, SelectionSet::point(1));
        assert_eq!(SelectionSet::from_selections([], 2), SelectionSet::point(0));
    }
}
