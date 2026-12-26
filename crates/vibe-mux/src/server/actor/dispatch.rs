#![deny(unsafe_code)]
use super::*;
use crate::bus::{
    parser,
    target::{Selector as S, Target as T},
};
use std::path::PathBuf;
pub(super) type Reply = Result<String, String>;
#[derive(Default)]
pub(super) struct Cli {
    pub path: PathBuf,
    pub stop: bool,
    pub session: u64,
    pub window: u64,
    pub pane: u64,
    pub current: Option<SessionId>,
    pub previous: BTreeMap<SessionId, WindowId>,
    pub last: BTreeMap<WindowId, PaneId>,
    pub options: BTreeMap<String, BTreeMap<String, String>>,
    pub env: BTreeMap<Option<SessionId>, BTreeMap<String, String>>,
    pub buffers: Vec<String>,
    pub sequence: u64,
    pub commands: BTreeMap<PaneId, Vec<String>>,
}
impl Cli {
    pub fn new(path: &Path, n: u64) -> Self {
        let next = if n == 0 { 0 } else { n + 1 };
        Self {
            path: path.into(),
            session: next,
            window: next,
            pane: next,
            ..Default::default()
        }
    }
}
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Level {
    Session,
    Window,
    Pane,
}
#[derive(Clone, Copy)]
pub(in crate::server) struct Target(pub SessionId, pub WindowId, pub PaneId);
impl Actor {
    pub(super) fn execute(&mut self, id: ClientId, script: &str) -> Reply {
        let mut text = String::new();
        for c in parser::parse(script)?.commands {
            let name = c.spec.name;
            let viewer = self
                .state
                .clients
                .get(&id)
                .is_some_and(|x| x.capabilities.read_only);
            if viewer && name == "refresh-client" {
                continue;
            }
            if viewer
                && !(name == "detach-client"
                    && !c.has('a')
                    && c.value('s').is_none()
                    && c.value('t').is_none())
                && !name.starts_with("list-")
                && !name.starts_with("show-")
                && !matches!(name, "display-message" | "has-session" | "copy-mode")
            {
                return Err("view only".into());
            }
            let result = match name {
                "copy-mode" => {
                    let Target(s, w, p) = self.resolve(id, c.value('t'), Level::Pane)?;
                    // A standalone command has no display: prefer the size owner,
                    // then the first attached display in the target session.
                    let owner = self.state.windows[&w].sizing().owner();
                    let attached = self.state.clients.contains_key(&id);
                    let target = self
                        .state
                        .clients
                        .iter()
                        .filter(|(cid, client)| {
                            client.session == s
                                && if attached {
                                    **cid == id
                                } else {
                                    client.capabilities.is_ui_client
                                }
                        })
                        .min_by_key(|(cid, _)| Some(**cid) != owner)
                        .map(|(&cid, _)| cid);
                    if let Some(client) = target.and_then(|cid| self.state.clients.get_mut(&cid)) {
                        client.copy_mode_req = Some((p, !c.has('q')));
                    }
                    Ok(String::new())
                }
                "toggle-fixed-size" | "toggle-floating" | "minimize-window" | "restore-window" => {
                    let Target(_, window, pane) = self.resolve(id, c.value('t'), Level::Pane)?;
                    let command = match name {
                        "toggle-fixed-size" => {
                            let r = *self.rects(window).get(&pane).ok_or("no space")?;
                            BusCommand::ToggleFixedSize {
                                window,
                                pane,
                                size: crate::wm::Size {
                                    cols: r.width,
                                    rows: r.height,
                                },
                            }
                        }
                        "toggle-floating" => BusCommand::ToggleFloating { window, pane },
                        "minimize-window" => BusCommand::MinimizePane { window, pane },
                        _ => BusCommand::RestoreLastMinimized { window },
                    };
                    if let CommandResult::Error(e) = self.state.dispatch(command, Instant::now()) {
                        return Err(e);
                    }
                    self.tick(true)?;
                    Ok(String::new())
                }
                "start-server" => Ok(String::new()),
                "kill-server" => {
                    if let Ok(s) = self.sid(id, None) {
                        self.save_session(s);
                    }
                    self.cli.stop = true;
                    break;
                }
                "new-session" | "new-window" | "kill-session" | "kill-window"
                | "rename-session" | "rename-window" | "has-session" | "select-window"
                | "last-window" | "next-window" | "previous-window" | "move-window"
                | "swap-window" | "resize-window" | "select-layout" => self.windows(id, &c),
                "attach-session" | "switch-client" | "refresh-client" | "detach-client" => {
                    self.clients(id, &c)
                }
                "list-sessions" | "list-windows" | "list-clients" | "list-panes"
                | "display-message" | "display-panes" => self.list(id, &c),
                "set-option" | "show-options" | "set-environment" | "show-environment"
                | "list-keys" => self.settings(id, &c),
                "set-buffer" | "show-buffer" | "paste-buffer" | "delete-buffer"
                | "list-buffers" | "capture-pane" | "send-keys" | "send-prefix" => {
                    self.io_command(id, &c)
                }
                _ => self.panes(id, &c),
            }?;
            text.push_str(&result);
            if matches!(
                name,
                "new-session"
                    | "new-window"
                    | "split-window"
                    | "respawn-pane"
                    | "join-pane"
                    | "break-pane"
                    | "swap-pane"
                    | "set-option"
            ) {
                self.refresh_exit_policy();
            }
            if matches!(
                name,
                "resize-pane"
                    | "resize-window"
                    | "split-window"
                    | "swap-pane"
                    | "join-pane"
                    | "break-pane"
                    | "kill-pane"
                    | "select-layout"
                    | "rotate-window"
                    | "select-pane"
                    | "last-pane"
                    | "set-option"
            ) {
                self.resize_children(true)?;
            } else if matches!(
                name,
                "new-session"
                    | "new-window"
                    | "kill-session"
                    | "kill-window"
                    | "select-window"
                    | "last-window"
                    | "next-window"
                    | "previous-window"
                    | "move-window"
                    | "swap-window"
                    | "attach-session"
                    | "switch-client"
                    | "detach-client"
            ) {
                self.resize_children(false)?;
            }
        }
        Ok(text)
    }
    pub fn sid(&self, id: ClientId, name: Option<&str>) -> Result<SessionId, String> {
        if let Some(name) = name.filter(|s| !s.is_empty()) {
            let key = name.trim_start_matches('=');
            return self
                .state
                .sessions
                .iter()
                .find(|(s, x)| s.to_string() == key || x.name == key)
                .map(|(&s, _)| s)
                .ok_or_else(|| format!("unknown session {name}"));
        }
        self.state
            .clients
            .get(&id)
            .map(|c| c.session)
            .or(self.cli.current)
            .filter(|s| self.state.sessions.contains_key(s))
            .or_else(|| self.state.sessions.keys().next_back().copied())
            .ok_or("no session".into())
    }
    pub(super) fn resolve(
        &self,
        id: ClientId,
        arg: Option<&str>,
        level: Level,
    ) -> Result<Target, String> {
        let mut sid = self.sid(id, None)?;
        let (win, pane) = match arg.map(str::parse::<T>).transpose()? {
            None => (None, None),
            Some(T::Qualified {
                session,
                window,
                pane,
            }) => {
                if session.is_some() {
                    sid = self.sid(id, arg.unwrap().split(':').next())?;
                }
                (window, pane)
            }
            Some(T::Bare(S::Marked)) => {
                let (s, w, p) = self.state.marked_pane.ok_or("no marked pane")?;
                if !self
                    .state
                    .sessions
                    .get(&s)
                    .is_some_and(|session| session.links.iter().any(|l| l.window == w))
                    || !self
                        .state
                        .panes
                        .get(&p)
                        .is_some_and(|pane| pane.window == w)
                {
                    return Err("no marked pane".into());
                }
                return Ok(Target(s, w, p));
            }
            Some(T::Bare(S::Pane(p))) => {
                let w = self.state.panes.get(&p).ok_or("unknown pane")?.window;
                (Some(S::Window(w)), Some(S::Pane(p)))
            }
            Some(T::Bare(S::Window(w))) => (Some(S::Window(w)), None),
            Some(T::Bare(s)) if level == Level::Session || matches!(s, S::Session(_)) => {
                sid = self.sid(id, arg)?;
                (None, None)
            }
            Some(T::Bare(s)) if level == Level::Pane && !matches!(s, S::Name(_) | S::Exact(_)) => {
                (None, Some(s))
            }
            Some(T::Bare(s)) => {
                if matches!(s, S::Name(_) | S::Exact(_))
                    && let Ok(found) = self.sid(id, arg)
                {
                    sid = found;
                    (None, None)
                } else {
                    (Some(s), None)
                }
            }
        };
        if let Some(S::Window(w)) = win
            && !arg.unwrap_or_default().contains(':')
        {
            sid = *self
                .state
                .sessions
                .iter()
                .find(|(_, s)| s.links.iter().any(|l| l.window == w))
                .ok_or("unknown window")?
                .0;
        }
        let s = &self.state.sessions[&sid];
        let active = s.active_window.ok_or("empty session")?;
        let w = match win {
            None => active,
            Some(S::Last) => *self.cli.previous.get(&sid).ok_or("no previous window")?,
            Some(S::Next | S::Previous) => self.adjacent(sid, matches!(win, Some(S::Next))),
            Some(k) => {
                s.links
                    .iter()
                    .find(|l| match &k {
                        S::Window(w) => l.window == *w,
                        S::Index(i) => l.index as u64 == *i,
                        S::Name(n) | S::Exact(n) => self.state.windows[&l.window].name == *n,
                        _ => false,
                    })
                    .ok_or("unknown window")?
                    .window
            }
        };
        let window = self.state.windows.get(&w).ok_or("unknown window")?;
        let ids = window.intention.ids();
        let a = window.active_pane;
        let p = match pane {
            None => a,
            Some(S::Marked) => {
                self.state
                    .marked_pane
                    .filter(|&(s, v, p)| s == sid && v == w && ids.contains(&p.0))
                    .ok_or("no marked pane")?
                    .2
            }
            Some(S::Pane(p)) if ids.contains(&p.0) => p,
            Some(S::Index(i)) => PaneId(
                *ids.get(usize::try_from(i).map_err(|_| "index")?)
                    .ok_or("unknown pane")?,
            ),
            Some(S::Last) => *self
                .cli
                .last
                .get(&w)
                .filter(|p| ids.contains(&p.0))
                .ok_or("no last pane")?,
            Some(S::Next | S::Previous) => {
                let i = ids.iter().position(|v| *v == a.0).ok_or("no pane")?;
                PaneId(
                    ids[(i + if matches!(pane, Some(S::Next)) {
                        1
                    } else {
                        ids.len() - 1
                    }) % ids.len()],
                )
            }
            Some(k @ (S::Top | S::Bottom | S::Left | S::Right)) => {
                self.rects(w)
                    .into_iter()
                    .min_by_key(|(_, r)| match k {
                        S::Top => r.y,
                        S::Bottom => u16::MAX - r.y - r.height,
                        S::Left => r.x,
                        _ => u16::MAX - r.x - r.width,
                    })
                    .ok_or("no pane")?
                    .0
            }
            _ => return Err("unknown pane".into()),
        };
        Ok(Target(sid, w, p))
    }
    fn clients(&mut self, id: ClientId, c: &Command) -> Reply {
        let name = c.spec.name;
        let label = match name {
            "switch-client" => c.value('c'),
            "attach-session" => None,
            _ => c.value('t'),
        };
        let client = if let Some(label) = label {
            *self
                .state
                .clients
                .iter()
                .find(|(i, x)| i.to_string() == label || x.capabilities.label == label)
                .ok_or("unknown client")?
                .0
        } else {
            id
        };
        if name == "detach-client" {
            let session = c.value('s').map(|n| self.sid(id, Some(n))).transpose()?;
            let victims: Vec<_> = self
                .state
                .clients
                .iter()
                .filter_map(|(&other, x)| {
                    let selected = if c.has('a') {
                        other != client
                    } else {
                        session.is_some() || other == client
                    };
                    (selected && session.is_none_or(|s| s == x.session)).then_some(other)
                })
                .collect();
            for victim in victims {
                self.detach(victim);
            }
            return Ok(String::new());
        }
        if name == "refresh-client" {
            let x = self.state.clients.get_mut(&client).ok_or("not attached")?;
            if x.capabilities.read_only {
                return Ok(String::new());
            }
            if let Some(raw) = c.value('C') {
                let (a, b) = raw.split_once('x').ok_or("size")?;
                x.capabilities.size = size([
                    a.parse().map_err(|_| "width")?,
                    b.parse().map_err(|_| "height")?,
                    0,
                    0,
                ])?;
            }
            let w = self.state.sessions[&x.session].active_window.unwrap();
            self.state.windows.get_mut(&w).unwrap().update_size(
                client,
                &x.capabilities,
                Action::Take,
                Instant::now(),
            );
            self.tick(true)?;
        } else {
            let Target(s, w, _) = self.resolve(client, c.value('t'), Level::Session)?;
            let d = self.state.windows[&w].sizing().size();
            let mut caps = self
                .state
                .clients
                .get(&client)
                .map(|x| x.capabilities.clone())
                .unwrap_or(ClientCapabilities {
                    size: TermSize::cells(d.cols, d.rows),
                    tier_t3: true,
                    read_only: false,
                    ignore_size: false,
                    is_ui_client: true,
                    label: client.to_string(),
                });
            if c.has('r') {
                caps.read_only = true;
                caps.ignore_size = true;
            }
            self.focus_window(s, w);
            self.state.attach(client, s, caps.clone());
            self.ended.remove(&client);
            self.state.windows.get_mut(&w).unwrap().update_size(
                client,
                &caps,
                Action::Enter,
                Instant::now(),
            );
            if !self.hosts.contains_key(&client)
                && let Ok(host) = catch_unwind(AssertUnwindSafe(|| self.factory.create(client)))
            {
                self.hosts.insert(client, host);
            }
        }
        Ok(String::new())
    }
    pub fn detach_session(&mut self, s: SessionId) {
        for id in self
            .state
            .clients
            .iter()
            .filter_map(|(&i, x)| (x.session == s).then_some(i))
            .collect::<Vec<_>>()
        {
            self.ended.insert(
                id,
                ClientEnd {
                    session: self.state.sessions[&s].name.clone(),
                    closed: true,
                },
            );
            self.detach(id)
        }
    }
}
