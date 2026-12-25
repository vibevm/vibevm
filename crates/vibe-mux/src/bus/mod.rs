pub mod commands;
pub mod formats;
pub mod parser;
pub mod target;

use crate::{
    model::{DesktopSizePolicy, MuxState},
    panes::Action,
    protocol::{BusCommand, CommandResult, Size},
    wm::{FloatingEntry, Rect, floating::FloatingPolicy},
};
use std::time::Instant;

pub trait CommandBus {
    fn dispatch(&mut self, command: BusCommand, now: Instant) -> CommandResult;
}
impl CommandBus for MuxState {
    fn dispatch(&mut self, command: BusCommand, now: Instant) -> CommandResult {
        match command {
            BusCommand::Snapshot => return CommandResult::Snapshot(self.snapshot()),
            BusCommand::RefreshClient { client, window } => {
                let Some(source) = self.clients.get(&client) else {
                    return CommandResult::Error("unknown client".into());
                };
                if !self
                    .sessions
                    .get(&source.session)
                    .is_some_and(|s| s.links.iter().any(|link| link.window == window))
                {
                    return CommandResult::Error("window not linked".into());
                }
                let Some(target) = self.windows.get_mut(&window) else {
                    return CommandResult::Error("unknown window".into());
                };
                target.update_size(client, &source.capabilities, Action::Take, now);
            }
            BusCommand::ToggleFixedSize { window, pane, size } => {
                let Some(p) = self
                    .panes
                    .get_mut(&pane)
                    .filter(|p| p.window == window && self.windows.contains_key(&window))
                else {
                    return CommandResult::Error("unknown pane".into());
                };
                p.fixed_size = p.fixed_size.is_none().then_some(size);
            }
            BusCommand::TilePlacement { window, pane, zone } => {
                let Some(target) = self.windows.get_mut(&window) else {
                    return CommandResult::Error("unknown window".into());
                };
                if !self
                    .panes
                    .get(&pane)
                    .is_some_and(|p| p.window == window && !p.minimized)
                {
                    return CommandResult::Error("unknown pane".into());
                }
                let others: Vec<_> = self
                    .panes
                    .iter()
                    .filter(|(id, p)| **id != pane && p.window == window && !p.minimized)
                    .map(|(id, _)| id.0)
                    .collect();
                tile(&mut target.intention, pane.0, &others, zone);
                self.sync_floating();
            }
            BusCommand::PlaceFloating {
                window,
                pane,
                anchor,
            } => {
                let Some(target) = self.windows.get_mut(&window) else {
                    return CommandResult::Error("unknown window".into());
                };
                if !self
                    .panes
                    .get(&pane)
                    .is_some_and(|p| p.window == window && !p.minimized)
                {
                    return CommandResult::Error("unknown pane".into());
                }
                target.intention.zoomed = None;
                target.intention.floating_overlay = Some(FloatingEntry { id: pane.0, anchor });
                self.sync_floating();
            }
            BusCommand::ToggleFloating { window, pane }
            | BusCommand::MinimizePane { window, pane } => {
                let Some(target) = self.windows.get_mut(&window) else {
                    return CommandResult::Error("unknown window".into());
                };
                let Some(p) = self.panes.get_mut(&pane).filter(|p| p.window == window) else {
                    return CommandResult::Error("unknown pane".into());
                };
                if matches!(command, BusCommand::MinimizePane { .. }) {
                    if target.intention.minimize(pane.0) {
                        p.minimized = true;
                    }
                } else {
                    let Size { cols, rows } = target.sizing().size();
                    let overlay = &mut target.intention.floating_overlay;
                    *overlay = (!overlay.is_some_and(|e| e.id == pane.0)).then(|| FloatingEntry {
                        id: pane.0,
                        anchor: FloatingPolicy::initial(Rect::new(0, 0, cols, rows)),
                    });
                    self.sync_floating();
                }
            }
            BusCommand::RestoreLastMinimized { window } => {
                let Some(target) = self.windows.get_mut(&window) else {
                    return CommandResult::Error("unknown window".into());
                };
                if let Some(entry) = target.intention.minimized.pop() {
                    let pane = crate::protocol::PaneId(entry.id);
                    if let Some(p) = self.panes.get_mut(&pane).filter(|p| p.window == window) {
                        restore_slot(&mut target.intention, entry.id);
                        p.minimized = false;
                        target.active_pane = pane;
                    }
                }
            }
            BusCommand::ResizeWindow { window, size } => {
                if size.cols == 0 || size.rows == 0 {
                    return CommandResult::Error("invalid size".into());
                }
                let Some(target) = self.windows.get_mut(&window) else {
                    return CommandResult::Error("unknown window".into());
                };
                target.set_policy(DesktopSizePolicy::Manual(size.cols, size.rows));
            }
        }
        CommandResult::Ok
    }
}

