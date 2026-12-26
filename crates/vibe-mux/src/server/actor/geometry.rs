#![deny(unsafe_code)]
use super::*;
use crate::wm::{
    WmPolicy,
    floating::FloatingPolicy,
    grid::{GridPolicy, GridSpec},
    split::{
        Axis::{self, *},
        WideRect,
    },
};
pub(super) fn wide(r: Rect) -> WideRect {
    WideRect {
        x: r.x.into(),
        y: r.y.into(),
        width: r.width.into(),
        height: r.height.into(),
    }
}
pub(super) fn pair(axis: Axis, ratio: f32, a: SplitNode, b: SplitNode) -> SplitNode {
    SplitNode::Split {
        axis,
        ratio,
        first: Box::new(a),
        second: Box::new(b),
    }
}
fn stripe(axis: Axis, span: u16, nodes: &[SplitNode], even: bool) -> SplitNode {
    let n = nodes.len() as u16;
    if n == 1 {
        return nodes[0].clone();
    }
    let free = span.saturating_sub(n - 1);
    let cut = free / n + u16::from(even && free % n != 0);
    pair(
        axis,
        cut as f32 / span.saturating_sub(1).max(1) as f32,
        nodes[0].clone(),
        stripe(axis, span.saturating_sub(cut + 1), &nodes[1..], even),
    )
}
fn preset(main: u16, name: &str, r: Rect, ids: &[u64]) -> Option<SplitNode> {
    let nodes: Vec<_> = ids.iter().copied().map(SplitNode::Leaf).collect();
    let n = nodes.len();
    Some(match name {
        "even-horizontal" => stripe(Horizontal, r.width, &nodes, true),
        "even-vertical" => stripe(Vertical, r.height, &nodes, true),
        "main-horizontal" | "main-vertical" => {
            if n == 1 {
                return Some(nodes[0].clone());
            }
            let (a, b, len, cross) = if name == "main-horizontal" {
                (Vertical, Horizontal, r.height, r.width)
            } else {
                (Horizontal, Vertical, r.width, r.height)
            };
            pair(
                a,
                main.min(len.saturating_sub(2)) as f32 / len.saturating_sub(1).max(1) as f32,
                nodes[0].clone(),
                stripe(b, cross, &nodes[1..], true),
            )
        }
        "tiled" => {
            let mut rows = 1;
            let mut cols = 1;
            while rows * cols < n {
                if rows == cols { rows += 1 } else { cols += 1 }
            }
            let lines: Vec<_> = nodes
                .chunks(cols)
                .map(|row| stripe(Horizontal, r.width, row, false))
                .collect();
            stripe(Vertical, r.height, &lines, false)
        }
        _ => return None,
    })
}
impl Actor {
    pub fn area(&self, w: WindowId) -> Rect {
        let sizing = self.state.windows[&w].sizing();
        let s = sizing.size();
        let zones = sizing
            .owner()
            .and_then(|o| self.zones.get(&o))
            .copied()
            .unwrap_or_default();
        let mut r = work_area(Rect::new(0, 0, s.cols, s.rows), zones);
        r.width = r.width.max(2);
        r.height = r.height.max(1);
        r
    }
    pub fn rects(&self, w: WindowId) -> BTreeMap<PaneId, Rect> {
        let r = self.area(w);
        let i = &self.state.windows[&w].intention;
        let overlay = i.floating_overlay.filter(|e| !i.is_minimized(e.id));
        let mut out: BTreeMap<_, _> = match &i.desktop {
            DesktopIntention::Tiled(t) => {
                let mut pruned;
                let t = if let Some(a) = overlay {
                    pruned = t.clone();
                    pruned.remove(a.id);
                    &pruned
                } else {
                    t
                };
                t.geometry(wide(r), (1, 1))
                    .map(|g| {
                        g.panes
                            .into_iter()
                            .map(|(p, a)| {
                                (
                                    PaneId(p),
                                    Rect::new(a.x as _, a.y as _, a.width as _, a.height as _),
                                )
                            })
                            .collect()
                    })
                    .unwrap_or_default()
            }
            DesktopIntention::Grid(spec) => GridPolicy {
                spec: spec.clone(),
                windows: i
                    .grid_windows
                    .iter()
                    .map(|slot| slot.filter(|id| !overlay.is_some_and(|a| a.id == *id)))
                    .collect(),
                focused: None,
            }
            .arrange(r)
            .unwrap_or_default()
            .into_iter()
            .map(|a| (PaneId(a.id), a.rect))
            .collect(),
            DesktopIntention::Floating(v) => FloatingPolicy {
                windows: v.iter().map(|a| (a.id, a.anchor)).collect(),
            }
            .arrange(r)
            .unwrap_or_default()
            .into_iter()
            .map(|a| (PaneId(a.id), a.rect))
            .collect(),
        };
        if let Some(a) = overlay {
            out.insert(PaneId(a.id), FloatingPolicy::place(a, r));
        }
        if let Some(p) = i.zoomed {
            out.insert(PaneId(p), r);
        }
        out
    }
    pub fn layout(&mut self, w: WindowId, name: &str) -> Result<(), String> {
        let ids = self.state.windows[&w].intention.ids();
        let area = self.area(w);
        let next = if let Some(spec) = GridSpec::from_vmx1(name) {
            ArrangementIntention::grid(spec, &ids).ok_or("invalid grid")?
        } else {
            let main = self
                .window_option(
                    w,
                    if name == "main-horizontal" {
                        "main-pane-height"
                    } else {
                        "main-pane-width"
                    },
                )
                .parse()
                .unwrap();
            let tree = preset(main, name, area, &ids)
                .or_else(|| custom(name, &ids))
                .ok_or("invalid layout")?;
            tree.geometry(wide(area), (1, 1))
                .ok_or("layout too small")?;
            ArrangementIntention::new(DesktopIntention::Tiled(tree))
        };
        if next.ids().len() != ids.len() {
            return Err("slot count".into());
        }
        self.state.windows.get_mut(&w).unwrap().install_layout(next);
        Ok(())
    }
    pub fn tree(&self, w: WindowId) -> SplitNode {
        let i = &self.state.windows[&w].intention;
        if let DesktopIntention::Tiled(t) = &i.desktop
            && i.floating_overlay.is_none()
        {
            t.clone()
        } else {
            preset(0, "tiled", self.area(w), &i.ids()).unwrap()
        }
    }
    pub fn tick(&mut self, sync: bool) -> Result<(), String> {
        // Only reap between scripts: even an instant exit must see a trailing set-option.
        self.observe();
        let mut closed = Vec::new();
        for (&pid, child) in &mut self.children {
            let pane = self.state.panes.get_mut(&pid).unwrap();
            if pane.pid.is_some() {
                #[cfg(unix)]
                let code = child.pty.exit_code().ok().flatten();
                #[cfg(windows)]
                let code = child.pty.try_wait().ok().flatten().map(|n| n as i32);
                if let Some(code) = code {
                    if !pane.keep_on_exit || code == 0 {
                        closed.push((pane.window, pid));
                    }
                    pane.exit_code = Some(code);
                    pane.pid = None;
                }
            }
        }
        for (w, p) in closed {
            if let Some((&s, _)) = self
                .state
                .sessions
                .iter()
                .find(|(_, session)| session.links.iter().any(|l| l.window == w))
            {
                if self.state.panes[&p].exit_code == Some(0) {
                    if self.state.sessions[&s].active_window == Some(w)
                        && self.state.windows[&w].active_pane == p
                    {
                        self.save_session(s);
                    }
                    if self.state.panes[&p].keep_on_exit
                        && matches!(
                            self.effective(Target(s, w, p), "remain-on-exit"),
                            Some("on" | "key")
                        )
                    {
                        continue;
                    }
                }
                self.remove(Target(s, w, p));
                self.forget_pane(p);
            }
        }
        self.resize_children(sync)
    }
    pub(super) fn resize_children(&mut self, sync: bool) -> Result<(), String> {
        self.state.sync_floating();
        let now = Instant::now();
        let visible: std::collections::BTreeSet<_> = self
            .state
            .clients
            .values()
            .filter_map(|client| self.state.sessions.get(&client.session)?.active_window)
            .collect();
        // Only clients displaying this window vote when aggressive resizing is enabled.
        for (&w, window) in &mut self.state.windows {
            if matches!(
                window.sizing().policy(),
                crate::model::DesktopSizePolicy::Largest
                    | crate::model::DesktopSizePolicy::Smallest
            ) {
                let aggressive = self
                    .cli
                    .options
                    .get(&w.to_string())
                    .and_then(|v| v.get("aggressive-resize"))
                    .map_or(self.state.options.aggressive_resize, |v| v == "on");
                for (&id, c) in &self.state.clients {
                    let s = &self.state.sessions[&c.session];
                    let mut caps = c.capabilities.clone();
                    caps.ignore_size |= if aggressive {
                        s.active_window != Some(w)
                    } else {
                        !s.links.iter().any(|l| l.window == w)
                    };
                    window.update_size(id, &caps, Action::Layout, now);
                }
            }
        }
        let mut targets = BTreeMap::new();
        for (&w, window) in &self.state.windows {
            self.state.scheduler.set_visible(w, visible.contains(&w));
            let sizing = window.sizing();
            let owner = sizing.owner();
            if !sync
                && visible.contains(&w)
                && !self.state.scheduler.just_revealed(w)
                && owner.is_none()
                && matches!(sizing.policy(), crate::model::DesktopSizePolicy::Latest)
            {
                continue;
            }
            let raw = owner
                .map(|o| self.state.clients[&o].capabilities.size)
                .unwrap_or(TermSize::cells(1, 1));
            for (p, r) in self.rects(w) {
                let cols = r.width.max(2);
                let rows = r.height.max(1);
                targets.insert(
                    p,
                    TermSize {
                        cols,
                        rows,
                        xpixel: (raw.xpixel as u32 * cols as u32 / raw.cols as u32) as u16,
                        ypixel: (raw.ypixel as u32 * rows as u32 / raw.rows as u32) as u16,
                    },
                );
            }
        }
        for (&pid, child) in &mut self.children {
            let Some(&target) = targets.get(&pid) else {
                child.target = child.applied;
                self.state.scheduler.forget(pid);
                continue;
            };
            if child.target != target {
                let TermSize { cols, rows, .. } = target;
                if (cols, rows) == (child.applied.cols, child.applied.rows) {
                    self.state.scheduler.forget(pid)
                }
                child.target = target;
                self.state.scheduler.queue(pid, Size { cols, rows }, now);
            }
        }
        let scheduler = &mut self.state.scheduler;
        let changes = if sync {
            scheduler.flush_sync(&self.state.panes, now)
        } else {
            scheduler.poll(&self.state.panes, now)
        };
        for change in changes {
            let child = self.children.get_mut(&change.pane).unwrap();
            if let Err(e) = child.pty.resize_size(child.target) {
                scheduler.forget(change.pane);
                child.target = child.applied;
                if sync {
                    return Err(e.to_string());
                }
            } else {
                child.applied = child.target
            }
        }
        Ok(())
    }
}
// Parse a checksummed tmux layout, binding its leaves in current pane order.
fn custom(input: &str, ids: &[u64]) -> Option<SplitNode> {
    let (sum, mut s) = input.split_once(',')?;
    if u16::from_str_radix(sum, 16).ok()?
        != s.bytes()
            .fold(0u16, |a, b| a.rotate_right(1).wrapping_add(b.into()))
    {
        return None;
    }
    fn number(s: &mut &str) -> Option<u16> {
        let i = s.bytes().take_while(u8::is_ascii_digit).count();
        let n = s[..i].parse().ok()?;
        *s = &s[i..];
        Some(n)
    }
    fn node(
        s: &mut &str,
        ids: &mut std::slice::Iter<u64>,
        depth: u8,
    ) -> Option<(SplitNode, u16, u16)> {
        if depth > 64 {
            return None;
        }
        let x = number(s)?;
        *s = s.strip_prefix('x')?;
        let y = number(s)?;
        for _ in 0..2 {
            *s = s.strip_prefix(',')?;
            number(s)?;
        }
        let (axis, end) = match s.as_bytes().first()? {
            b'{' => (Horizontal, '}'),
            b'[' => (Vertical, ']'),
            b',' => {
                *s = &s[1..];
                number(s)?;
                return Some((SplitNode::Leaf(*ids.next()?), x, y));
            }
            _ => return None,
        };
        *s = &s[1..];
        let mut parts = vec![];
        loop {
            let (t, w, h) = node(s, ids, depth + 1)?;
            parts.push((t, if axis == Horizontal { w } else { h }));
            if let Some(rest) = s.strip_prefix(end) {
                *s = rest;
                break;
            }
            *s = s.strip_prefix(',')?;
        }
        let (mut tree, mut len) = parts.pop()?;
        while let Some((t, n)) = parts.pop() {
            let span = n.checked_add(len)?;
            if span == 0 {
                return None;
            }
            tree = pair(axis, n as f32 / span as f32, t, tree);
            len = span.checked_add(1)?;
        }
        Some((tree, x, y))
    }
    let mut iter = ids.iter();
    let (t, _, _) = node(&mut s, &mut iter, 0)?;
    (s.is_empty() && iter.next().is_none()).then_some(t)
}
