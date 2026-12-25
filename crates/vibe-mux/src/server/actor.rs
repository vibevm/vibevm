use super::{
    ClientHost, ClientHostFactory, Frame,
    child::Child,
    wire::{Message, Request, dimensions},
};
use crate::{
    bus::CommandBus,
    daemon::{Session, spawn::PtyCommandSpec},
    model::{MuxState, Pane, Window, WindowLink},
    panes::Action,
    protocol::*,
    wm::{
        ArrangementIntention, DesktopIntention, ExclusiveZones, Rect, split::SplitNode, work_area,
    },
};
use std::{
    collections::BTreeMap,
    io,
    panic::{AssertUnwindSafe, catch_unwind},
    path::Path,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

pub(super) struct Actor {
    state: MuxState,
    children: BTreeMap<PaneId, Child>,
    factory: Box<dyn ClientHostFactory>,
    hosts: BTreeMap<ClientId, Box<dyn ClientHost>>,
    zones: BTreeMap<ClientId, ExclusiveZones>,
    prefixes: std::collections::BTreeSet<ClientId>,
}
fn size([cols, rows, xpixel, ypixel]: [u16; 4]) -> Result<TermSize, String> {
    if !(2..=4096).contains(&cols) || !(1..=4096).contains(&rows) {
        return Err("invalid size".into());
    }
    Ok(TermSize {
        cols,
        rows,
        xpixel,
        ypixel,
    })
}
impl Actor {
    pub fn new(
        path: &Path,
        specs: Vec<PtyCommandSpec>,
        factory: Box<dyn ClientHostFactory>,
    ) -> io::Result<Self> {
        let mut state = MuxState::default();
        let mut children = BTreeMap::new();
        for (n, spec) in (1..).zip(specs) {
            let (sid, wid, pid) = (SessionId(n), WindowId(n), PaneId(n));
            state.create_session(sid, n.to_string(), false);
            let session = state.sessions.get_mut(&sid).unwrap();
            session.links.push(WindowLink {
                index: session.options.base_index(),
                window: wid,
            });
            session.active_window = Some(wid);
            let intention = ArrangementIntention::new(DesktopIntention::Tiled(SplitNode::Leaf(n)));
            let window = Window::new(n.to_string(), intention, pid, &session.options);
            let mut pane = Pane::new(wid);
            pane.cwd = spec.cwd.clone();
            let child = Child::spawn(path, sid, pid, spec, window.sizing().size())?;
            pane.pid = Some(child.pty.pid());
            children.insert(pid, child);
            state.windows.insert(wid, window);
            state.panes.insert(pid, pane);
        }
        Ok(Self {
            state,
            children,
            factory,
            hosts: BTreeMap::new(),
            zones: BTreeMap::new(),
            prefixes: Default::default(),
        })
    }
    pub fn run(&mut self, rx: mpsc::Receiver<Message>) {
        loop {
            match rx.recv_timeout(Duration::from_millis(20)) {
                Ok(Message::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Ok(Message::Closed(id)) => self.detach(id),
                Ok(Message::Request(id, req, reply)) => {
                    let _ = reply.send(self.handle(id, req));
                }
                _ => (),
            }
            self.tick();
        }
    }
    fn detach(&mut self, id: ClientId) {
        self.state.detach(id);
        self.zones.remove(&id);
        self.prefixes.remove(&id);
        let host = self.hosts.remove(&id);
        let _ = catch_unwind(AssertUnwindSafe(|| drop(host)));
    }
    fn handle(&mut self, id: ClientId, req: Request) -> Result<Frame, String> {
        let mut action = Action::Layout;
        let mut input = vec![];
        if let Request::Attach {
            session,
            size: raw,
            read_only,
            ignore_size,
            tier_t3,
            is_ui_client,
            label,
        } = &req
        {
            let caps = ClientCapabilities {
                size: size(*raw)?,
                read_only: *read_only,
                ignore_size: *ignore_size || *read_only,
                tier_t3: *tier_t3,
                is_ui_client: *is_ui_client,
                label: label.clone(),
            };
            if self.state.clients.contains_key(&id)
                || !self.state.attach(id, SessionId(*session), caps)
            {
                return Err("invalid attach".into());
            }
            if let Ok(host) = catch_unwind(AssertUnwindSafe(|| self.factory.create(id))) {
                self.hosts.insert(id, host);
            }
            action = Action::Enter;
        }
        let client = self.state.clients.get_mut(&id).ok_or("not attached")?;
        let wid = self.state.sessions[&client.session].active_window.unwrap();
        let pid = self.state.windows[&wid].active_pane;
        let detach = matches!(req, Request::Detach);
        match req {
            Request::Resize { size: raw } => client.capabilities.size = size(raw)?,
            Request::Input { bytes } => {
                if client.capabilities.read_only {
                    return Err("view only".into());
                }
                if !bytes.is_empty() {
                    action = Action::Key;
                }
                for b in bytes {
                    if self.prefixes.remove(&id) {
                        if b == b'r' {
                            action = Action::Take;
                            continue;
                        }
                        input.push(2);
                        if b == 2 {
                            continue;
                        }
                    }
                    if b == 2 {
                        self.prefixes.insert(id);
                    } else {
                        input.push(b)
                    }
                }
            }
            _ => (),
        }
        let caps = client.capabilities.clone();
        self.state
            .windows
            .get_mut(&wid)
            .unwrap()
            .update_size(id, &caps, action, Instant::now());
        if !detach {
            self.hook(id, wid, pid, &input);
        }
        let child = self.children.get_mut(&pid).unwrap();
        child.input(&input)?;
        let sizing = self.state.windows[&wid].sizing();
        let desktop = sizing.size();
        let screen = child
            .pty
            .screen()
            .lock()
            .map_err(|_| "terminal lock")?
            .grid()
            .screen_copy(true);
        let frame = Frame {
            client: id.0,
            pid: self.state.panes[&pid].pid,
            owner: sizing.owner().map(|o| o.0),
            desktop: [desktop.cols, desktop.rows],
            viewport: dimensions(caps.size),
            pty: dimensions(child.applied),
            screen,
        };
        if detach {
            self.detach(id)
        }
        Ok(frame)
    }
    fn hook(&mut self, id: ClientId, wid: WindowId, pid: PaneId, input: &[u8]) {
        let Some(mut host) = self.hosts.remove(&id) else {
            return;
        };
        let model = self.state.snapshot();
        let screen = self.children[&pid].pty.screen();
        let grid = {
            let terminal = screen.lock().unwrap_or_else(|e| e.into_inner());
            Arc::new(terminal.grid().clone())
        };
        let surfaces = BTreeMap::from([(pid, grid)]);
        let result = catch_unwind(AssertUnwindSafe(|| {
            if input.is_empty() {
                host.render(model, surfaces)
            } else {
                host.event(input, model, surfaces)
            }
        }));
        let Ok((commands, zones)) = result else {
            self.zones.remove(&id);
            let _ = catch_unwind(AssertUnwindSafe(|| drop(host)));
            return;
        };
        self.hosts.insert(id, host);
        let caps = &self.state.clients[&id].capabilities;
        if caps.read_only || caps.ignore_size {
            return;
        }
        self.zones.insert(id, zones);
        for command in commands {
            match command {
                BusCommand::RefreshClient { client, window } if client != id || window != wid => {
                    continue;
                }
                BusCommand::ResizeWindow { window, size: s }
                    if window != wid || size([s.cols, s.rows, 0, 0]).is_err() =>
                {
                    continue;
                }
                _ => (),
            }
            self.state.dispatch(command, Instant::now());
        }
    }
    fn tick(&mut self) {
        let now = Instant::now();
        for (&pid, child) in &mut self.children {
            let pane = self.state.panes.get_mut(&pid).unwrap();
            if pane.pid.is_some() && child.pty.exited().unwrap_or(false) {
                pane.pid = None;
            }
            let sizing = self.state.windows[&pane.window].sizing();
            let Some(owner) = sizing.owner() else {
                if matches!(sizing.policy(), crate::model::DesktopSizePolicy::Latest) {
                    child.target = child.applied;
                    self.state.scheduler.forget(pid);
                    continue;
                }
                let s = sizing.size();
                child.target = TermSize::cells(s.cols, s.rows);
                self.state.scheduler.queue(pid, s, now);
                continue;
            };
            let raw = self.state.clients[&owner].capabilities.size;
            let area = work_area(
                Rect::new(0, 0, raw.cols, raw.rows),
                self.zones.get(&owner).copied().unwrap_or_default(),
            );
            let cols = area.width.max(2);
            let rows = area.height.max(1);
            let target = TermSize {
                cols,
                rows,
                xpixel: (raw.xpixel as u32 * cols as u32 / raw.cols as u32) as u16,
                ypixel: (raw.ypixel as u32 * rows as u32 / raw.rows as u32) as u16,
            };
            if target != child.target {
                // Cell-only scheduler deduplicates pixel-only changes; invalidate its last send.
                if (cols, rows) == (child.applied.cols, child.applied.rows) {
                    self.state.scheduler.forget(pid);
                }
                child.target = target;
                self.state.scheduler.queue(pid, Size { cols, rows }, now);
            }
        }
        for change in self.state.scheduler.poll(&self.state.panes, now) {
            let child = self.children.get_mut(&change.pane).unwrap();
            if child.pty.resize_size(child.target).is_ok() {
                child.applied = child.target;
            } else {
                self.state.scheduler.forget(change.pane);
                child.target = child.applied;
            }
        }
    }
}
