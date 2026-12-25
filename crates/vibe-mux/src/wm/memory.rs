use super::{
    ArrangementIntention, DesktopIntention, FloatingEntry, SizeClass, WindowId,
    floating::{Anchor, FloatingAnchor},
    split::{Axis, SplitNode},
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default, Clone, Debug)]
pub struct ArrangementMemory {
    saved: BTreeMap<SizeClass, ArrangementIntention>,
    pub manual_size_lock: bool,
}
impl ArrangementMemory {
    pub fn save(&mut self, class: SizeClass, manual: &ArrangementIntention) {
        if !self.manual_size_lock {
            self.saved.insert(class, manual.clone());
        }
    }
    /// Current membership and minimization win over historical geometry.
    pub fn recall(&self, class: SizeClass, current: &ArrangementIntention) -> ArrangementIntention {
        if self.manual_size_lock {
            return current.clone();
        }
        let Some(mut saved) = self.saved.get(&class).cloned() else {
            return current.clone();
        };
        let mut missing: BTreeSet<_> = current.ids().into_iter().collect();
        // A toggled overlay retains its base slot; a broken-out pane does not.
        if let Some(entry) = saved.floating_overlay.take()
            && missing.contains(&entry.id)
        {
            if !saved.ids().contains(&entry.id) {
                missing.remove(&entry.id);
            }
            saved.floating_overlay = Some(entry);
        }
        match &mut saved.desktop {
            DesktopIntention::Tiled(tree) => {
                let mut retained = None;
                for id in saved_tree_ids(tree) {
                    if missing.remove(&id) {
                        retained = Some(id);
                    } else {
                        tree.remove(id);
                    }
                }
                if retained.is_none() {
                    let Some(first) = missing.pop_first() else {
                        return current.clone();
                    };
                    *tree = SplitNode::Leaf(first);
                    retained = Some(first);
                }
                if let Some(mut last) = retained {
                    for id in missing {
                        tree.split(last, id, Axis::Horizontal);
                        last = id;
                    }
                }
            }
            DesktopIntention::Grid(spec) => {
                let slots = &mut saved.grid_windows;
                for slot in slots.iter_mut() {
                    *slot = slot.filter(|id| missing.remove(id));
                }
                let mut order: Vec<_> = (0..spec.slots.len()).collect();
                order.sort_by_key(|&i| spec.slots[i].fill_order);
                for i in order {
                    if slots[i].is_none() {
                        slots[i] = missing.pop_first();
                    }
                }
                // A fixed grid cannot absorb overflow. Keep the live layout instead.
                if !missing.is_empty() {
                    return current.clone();
                }
            }
            DesktopIntention::Floating(entries) => {
                entries.retain(|e| missing.remove(&e.id));
                for id in missing {
                    let existing = match &current.desktop {
                        DesktopIntention::Floating(items) => {
                            items.iter().find(|e| e.id == id).copied()
                        }
                        _ => current.floating_overlay.filter(|e| e.id == id),
                    };
                    entries.push(existing.unwrap_or(FloatingEntry {
                        id,
                        anchor: FloatingAnchor {
                            horizontal: Anchor::Center(0),
                            vertical: Anchor::Center(0),
                            width: 60,
                            height: 16,
                        },
                    }));
                }
            }
        }
        saved.minimized.clear();
        for entry in &current.minimized {
            saved.minimize(entry.id);
        }
        saved.zoomed = saved
            .zoomed
            .filter(|id| saved.ids().contains(id) && !saved.is_minimized(*id));
        saved
    }
}

fn saved_tree_ids(tree: &SplitNode) -> Vec<WindowId> {
    super::intention::leaves(tree)
        .into_iter()
        .map(|p| p.0)
        .collect()
}
