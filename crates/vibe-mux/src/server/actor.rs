#![deny(unsafe_code)]
use super::{
    ClientEnd, ClientHost, ClientHostFactory, Frame,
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

mod dispatch;
mod geometry;
mod io_command;
mod output;
mod panes;
mod runtime;
mod settings;
use crate::model::config;
mod windows;
use crate::bus::parser::Command;
use dispatch::{Cli, Level, Reply, Target};
pub(super) struct Actor {
    config: Option<std::path::PathBuf>,
    mouse_preference: Option<bool>,
    sources: config::Sources,
    runtime: runtime::Runtime,
    ended: BTreeMap<ClientId, ClientEnd>,
    cli: Cli,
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
        mut factory: Box<dyn ClientHostFactory>,
        config: Option<std::path::PathBuf>,
    ) -> io::Result<Self> {
        let mut state = MuxState::default();
        let (mut options, sources, scoped_mouse) = config
            .as_deref()
            .map(config::load)
            .transpose()?
            .unwrap_or_default();
        let mouse_preference = factory
            .mouse_preference()
            .or_else(|| factory.shared_mouse().then_some(true));
        let stale = mouse_preference.is_some_and(|on| {
            scoped_mouse
                || options.iter().any(|(scope, values)| {
                    values
                        .get("mouse")
                        .is_some_and(|v| !scope.is_empty() || v != if on { "on" } else { "off" })
                })
        });
        if let Some(on) = mouse_preference {
            for scoped in options.values_mut() {
                scoped.remove("mouse");
            }
            options
                .entry(String::new())
                .or_default()
                .insert("mouse".into(), if on { "on" } else { "off" }.into());
        }
        if let Some(global) = options.get("") {
            for (k, v) in global {
                state.options.update(k, Some(v), false);
            }
        }
        let mut children = BTreeMap::new();
        for (n, spec) in (1..).zip(specs) {
            let (sid, wid, pid) = (SessionId(n), WindowId(n), PaneId(n));
            state.create_session(sid, n.to_string(), false);
            let session = state.sessions.get_mut(&sid).unwrap();
            if let Some(local) = options.get(&sid.to_string()) {
                for (k, v) in local {
                    session.options.update(k, Some(v), false);
                }
            }
            session.links.push(WindowLink {
                index: session.options.base_index(),
                window: wid,
            });
            session.active_window = Some(wid);
            let intention = ArrangementIntention::new(DesktopIntention::Tiled(SplitNode::Leaf(n)));
            let mut window_opts = session.options.clone();
            if let Some(size) = options
                .get(&wid.to_string())
                .and_then(|o| o.get("window-size"))
            {
                window_opts.update("window-size", Some(size), false);
            }
            let window = Window::new(n.to_string(), intention, pid, &window_opts);
            let mut pane = Pane::new(wid);
            pane.cwd = spec.cwd.clone();
            let child = Child::spawn(
                path,
                sid,
                pid,
                spec,
                window.sizing().size(),
                session.options.number("history-limit") as usize,
            )?;
            pane.pid = Some(child.pty.pid());
            children.insert(pid, child);
            state.windows.insert(wid, window);
            state.panes.insert(pid, pane);
        }
        let mut cli = Cli::new(path, children.len() as u64);
        cli.options = options;
        let mut actor = Self {
            config,
            sources,
            mouse_preference,
            runtime: Default::default(),
            ended: BTreeMap::new(),
            cli,
            state,
            children,
            factory,
            hosts: BTreeMap::new(),
            zones: BTreeMap::new(),
            prefixes: Default::default(),
        };
        if stale {
            actor
                .execute(
                    ClientId(0),
                    if mouse_preference == Some(true) {
                        "set-option -g mouse on"
                    } else {
                        "set-option -g mouse off"
                    },
                )
                .map_err(io::Error::other)?;
        }
        actor.refresh_modes();
        Ok(actor)
    }
    pub fn run(&mut self, rx: mpsc::Receiver<Message>) {
        loop {
            self.expire_escape();
            let timeout = self
                .runtime
                .escape
                .values()
                .map(|(when, _)| when.saturating_duration_since(Instant::now()))
                .min()
                .unwrap_or(Duration::from_millis(20))
                .min(Duration::from_millis(20));
            match rx.recv_timeout(timeout) {
                Ok(Message::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Ok(Message::Closed(id)) => {
                    self.detach(id);
                    self.ended.remove(&id);
                }
                Ok(Message::Request(id, req, reply)) => {
                    let _ = reply.send(self.handle(id, req));
                }
                _ => (),
            }
            self.lifecycle();
            if self.cli.stop {
                break;
            }
            let _ = self.tick(false);
        }
    }
    fn save_session(&self, sid: SessionId) {
        if let Some(w) = self.state.sessions.get(&sid).and_then(|s| s.active_window)
            && let Some(window) = self.state.windows.get(&w)
            && let Some(cmd) = self.cli.commands.get(&window.active_pane)
        {
            self.factory.snapshot(cmd);
        }
    }
    fn detach(&mut self, id: ClientId) {
        if let Some(client) = self.state.clients.get(&id) {
            self.save_session(client.session);
            self.ended.entry(id).or_insert_with(|| ClientEnd {
                session: self.state.sessions[&client.session].name.clone(),
                closed: false,
            });
        }
        self.state.detach(id);
        self.zones.remove(&id);
        self.prefixes.remove(&id);
        self.runtime.writes.retain(|(client, _), _| *client != id);
        self.runtime.escape.remove(&id);
        let host = self.hosts.remove(&id);
        let _ = catch_unwind(AssertUnwindSafe(|| drop(host)));
    }
    fn handle(&mut self, id: ClientId, req: Request) -> Result<Frame, String> {
        let mouse = self.factory.mouse_preference();
        if mouse != self.mouse_preference {
            let command = match mouse {
                Some(true) => "set-option -g mouse on",
                Some(false) => "set-option -g mouse off",
                None => "set-option -gu mouse",
            };
            self.execute(ClientId(0), command)?;
            self.mouse_preference = mouse;
        }
        if let Some(end) = self.ended.get(&id)
            && !matches!(req, Request::Attach { .. } | Request::Execute { .. })
        {
            return Ok(Frame {
                client: id.0,
                ended: Some(end.clone()),
                ..Default::default()
            });
        }
        if let Request::Execute { script } = req {
            let screen = self.execute(id, &script)?;
            return Ok(Frame {
                client: id.0,
                screen,
                ended: self.ended.get(&id).cloned(),
                ..Default::default()
            });
        }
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
            self.ended.remove(&id);
            if let Ok(host) = catch_unwind(AssertUnwindSafe(|| self.factory.create(id))) {
                self.hosts.insert(id, host);
            }
            action = Action::Enter;
        }
        let client = self.state.clients.get_mut(&id).ok_or("not attached")?;
        let wid = self.state.sessions[&client.session].active_window.unwrap();
        let pid = self.state.windows[&wid].active_pane;
        let detach = matches!(req, Request::Detach);
        let mut view_only_notice = false;
        match req {
            Request::Resize { size: raw } => client.capabilities.size = size(raw)?,
            Request::Input { bytes } if client.capabilities.read_only => {
                view_only_notice = !bytes.is_empty();
            }
            Request::Input { bytes } => {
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
        let sid = client.session;
        let pid = self.route(id, Target(sid, wid, pid), &mut input)?;
        self.state
            .windows
            .get_mut(&wid)
            .unwrap()
            .update_size(id, &caps, action, Instant::now());
        self.state.sync_floating();
        let effects = !detach && self.hook(id, wid, &input);
        if effects || action == Action::Take {
            self.tick(true)?;
        } else if action == Action::Enter {
            self.tick(false)?;
        }
        if input.starts_with(b"\x1b[<") {
            let fields = std::str::from_utf8(&input[3..])
                .ok()
                .and_then(|v| v.strip_suffix('M'))
                .unwrap_or_default()
                .split(';')
                .collect::<Vec<_>>();
            let term = self.children[&pid].pty.screen();
            let term = term.lock().map_err(|_| "terminal lock")?;
            input = match fields.as_slice() {
                [kind, x, y] => term
                    .mouse(
                        match *kind {
                            "1" => 32,
                            "2" => 0,
                            _ => kind.parse().unwrap_or(0),
                        },
                        x.parse().unwrap_or(0),
                        y.parse().unwrap_or(0),
                        *kind == "2",
                    )
                    .unwrap_or_default()
                    .into_bytes(),
                _ => Vec::new(),
            };
        }
        let child = &self.children[&pid];
        let sizing = self.state.windows[&wid].sizing();
        let desktop = sizing.size();
        let screen = child
            .pty
            .screen()
            .lock()
            .map_err(|_| "terminal lock")?
            .grid()
            .screen_copy(true);
        let mut frame = Frame {
            ended: None,
            view_only_notice,
            client: id.0,
            pid: self.state.panes[&pid].pid,
            owner: sizing.owner().map(|o| o.0),
            desktop: [desktop.cols, desktop.rows],
            viewport: dimensions(caps.size),
            pty: dimensions(child.applied),
            screen,
        };
        self.send_input(Target(sid, wid, pid), &input)?;
        if detach {
            self.detach(id);
            frame.ended = self.ended.get(&id).cloned();
        }
        Ok(frame)
    }
    fn hook(&mut self, id: ClientId, wid: WindowId, input: &[u8]) -> bool {
        let Some(mut host) = self.hosts.remove(&id) else {
            return false;
        };
        let model = self.snapshot();
        if let Some(client) = self.state.clients.get_mut(&id) {
            client.copy_mode_req = None;
        }
        let surfaces = self.state.windows[&wid]
            .intention
            .ids()
            .into_iter()
            .map(|n| {
                let pid = PaneId(n);
                let screen = self.children[&pid].pty.screen();
                let terminal = screen.lock().unwrap_or_else(|e| e.into_inner());
                (pid, Arc::new(terminal.grid().clone()))
            })
            .collect();
        let result = catch_unwind(AssertUnwindSafe(|| {
            let pane = self.state.windows[&wid].active_pane;
            if !self.state.clients[&id].capabilities.read_only {
                host.clipboard(
                    pane,
                    self.state.options.value("set-clipboard") != "off",
                    self.runtime.writes.remove(&(id, pane)),
                );
            }
            if input.is_empty() {
                host.render(model, surfaces)
            } else {
                host.event(input, model, surfaces)
            }
        }));
        let Ok((commands, zones)) = result else {
            self.zones.remove(&id);
            let _ = catch_unwind(AssertUnwindSafe(|| drop(host)));
            return false;
        };
        self.hosts.insert(id, host);
        let caps = &self.state.clients[&id].capabilities;
        if caps.read_only || caps.ignore_size {
            return false;
        }
        self.zones.insert(id, zones);
        let mut changed = false;
        for command in commands {
            match command {
                BusCommand::TilePlacement { window, .. }
                | BusCommand::ToggleFloating { window, .. }
                | BusCommand::MinimizePane { window, .. }
                | BusCommand::RestoreLastMinimized { window }
                    if window != wid =>
                {
                    continue;
                }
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
            changed |= matches!(
                self.state.dispatch(command, Instant::now()),
                CommandResult::Ok
            );
        }
        changed
    }
}