use crate::wm::{
    ArrangementIntention, DesktopIntention,
    floating::SnapZone,
    grid::{GridSlot, GridSpec},
    split::{Axis, SplitNode},
};
fn pair(axis: Axis, a: SplitNode, b: SplitNode, reverse: bool) -> SplitNode {
    let (first, second) = if reverse { (b, a) } else { (a, b) };
    SplitNode::Split {
        axis,
        ratio: 0.5,
        first: Box::new(first),
        second: Box::new(second),
    }
}
fn balanced(ids: &[u64], axis: Axis) -> SplitNode {
    if ids.len() == 1 {
        return SplitNode::Leaf(ids[0]);
    }
    let (a, b) = ids.split_at(ids.len() / 2);
    let cross = if axis == Axis::Horizontal {
        Axis::Vertical
    } else {
        Axis::Horizontal
    };
    pair(axis, balanced(a, cross), balanced(b, cross), false)
}
// A placement rebuilds the layout from live panes only. Reattach a pane
// whose reserved slot disappeared, leaving ordinary restores unchanged.
fn restore_slot(layout: &mut ArrangementIntention, id: u64) {
    let mut ids = layout.ids();
    if ids.contains(&id) {
        return;
    }
    if let DesktopIntention::Tiled(tree) = &layout.desktop {
        layout.desktop = DesktopIntention::Tiled(pair(
            Axis::Horizontal,
            tree.clone(),
            SplitNode::Leaf(id),
            false,
        ));
    } else {
        ids.push(id);
        layout.grid_windows.clear();
        layout.desktop = DesktopIntention::Tiled(balanced(&ids, Axis::Horizontal));
    }
}
fn tile(layout: &mut ArrangementIntention, id: u64, others: &[u64], zone: SnapZone) {
    use Axis::*;
    use SnapZone::*;
    use SplitNode::Leaf;
    if zone == Full {
        layout.zoomed = Some(id);
        return;
    }
    layout.zoomed = None;
    if layout.floating_overlay.is_some_and(|e| e.id == id) {
        layout.floating_overlay = None;
    }
    layout.grid_windows.clear();
    let right = matches!(zone, Right | TopRight | BottomRight);
    let bottom = matches!(zone, Bottom | BottomLeft | BottomRight);
    let quarter = matches!(zone, TopLeft | TopRight | BottomLeft | BottomRight);
    let tree = match others {
        [] => Leaf(id),
        [other] if quarter => {
            let col = u8::from(right);
            layout.desktop = DesktopIntention::Grid(GridSpec {
                id: "quarter".into(),
                name: "Quarter".into(),
                cols: 2,
                rows: 2,
                slots: vec![
                    GridSlot::new(col, u8::from(bottom), 1, 1),
                    GridSlot {
                        fill_order: 1,
                        ..GridSlot::new(1 - col, 0, 1, 2)
                    },
                ],
            });
            layout.grid_windows = vec![Some(id), Some(*other)];
            return;
        }
        [first, rest @ ..] if quarter => pair(
            Horizontal,
            pair(Vertical, Leaf(id), Leaf(*first), bottom),
            balanced(rest, Vertical),
            right,
        ),
        _ if matches!(zone, Top | Bottom) => {
            pair(Vertical, Leaf(id), balanced(others, Horizontal), bottom)
        }
        _ => pair(Horizontal, Leaf(id), balanced(others, Vertical), right),
    };
    layout.desktop = DesktopIntention::Tiled(tree);
}
#[test]
fn placement_replaces_zoom_and_overlay_even_for_one_pane() {
    let mut layout = ArrangementIntention::new(DesktopIntention::Floating(vec![]));
    layout.zoomed = Some(1);
    layout.floating_overlay = Some(FloatingEntry {
        id: 1,
        anchor: FloatingPolicy::initial(Rect::new(0, 0, 120, 36)),
    });
    tile(&mut layout, 1, &[], SnapZone::TopLeft);
    assert_eq!(
        layout,
        ArrangementIntention::new(DesktopIntention::Tiled(SplitNode::Leaf(1)))
    );
}

#[test]
fn restore_after_retiling_keeps_every_pane() {
    for zone in [SnapZone::Left, SnapZone::TopRight] {
        let mut layout = ArrangementIntention::new(DesktopIntention::Tiled(balanced(
            &[1, 2, 3],
            Axis::Horizontal,
        )));
        assert!(layout.minimize(3));
        tile(&mut layout, 1, &[2], zone);
        assert!(layout.restore(3));
        restore_slot(&mut layout, 3);
        let mut ids = layout.ids();
        ids.sort();
        assert_eq!(ids, [1, 2, 3]);
    }
}
