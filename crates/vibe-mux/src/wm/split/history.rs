use super::{PaneId, SplitNode};
use std::collections::VecDeque;
#[derive(Clone, Debug, PartialEq)]
struct State {
    tree: SplitNode,
    zoom: Option<PaneId>,
}
#[derive(Clone, Debug)]
pub struct Layout {
    state: State,
    past: VecDeque<State>,
    future: Vec<State>,
    limit: usize,
}
impl Layout {
    pub fn new(tree: SplitNode, limit: usize) -> Self {
        Self {
            state: State { tree, zoom: None },
            past: VecDeque::new(),
            future: vec![],
            limit,
        }
    }
    pub fn visible(&self) -> SplitNode {
        self.state
            .zoom
            .map(SplitNode::Leaf)
            .unwrap_or_else(|| self.state.tree.clone())
    }
    fn save(&mut self, s: State) {
        if self.state != s {
            self.future.clear();
            self.past.push_back(std::mem::replace(&mut self.state, s));
            if self.past.len() > self.limit {
                self.past.pop_front();
            }
        }
    }
    pub fn edit(&mut self, f: impl FnOnce(&mut SplitNode) -> bool) -> bool {
        let mut s = self.state.clone();
        if !f(&mut s.tree) {
            return false;
        }
        s.zoom = None;
        self.save(s);
        true
    }
    pub fn toggle_zoom(&mut self, id: PaneId) -> bool {
        if !self.state.tree.contains(id) {
            return false;
        }
        let mut s = self.state.clone();
        s.zoom = (s.zoom != Some(id)).then_some(id);
        self.save(s);
        true
    }
    pub fn undo(&mut self) -> bool {
        let Some(s) = self.past.pop_back() else {
            return false;
        };
        self.future.push(std::mem::replace(&mut self.state, s));
        true
    }
    pub fn redo(&mut self) -> bool {
        let Some(s) = self.future.pop() else {
            return false;
        };
        self.past.push_back(std::mem::replace(&mut self.state, s));
        true
    }
}
