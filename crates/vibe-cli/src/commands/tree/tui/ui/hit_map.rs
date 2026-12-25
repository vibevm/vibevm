#![deny(unsafe_code)]
//! Render-recorded mouse geometry. Later entries always occlude earlier ones.

use ratatui_core::layout::Rect;
use ratatui_crossterm::crossterm::event::{KeyCode, KeyModifiers};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HitTarget {
    SessionBatch(bool),
    QuitStop,
    SearchTab(usize),
    DismissToast,
    UnsavedSettings(usize),
    Key(KeyCode, KeyModifiers),
    Row {
        pane: u8,
        index: usize,
    },
    Pane(u8),
    Field {
        index: usize,
        option: Option<usize>,
    },
    ToggleRow {
        pane: u8,
        index: usize,
    },
    SettingsAction(u8),
    ContribNested {
        area: usize,
        index: usize,
        toggle: bool,
    },
    ContribModal {
        focus: usize,
        index: Option<usize>,
        activate: bool,
    },
    ContribSwitch(usize),
    /// A rendered overlay backdrop, never a fall-through target.
    Danger {
        prompt: u64,
        approve: bool,
    },
    WriteGate {
        prompt: u64,
        approve: bool,
    },
    RepoMenu(usize),
    RepoForm {
        index: usize,
        option: Option<usize>,
    },
    PackageField(usize),
    PackageDialog(bool),
    Block,
}

#[derive(Debug, Default)]
pub(crate) struct HitMap {
    entries: Vec<(Rect, HitTarget)>,
}

impl HitMap {
    pub(crate) fn clear(&mut self) {
        self.entries.clear();
    }

    pub(crate) fn push(&mut self, area: Rect, target: HitTarget) {
        if !area.is_empty() {
            self.entries.push((area, target));
        }
    }

    pub(crate) fn block(&mut self, area: Rect) {
        self.push(area, HitTarget::Block);
    }

    pub(crate) fn hit(&self, x: u16, y: u16) -> Option<HitTarget> {
        self.entries.iter().rev().find_map(|(area, target)| {
            (x >= area.x && x < area.right() && y >= area.y && y < area.bottom()).then_some(*target)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlay_occludes_background_and_buttons_occlude_backdrop() {
        let mut map = HitMap::default();
        map.push(Rect::new(0, 0, 80, 24), HitTarget::Pane(0));
        map.block(Rect::new(0, 0, 80, 24));
        let yes = HitTarget::Key(KeyCode::Char('y'), KeyModifiers::NONE);
        map.push(Rect::new(20, 10, 5, 1), yes);
        assert_eq!(map.hit(0, 0), Some(HitTarget::Block));
        assert_eq!(map.hit(20, 10), Some(yes));
        assert_eq!(map.hit(25, 10), Some(HitTarget::Block));
        assert_eq!(map.hit(80, 24), None);
        map.clear();
        assert_eq!(map.hit(20, 10), None);
    }

    #[test]
    fn empty_rectangles_do_not_hide_underlying_targets() {
        let mut map = HitMap::default();
        map.push(Rect::new(4, 7, 1, 1), HitTarget::Pane(1));
        map.block(Rect::new(4, 7, 0, 1));
        assert_eq!(map.hit(4, 7), Some(HitTarget::Pane(1)));
        assert_eq!(map.hit(5, 7), None);
        assert_eq!(map.hit(4, 8), None);
    }
}
