#![deny(unsafe_code)]
use super::{contribution::KeyTip, shell::ShellFocus};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PanelSide {
    Left,
    Right,
    Bottom,
}
#[derive(Clone, Debug)]
pub(crate) struct PanelProvider {
    pub id: &'static str,
    pub side: PanelSide,
    pub label: String,
    pub keytip: Option<KeyTip>,
    pub available: bool,
    pub empty: bool,
    pub preferred_width: u16,
}
impl PanelProvider {
    pub fn new(id: &'static str, side: PanelSide, label: String) -> Self {
        Self {
            id,
            side,
            label,
            keytip: None,
            available: true,
            empty: false,
            preferred_width: match side {
                PanelSide::Left => 24,
                PanelSide::Right => 32,
                PanelSide::Bottom => 8,
            },
        }
    }
}
#[derive(Default, Clone, Debug)]
pub(crate) struct PanelState {
    pub active: [Option<&'static str>; 3],
    pub bottom_pinned: bool,
}
#[derive(Default, Clone, Debug)]
pub(crate) struct PanelHost {
    pub providers: Vec<PanelProvider>,
    pub state: PanelState,
}
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Docks {
    pub left: u16,
    pub right: u16,
    pub bottom: u16,
}
impl PanelHost {
    pub fn open(&mut self, id: &str) -> bool {
        let Some(p) = self.providers.iter().find(|p| p.id == id && p.available) else {
            return false;
        };
        self.state.active[p.side as usize] = Some(p.id);
        true
    }
    pub fn close(&mut self, side: PanelSide) {
        self.state.active[side as usize] = None;
    }
    pub fn active(&self, side: PanelSide) -> Option<&PanelProvider> {
        let id = self.state.active[side as usize]?;
        self.providers
            .iter()
            .find(|p| p.id == id && p.side == side && p.available)
    }
    pub fn requested(&self) -> Docks {
        let width = |s| self.active(s).map_or(0, |p| p.preferred_width);
        Docks {
            left: width(PanelSide::Left),
            right: width(PanelSide::Right),
            bottom: if self.state.bottom_pinned {
                width(PanelSide::Bottom)
            } else {
                0
            },
        }
    }
    pub fn resolve(&self, width: u16, bottom_rows: u16) -> Docks {
        let mut d = self.requested();
        if width < 110 || width.saturating_sub(d.left).saturating_sub(d.right) < 68 {
            d.right = 0;
        }
        if width < 110 || width.saturating_sub(d.left) < 68 {
            d.left = 0;
        }
        d.bottom = d.bottom.min(bottom_rows);
        d
    }
    pub fn overlay(&self, side: PanelSide, d: Docks) -> bool {
        self.active(side).is_some()
            && match side {
                PanelSide::Left => d.left,
                PanelSide::Right => d.right,
                PanelSide::Bottom => d.bottom,
            } == 0
    }
}
impl Docks {
    pub fn next_focus(self, current: ShellFocus, reverse: bool) -> ShellFocus {
        use ShellFocus::*;
        let mut ring = vec![Editor, Ribbon, Ruler];
        for (n, side) in [
            (self.left, PanelSide::Left),
            (self.right, PanelSide::Right),
            (self.bottom, PanelSide::Bottom),
        ] {
            if n > 0 {
                ring.push(Panel(side));
            }
        }
        let Some(i) = ring.iter().position(|f| *f == current) else {
            return Editor;
        };
        ring[(i + if reverse { ring.len() - 1 } else { 1 }) % ring.len()]
    }
}
#[test]
fn focus_skips_overlays() {
    use PanelSide::*;
    use ShellFocus::*;
    let mut h = PanelHost::default();
    for (id, s) in [("a", Left), ("b", Left), ("c", Right), ("d", Bottom)] {
        h.providers.push(PanelProvider::new(id, s, id.into()));
        assert!(h.open(id));
    }
    h.state.bottom_pinned = true;
    assert_eq!(h.active(Left).unwrap().id, "b");
    let d = h.resolve(120, 8);
    assert!(h.overlay(Right, d));
    assert_eq!(d.next_focus(Ruler, false), Panel(Left));
    assert_eq!(d.next_focus(Editor, true), Panel(Bottom));
    assert_eq!(
        h.resolve(124, 8).next_focus(Panel(Left), false),
        Panel(Right)
    );
}
