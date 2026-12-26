#![deny(unsafe_code)]
use super::*;
impl Actor {
    pub fn spawn_pane(
        &mut self,
        Target(s, w, p): Target,
        c: &Command,
        d: Size,
    ) -> Result<(), String> {
        let args = if c.spec.name == "respawn-pane" && c.args.is_empty() {
            self.cli.commands.get(&p).cloned().unwrap_or_default()
        } else {
            c.args.clone()
        };
        #[cfg(unix)]
        let (shell, flag) = ("/bin/sh".to_string(), "-c");
        #[cfg(windows)]
        let (shell, flag) = (
            std::env::var("COMSPEC")
                .ok()
                .filter(|s| Path::new(s).is_absolute())
                .unwrap_or_else(|| {
                    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
                    format!(r"{root}\System32\cmd.exe")
                }),
            "/C",
        );
        let (program, argv) = match &args[..] {
            [] => (shell, vec![]),
            [line] => (shell, vec![flag.into(), line.clone()]),
            [cmd, rest @ ..] => (cmd.clone(), rest.to_vec()),
        };
        let cwd = if let Some(path) = c.value('c') {
            path.into()
        } else if let Some(old) = self.state.panes.get(&p) {
            old.cwd.clone()
        } else {
            std::env::current_dir().map_err(|e| e.to_string())?
        };
        let mut env = self.cli.env.get(&None).cloned().unwrap_or_default();
        if let Some(local) = self.cli.env.get(&Some(s)) {
            env.extend(local.clone())
        }
        for (_, v) in c.flags.iter().filter(|(k, _)| *k == 'e') {
            if let Some((k, v)) = v.as_deref().and_then(|x| x.split_once('=')) {
                env.insert(k.into(), v.into());
            }
        }
        let spec = PtyCommandSpec {
            program,
            args: argv,
            cwd: cwd.clone(),
            env,
            allow: Some(
                [
                    "HOME",
                    "PATH",
                    "USER",
                    "SystemRoot",
                    "TEMP",
                    "TMP",
                    "COMSPEC",
                    "USERPROFILE",
                ]
                .map(String::from)
                .to_vec(),
            ),
        };
        let child = Child::spawn(
            &self.cli.path,
            s,
            p,
            spec,
            d,
            self.option(Target(s, w, p), "history-limit")
                .parse()
                .unwrap(),
        )
        .map_err(|e| e.to_string())?;
        let mut pane = Pane::new(w);
        pane.pid = Some(child.pty.pid());
        pane.cwd = cwd;
        self.state.scheduler.forget(p);
        self.state.panes.insert(p, pane);
        self.children.insert(p, child);
        self.cli.commands.insert(p, args);
        self.apply_mode(s, w, p);
        Ok(())
    }
    pub fn focus_window(&mut self, s: SessionId, w: WindowId) {
        let session = self.state.sessions.get_mut(&s).unwrap();
        if let Some(old) = session.active_window.replace(w)
            && old != w
        {
            self.cli.previous.insert(s, old);
        }
    }
    pub fn adjacent(&self, s: SessionId, next: bool) -> WindowId {
        let session = &self.state.sessions[&s];
        let n = session.links.len();
        let i = session
            .links
            .iter()
            .position(|l| Some(l.window) == session.active_window)
            .unwrap();
        session.links[(i + if next { 1 } else { n - 1 }) % n].window
    }
    pub fn destination(&self, id: ClientId, c: &Command) -> Result<(SessionId, u32), String> {
        let raw = c.value('t').unwrap_or("");
        let (name, index) = raw.split_once(':').unwrap_or(("", raw));
        let s = self.sid(id, Some(name))?;
        let session = &self.state.sessions[&s];
        let mut i = session.options.base_index();
        if !index.is_empty() {
            i = index.parse().map_err(|_| "invalid index")?;
            if session.links.iter().any(|l| l.index == i) {
                return Err("index occupied".into());
            }
        } else {
            while session.links.iter().any(|l| l.index == i) {
                i = i.checked_add(1).ok_or("index overflow")?;
            }
        }
        Ok((s, i))
    }
    pub fn link(&mut self, s: SessionId, w: WindowId, index: u32, detached: bool) {
        let x = self.state.sessions.get_mut(&s).unwrap();
        x.links.push(WindowLink { index, window: w });
        x.links.sort_by_key(|l| l.index);
        if !detached || x.active_window.is_none() {
            self.focus_window(s, w)
        }
    }
    pub fn add_window(&mut self, t: Target, index: u32, c: &Command) {
        let Target(s, w, p) = t;
        let mut opts = self.state.sessions[&s].options.clone();
        if let Some(old) = self.state.sessions[&s].active_window {
            opts.default_size = self.state.windows[&old].sizing().size()
        }
        let name = c
            .value('n')
            .or_else(|| c.args.first().and_then(|s| s.split_whitespace().next()))
            .unwrap_or(if cfg!(windows) { "cmd" } else { "sh" });
        let intention = ArrangementIntention::new(DesktopIntention::Tiled(SplitNode::Leaf(p.0)));
        self.state
            .windows
            .insert(w, Window::new(name.into(), intention, p, &opts));
        if c.value('n').is_some() {
            self.runtime.named.insert(w);
        }
        self.cli.window += 1;
        self.link(s, w, index, c.has('d'));
    }
    pub fn forget_pane(&mut self, p: PaneId) {
        self.runtime.forget(p);
        self.state.scheduler.forget(p);
        self.children.remove(&p);
        if self.state.marked_pane.is_some_and(|(_, _, pane)| pane == p) {
            self.state.marked_pane = None;
        }
        self.state.panes.remove(&p);
        self.cli.commands.remove(&p);
        self.cli.options.remove(&p.to_string());
    }
    pub fn unlink(&mut self, s: SessionId, w: WindowId) {
        let session = self.state.sessions.get_mut(&s).unwrap();
        session.links.retain(|l| l.window != w);
        let last = self.cli.previous.remove(&s);
        if session.active_window == Some(w) {
            session.active_window = last
                .filter(|x| session.links.iter().any(|l| l.window == *x))
                .or_else(|| session.links.first().map(|l| l.window));
        }
        if session.links.is_empty() {
            self.detach_session(s);
            self.state.sessions.remove(&s);
            self.cli.options.remove(&s.to_string());
            self.cli.env.remove(&Some(s));
        }
    }
    pub fn drop_window(&mut self, s: SessionId, w: WindowId) {
        self.unlink(s, w);
        self.runtime.named.remove(&w);
        self.cli.last.remove(&w);
        self.cli.options.remove(&w.to_string());
        self.state.windows.remove(&w);
        self.state.scheduler.forget_window(w);
    }
    fn kill_window(&mut self, s: SessionId, w: WindowId) {
        for p in self.state.windows[&w].intention.ids() {
            self.forget_pane(PaneId(p))
        }
        self.drop_window(s, w)
    }
    fn create(&mut self, id: ClientId, c: &Command) -> Reply {
        let new = c.spec.name == "new-session";
        let (s, index, d, name) = if new {
            let s = SessionId(self.cli.session);
            let name = c
                .value('s')
                .map(String::from)
                .unwrap_or_else(|| s.0.to_string());
            if name.is_empty()
                || name.contains([':', '.'])
                || self.state.sessions.values().any(|x| x.name == name)
            {
                return Err("invalid or duplicate session".into());
            }
            let mut opts = self.state.options.clone();
            if let Some(size) = self
                .cli
                .options
                .get(&s.to_string())
                .and_then(|o| o.get("default-size"))
            {
                opts.update("default-size", Some(size), false);
            }
            (
                s,
                self.state.options.base_index(),
                dimensions_for(c, opts.default_size)?,
                name,
            )
        } else {
            let (s, index) = self.destination(id, c)?;
            let w = self.state.sessions[&s].active_window.unwrap();
            (
                s,
                index,
                self.state.windows[&w].sizing().size(),
                String::new(),
            )
        };
        let t = Target(s, WindowId(self.cli.window), PaneId(self.cli.pane));
        self.spawn_pane(t, c, d)?;
        self.cli.pane += 1;
        if new {
            self.state.create_session(s, name, false);
            let options = &mut self.state.sessions.get_mut(&s).unwrap().options;
            if let Some(local) = self.cli.options.get(&s.to_string()) {
                for (k, v) in local {
                    options.update(k, Some(v), false);
                }
            }
            options.default_size = d;
            self.cli.session += 1;
            self.cli.current = Some(s);
        }
        self.add_window(t, index, c);
        if new && !c.has('d') {
            self.clients_attach(id, s, d)?;
        }
        self.print_new(
            id,
            c,
            t,
            if new {
                "#{session_name}:"
            } else {
                "#{session_name}:#{window_index}"
            },
        )
    }
    fn clients_attach(&mut self, id: ClientId, s: SessionId, d: Size) -> Result<(), String> {
        self.detach(id);
        self.handle(
            id,
            Request::Attach {
                session: s.0,
                size: [d.cols, d.rows, 0, 0],
                read_only: false,
                ignore_size: false,
                tier_t3: true,
                is_ui_client: true,
                label: id.to_string(),
            },
        )?;
        Ok(())
    }
    pub fn windows(&mut self, id: ClientId, c: &Command) -> Reply {
        let name = c.spec.name;
        if matches!(name, "new-session" | "new-window") {
            return self.create(id, c);
        }
        let level = if name.ends_with("session") {
            Level::Session
        } else {
            Level::Window
        };
        let key = if matches!(name, "move-window" | "swap-window") {
            's'
        } else {
            't'
        };
        let Target(s, w, _) = self.resolve(id, c.value(key), level)?;
        match name {
            "has-session" => (),
            "kill-session" => {
                for l in self.state.sessions[&s].links.clone() {
                    self.kill_window(s, l.window)
                }
            }
            "kill-window" => self.kill_window(s, w),
            "rename-session" => {
                let n = c.args.first().ok_or("name")?;
                if n.is_empty()
                    || n.contains([':', '.'])
                    || self.state.sessions.values().any(|x| x.name == *n)
                {
                    return Err("invalid or duplicate name".into());
                }
                self.state.sessions.get_mut(&s).unwrap().name = n.clone()
            }
            "rename-window" => {
                self.runtime.named.insert(w);
                self.state.windows.get_mut(&w).unwrap().name = c.args.first().ok_or("name")?.clone()
            }
            "select-window" => self.focus_window(s, w),
            "next-window" | "previous-window" => {
                self.focus_window(s, self.adjacent(s, name == "next-window"))
            }
            "last-window" => {
                self.focus_window(s, *self.cli.previous.get(&s).ok_or("no last window")?)
            }
            "resize-window" => {
                let d = dimensions_for(c, self.state.windows[&w].sizing().size())?;
                self.state.dispatch(
                    BusCommand::ResizeWindow { window: w, size: d },
                    Instant::now(),
                );
            }
            "select-layout" => self.layout(w, c.args.first().ok_or("layout")?)?,
            "move-window" => {
                let (dest, i) = self.destination(id, c)?;
                if dest == s {
                    let x = self.state.sessions.get_mut(&s).unwrap();
                    x.links.iter_mut().find(|l| l.window == w).unwrap().index = i;
                    x.links.sort_by_key(|l| l.index)
                } else {
                    self.unlink(s, w);
                    self.link(dest, w, i, c.has('d'))
                }
            }
            "swap-window" => {
                let Target(b, v, _) = self.resolve(id, c.value('t'), Level::Window)?;
                for sid in [s, b] {
                    let x = self.state.sessions.get_mut(&sid).unwrap();
                    for l in &mut x.links {
                        if l.window == w {
                            l.window = v
                        } else if l.window == v {
                            l.window = w
                        }
                    }
                    if s == b {
                        break;
                    }
                    if x.active_window == Some(w) {
                        x.active_window = Some(v)
                    } else if x.active_window == Some(v) {
                        x.active_window = Some(w)
                    }
                    self.cli.previous.remove(&sid);
                }
                if !c.has('d') {
                    self.focus_window(b, w)
                }
            }
            _ => return Err("window command".into()),
        }
        Ok(String::new())
    }
}
fn dimensions_for(c: &Command, d: Size) -> Result<Size, String> {
    let get = |k, default| {
        c.value(k)
            .map(str::parse)
            .transpose()
            .map(|x| x.unwrap_or(default))
            .map_err(|_| "invalid size")
    };
    let s = size([get('x', d.cols)?, get('y', d.rows)?, 0, 0])?;
    Ok(Size {
        cols: s.cols,
        rows: s.rows,
    })
}
