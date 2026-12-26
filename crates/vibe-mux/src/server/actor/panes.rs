#![deny(unsafe_code)]
use super::*;
use crate::wm::{
    FloatingEntry,
    floating::FloatingAnchor,
    split::{
        Axis::{self, *},
        Direction, DividerMode, TiledPolicy,
    },
};
use geometry::{pair, wide};
fn replace(tree: &mut SplitNode, p: u64, next: &SplitNode) {
    match tree {
        SplitNode::Leaf(x) if *x == p => *tree = next.clone(),
        SplitNode::Split { first, second, .. } => {
            replace(first, p, next);
            replace(second, p, next)
        }
        _ => (),
    }
}
impl Actor {
    pub(super) fn focus(&mut self, w: WindowId, p: PaneId, keep: bool) {
        let x = self.state.windows.get_mut(&w).unwrap();
        if x.active_pane != p {
            self.cli.last.insert(w, x.active_pane);
            x.active_pane = p;
        }
        if x.intention.zoomed.is_some() {
            x.intention.zoomed = keep.then_some(p.0)
        }
    }
    fn install(&mut self, w: WindowId, t: SplitNode) {
        self.state
            .windows
            .get_mut(&w)
            .unwrap()
            .install_layout(ArrangementIntention::new(DesktopIntention::Tiled(t)));
    }
    pub(super) fn remove(&mut self, Target(s, w, p): Target) {
        let mut t = self.tree(w);
        if !t.remove(p.0) {
            self.drop_window(s, w);
            return;
        }
        self.install(w, t);
        let x = self.state.windows.get_mut(&w).unwrap();
        let ids = x.intention.ids();
        if x.active_pane == p {
            x.active_pane = self
                .cli
                .last
                .get(&w)
                .copied()
                .filter(|a| ids.contains(&a.0))
                .unwrap_or(PaneId(ids[0]));
        }
        self.cli.last.remove(&w);
    }
    fn split(&mut self, id: ClientId, c: &Command, dest: Target) -> Reply {
        let Target(s, w, p) = dest;
        let source = if c.spec.name == "join-pane" {
            Some(self.resolve(id, c.value('s'), Level::Pane)?)
        } else {
            None
        };
        let q = source.map_or(PaneId(self.cli.pane), |t| t.2);
        if q == p {
            return Err("same pane".into());
        }
        let mut t = self.tree(w);
        if source.is_some_and(|x| x.1 == w) {
            t.remove(q.0);
        }
        let area = wide(self.area(w));
        let g = t.geometry(area, (1, 1)).ok_or("invalid geometry")?;
        let r = g.panes.iter().find(|x| x.0 == p.0).ok_or("missing pane")?.1;
        let (axis, n) = if c.has('h') {
            (Horizontal, r.width)
        } else {
            (Vertical, r.height)
        };
        if n < 3 {
            return Err("no space".into());
        }
        let requested = if let Some(v) = c.value('l').or(c.value('p')) {
            let num = v
                .trim_end_matches('%')
                .parse::<u32>()
                .map_err(|_| "invalid size")?;
            if c.has('p') || v.ends_with('%') {
                n.saturating_mul(num) / 100
            } else {
                num
            }
        } else {
            (n - 1) / 2
        };
        let len = requested.clamp(1, n - 2);
        let (a, b, cut) = if c.has('b') {
            (q, p, len)
        } else {
            (p, q, n - 1 - len)
        };
        replace(
            &mut t,
            p.0,
            &pair(
                axis,
                cut as f32 / (n - 1) as f32,
                SplitNode::Leaf(a.0),
                SplitNode::Leaf(b.0),
            ),
        );
        let result = t.geometry(area, (1, 1)).ok_or("no space")?;
        let cells = result
            .panes
            .iter()
            .find(|x| x.0 == q.0)
            .ok_or("missing pane")?
            .1;
        let next = Target(s, w, q);
        if let Some(src) = source {
            if src.1 != w {
                self.remove(src);
                self.state.panes.get_mut(&q).unwrap().window = w;
            }
            self.apply_mode(s, w, q)
        } else {
            self.spawn_pane(
                next,
                c,
                Size {
                    cols: cells.width.max(2) as _,
                    rows: cells.height as _,
                },
            )?;
            self.cli.pane += 1;
        }
        self.install(w, t);
        if !c.has('d') {
            self.focus(w, q, false);
            self.focus_window(s, w)
        }
        self.print_new(id, c, next, "#{session_name}:#{window_index}.#{pane_index}")
    }
    fn resize(&mut self, c: &Command, w: WindowId, p: PaneId) -> Reply {
        if c.has('Z') {
            let x = self.state.windows.get_mut(&w).unwrap();
            x.intention.zoomed = x.intention.zoomed.is_none().then_some(p.0);
            x.active_pane = p;
            return Ok(String::new());
        }
        let mut t = self.tree(w);
        let area = wide(self.area(w));
        let amount = c
            .args
            .first()
            .map(|n| n.parse::<u16>())
            .transpose()
            .map_err(|_| "invalid adjustment")?
            .unwrap_or(1) as i32;
        for (axis, key, minus, plus) in [(Horizontal, 'x', 'L', 'R'), (Vertical, 'y', 'U', 'D')] {
            let g = t.geometry(area, (1, 1)).ok_or("no space")?;
            let r = g.panes.iter().find(|x| x.0 == p.0).ok_or("missing pane")?.1;
            let (start, span, other) = if axis == Horizontal {
                (r.x, r.width, r.y)
            } else {
                (r.y, r.height, r.x)
            };
            let hit = |pos| {
                if axis == Horizontal {
                    g.hit(pos, other)
                } else {
                    g.hit(other, pos)
                }
            };
            let end = start + span;
            let (pos, sign) = if hit(end).is_some() {
                (end, 1)
            } else if start > 0 {
                (start - 1, -1)
            } else {
                continue;
            };
            let Some(d) = hit(pos) else { continue };
            let delta = if let Some(v) = c.value(key) {
                sign * (v.parse::<u16>().map_err(|_| "size")? as i32 - span as i32)
            } else if c.has(minus) {
                -amount
            } else if c.has(plus) {
                amount
            } else {
                continue;
            };
            let x = pos.saturating_add_signed(delta);
            t.drag(d, x, x);
        }
        self.install(w, t);
        Ok(String::new())
    }
    fn swap(&mut self, id: ClientId, c: &Command, d: Target) -> Reply {
        let Target(s, w, p) = d;
        let mut tree = self.tree(w);
        let ids = self.state.windows[&w].intention.ids();
        let i = ids.iter().position(|&n| n == p.0).unwrap();
        let Target(b, v, q) = if c.has('U') || c.has('D') {
            Target(
                s,
                w,
                PaneId(ids[(i + if c.has('U') { ids.len() - 1 } else { 1 }) % ids.len()]),
            )
        } else {
            self.resolve(id, c.value('s'), Level::Pane)?
        };
        if w == v {
            tree.swap(p.0, q.0);
            self.install(w, tree);
            if c.has('d') {
                let a = self.state.windows[&w].active_pane;
                if a == p || a == q {
                    self.focus(w, if a == p { q } else { p }, false)
                }
            } else {
                self.focus(w, p, false)
            }
        } else {
            let mut other = self.tree(v);
            replace(&mut tree, p.0, &SplitNode::Leaf(q.0));
            replace(&mut other, q.0, &SplitNode::Leaf(p.0));
            self.install(w, tree);
            self.install(v, other);
            for (from, to, window, session) in [(p, q, w, s), (q, p, v, b)] {
                self.state.panes.get_mut(&to).unwrap().window = window;
                if !c.has('d') || self.state.windows[&window].active_pane == from {
                    self.focus(window, to, false)
                }
                self.apply_mode(session, window, to);
            }
        }
        Ok(String::new())
    }
    pub fn panes(&mut self, id: ClientId, c: &Command) -> Reply {
        let name = c.spec.name;
        let key = if name == "break-pane" { 's' } else { 't' };
        let t @ Target(s, w, p) = self.resolve(
            id,
            c.value(key),
            if name == "rotate-window" {
                Level::Window
            } else {
                Level::Pane
            },
        )?;
        let ids = self.state.windows[&w].intention.ids();
        match name {
            "split-window" | "join-pane" => return self.split(id, c, t),
            "resize-pane" => return self.resize(c, w, p),
            "swap-pane" => return self.swap(id, c, t),
            "kill-pane" => {
                self.remove(t);
                self.forget_pane(p)
            }
            "respawn-pane" => {
                if !c.has('k') && self.state.panes[&p].pid.is_some() {
                    return Err("pane active".into());
                }
                let d = self.children[&p].applied;
                self.spawn_pane(
                    t,
                    c,
                    Size {
                        cols: d.cols,
                        rows: d.rows,
                    },
                )?
            }
            "select-pane" if c.has('m') || c.has('M') => {
                self.state.marked_pane = (!c.has('M')).then_some((s, w, p));
                return Ok(String::new());
            }
            "last-pane" | "select-pane" => {
                if let Some(title) = c.value('T') {
                    self.state.panes.get_mut(&p).unwrap().title = title.into();
                    return Ok(String::new());
                }
                let next = if name == "last-pane" || c.has('l') {
                    *self
                        .cli
                        .last
                        .get(&w)
                        .filter(|q| ids.contains(&q.0))
                        .ok_or("no last pane")?
                } else if let Some((_, dir)) = [
                    ('U', Direction::Up),
                    ('D', Direction::Down),
                    ('L', Direction::Left),
                    ('R', Direction::Right),
                ]
                .into_iter()
                .find(|(k, _)| c.has(*k))
                {
                    PaneId(
                        TiledPolicy::new(self.tree(w), DividerMode::Tiled)
                            .directional_focus(self.area(w), p.0, dir)
                            .unwrap_or(p.0),
                    )
                } else {
                    p
                };
                self.focus(w, next, c.has('Z'))
            }
            "rotate-window" => {
                let mut tree = self.tree(w);
                let mut next = ids.clone();
                if c.has('U') {
                    next.rotate_left(1)
                } else {
                    next.rotate_right(1)
                }
                let mut iter = next.iter();
                fn assign(t: &mut SplitNode, it: &mut std::slice::Iter<u64>) {
                    match t {
                        SplitNode::Leaf(x) => *x = *it.next().unwrap(),
                        SplitNode::Split { first, second, .. } => {
                            assign(first, it);
                            assign(second, it)
                        }
                    }
                }
                assign(&mut tree, &mut iter);
                let a = self.state.windows[&w].active_pane;
                let i = ids.iter().position(|x| *x == a.0).unwrap();
                self.install(w, tree);
                self.focus(w, PaneId(next[i]), false)
            }
            "break-pane" => {
                if ids.len() < 2 {
                    return Err("only one pane".into());
                }
                if c.has('W') {
                    let area = self.area(w);
                    let anchor =
                        FloatingAnchor::nearest(*self.rects(w).get(&p).ok_or("no space")?, area);
                    self.remove(t);
                    self.state
                        .windows
                        .get_mut(&w)
                        .unwrap()
                        .intention
                        .floating_overlay = Some(FloatingEntry { id: p.0, anchor });
                    self.state.panes.get_mut(&p).unwrap().floating = true;
                    if !c.has('d') {
                        self.focus(w, p, false)
                    }
                    return self.print_new(id, c, t, "#{pane_id}");
                }
                let (dest, index) = self.destination(id, c)?;
                let v = WindowId(self.cli.window);
                let target = Target(dest, v, p);
                self.remove(t);
                self.add_window(target, index, c);
                self.state.panes.get_mut(&p).unwrap().window = v;
                self.apply_mode(dest, v, p);
                return self.print_new(
                    id,
                    c,
                    target,
                    "#{session_name}:#{window_index}.#{pane_index}",
                );
            }
            _ => return Err("unknown pane command".into()),
        }
        Ok(String::new())
    }
}
