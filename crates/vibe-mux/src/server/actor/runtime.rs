#![deny(unsafe_code)]
use super::*;
use crate::term::Event;
#[derive(Default)]
pub(super) struct Runtime {
    pub(super) writes: BTreeMap<(ClientId, PaneId), String>,
    drain: Option<Instant>,
    seen_session: bool,
    seen_client: bool,
    output: BTreeMap<PaneId, (u64, Instant)>,
    pub(super) silent: std::collections::BTreeSet<PaneId>,
    pub(super) escape: BTreeMap<ClientId, (Instant, Target)>,
    pub(super) named: std::collections::BTreeSet<WindowId>,
}
impl Runtime {
    pub(super) fn forget(&mut self, p: PaneId) {
        self.writes.retain(|(_, pane), _| *pane != p);
        self.output.remove(&p);
        self.silent.remove(&p);
        self.escape.retain(|_, (_, t)| t.2 != p);
    }
}
impl Actor {
    pub(super) fn option(&self, t: Target, k: &str) -> &str {
        self.effective(t, k)
            .or_else(|| config::default_value(k))
            .unwrap_or("")
    }
    pub(super) fn window_option(&self, w: WindowId, k: &str) -> &str {
        self.cli
            .options
            .get(&w.to_string())
            .and_then(|values| values.get(k))
            .map(String::as_str)
            .unwrap_or_else(|| self.state.options.value(k))
    }
    pub(super) fn refresh_modes(&self) {
        for (&s, session) in &self.state.sessions {
            for l in &session.links {
                for p in self.state.windows[&l.window].intention.ids() {
                    self.apply_mode(s, l.window, PaneId(p))
                }
            }
        }
    }
    // Keep the canonical session clean: a selected window's overrides must not leak on switch.
    pub(super) fn snapshot(&self) -> Arc<ModelSnapshot> {
        let mut model = self.state.snapshot();
        for session in Arc::make_mut(&mut model).sessions.values_mut() {
            let Some(w) = session.active_window else {
                continue;
            };
            for scope in [
                w.to_string(),
                self.state.windows[&w].active_pane.to_string(),
            ] {
                if let Some(local) = self.cli.options.get(&scope) {
                    for (k, v) in local {
                        if config::default_value(k).is_some() {
                            session.options.update(k, Some(v), false);
                        }
                    }
                }
            }
        }
        model
    }
    pub(super) fn lifecycle(&mut self) {
        self.runtime.seen_session |= !self.state.sessions.is_empty();
        self.runtime.seen_client |= !self.state.clients.is_empty();
        let exiting = self.runtime.seen_session
            && self.state.sessions.is_empty()
            && self.state.options.value("exit-empty") == "on"
            || self.runtime.seen_client
                && self.state.clients.is_empty()
                && self.state.options.value("exit-unattached") == "on";
        // Let attached displays fetch their final closed-session frame before shutdown.
        if exiting {
            let started = self.runtime.drain.get_or_insert_with(Instant::now);
            self.cli.stop |= !self.ended.values().any(|e| e.closed)
                || started.elapsed() >= Duration::from_secs(1);
        } else {
            self.runtime.drain = None;
        }
    }
    pub(super) fn observe(&mut self) {
        let now = Instant::now();
        for (&p, child) in &self.children {
            let w = self.state.panes[&p].window;
            let activity = self.window_option(w, "monitor-activity") == "on";
            let silence = self
                .window_option(w, "monitor-silence")
                .parse::<u64>()
                .unwrap_or(0);
            let rename = self.window_option(w, "automatic-rename") == "on"
                && !self.runtime.named.contains(&w)
                && self.state.windows[&w].active_pane == p;
            let screen = child.pty.screen();
            let Ok(mut term) = screen.lock() else {
                continue;
            };
            let last = self.runtime.output.entry(p).or_insert((0, now));
            let changed = term.output_seq != last.0;
            let pane = self.state.panes.get_mut(&p).unwrap();
            let watching = self
                .state
                .clients
                .values()
                .any(|c| self.state.sessions[&c.session].active_window == Some(w));
            pane.activity = activity && !watching && (pane.activity || changed);
            if changed {
                *last = (term.output_seq, term.last_output_at.unwrap_or(now));
                if !term.title().is_empty() {
                    pane.title = term.title().to_owned();
                    if rename {
                        self.state.windows.get_mut(&w).unwrap().name = pane.title.clone();
                    }
                }
                let mut events: Vec<_> = term.host_events().map(|(_, _, e)| e).collect();
                events.extend(term.events());
                for event in events {
                    match event {
                        Event::Osc52(write)
                            if self.state.options.value("set-clipboard") != "off" =>
                        {
                            runtime::Runtime::publish(
                                &mut self.runtime.writes,
                                &self.state.clients,
                                &self.state.sessions,
                                w,
                                p,
                                &write.text,
                            );
                            if self.state.options.value("set-clipboard") != "on" {
                                continue;
                            }
                            // Child-controlled writes replace one per-pane slot, never grow the shelf without bound.
                            let name = format!("osc52-{p}");
                            self.cli.buffers.retain(|n| n != &name);
                            self.state
                                .paste_buffers
                                .insert(name.clone(), write.text.into_bytes());
                            self.cli.buffers.push(name);
                        }
                        Event::Bell => pane.bell = true,
                        _ => (),
                    }
                }
            }
            if silence > 0 && now.saturating_duration_since(last.1) >= Duration::from_secs(silence)
            {
                self.runtime.silent.insert(p);
            } else {
                self.runtime.silent.remove(&p);
            }
        }
    }
    pub(super) fn expire_escape(&mut self) {
        let now = Instant::now();
        let mut due = vec![];
        self.runtime.escape.retain(|_, (deadline, t)| {
            if now >= *deadline {
                due.push(*t);
                false
            } else {
                true
            }
        });
        for t in due {
            if self.state.panes.get(&t.2).is_some_and(|p| p.window == t.1) {
                let _ = self.send_input(t, b"\x1b");
            }
        }
    }
    pub(super) fn send_input(&mut self, t: Target, bytes: &[u8]) -> Result<(), String> {
        if bytes.is_empty() {
            return Ok(());
        }
        let Target(_, w, p) = t;
        if self
            .state
            .panes
            .get(&p)
            .is_some_and(|pane| pane.exit_code.is_some())
        {
            if matches!(
                self.effective(t, "remain-on-exit"),
                Some("key" | "failed-key")
            ) {
                self.remove(t);
                self.forget_pane(p);
            }
            return Ok(());
        }
        let sync = self.option(t, "synchronize-panes") == "on";
        self.children
            .get_mut(&p)
            .ok_or("unknown pane")?
            .input(bytes)?;
        if sync {
            for n in self.state.windows[&w].intention.ids() {
                let q = PaneId(n);
                if q != p && self.state.panes[&q].pid.is_some() {
                    self.children.get_mut(&q).unwrap().input(bytes)?;
                }
            }
        }
        Ok(())
    }
    pub(super) fn route(
        &mut self,
        id: ClientId,
        t: Target,
        input: &mut Vec<u8>,
    ) -> Result<PaneId, String> {
        let Target(_, w, p) = t;
        if !input.is_empty() {
            if let Some((_, old)) = self.runtime.escape.remove(&id) {
                if old.2 == p
                    && !matches!(input.as_slice(), b"\x1b[I" | b"\x1b[O")
                    && !input.starts_with(b"\x1b[<")
                {
                    input.insert(0, 27)
                } else if self
                    .state
                    .panes
                    .get(&old.2)
                    .is_some_and(|p| p.window == old.1)
                {
                    self.send_input(old, b"\x1b")?;
                }
            } else if input == b"\x1b" {
                let ms = self.state.options.number("escape-time");
                if ms > 0 {
                    self.runtime
                        .escape
                        .insert(id, (Instant::now() + Duration::from_millis(ms), t));
                    input.clear();
                }
            }
        }
        if matches!(input.as_slice(), b"\x1b[I" | b"\x1b[O")
            && (self.state.options.value("focus-events") != "on"
                || !self.children[&p]
                    .pty
                    .screen()
                    .lock()
                    .map_err(|_| "terminal lock")?
                    .modes()
                    .focus_events)
        {
            input.clear();
        }
        if input.starts_with(b"\x1b[<") {
            if self.option(t, "mouse") != "on" {
                input.clear();
            } else if self.option(t, "focus-follows-mouse") == "on"
                && let Some((x, y)) = motion(input)
                && let Some((&q, _)) = self
                    .rects(w)
                    .iter()
                    .find(|(_, r)| x >= r.x && y >= r.y && x - r.x < r.width && y - r.y < r.height)
            {
                self.focus(w, q, false);
                return Ok(q);
            }
        }
        Ok(p)
    }
}
fn motion(input: &[u8]) -> Option<(u16, u16)> {
    let mut fields = std::str::from_utf8(&input[3..])
        .ok()?
        .strip_suffix('M')?
        .split(';');
    if fields.next()?.parse::<u16>().ok()? & 32 == 0 {
        return None;
    }
    Some((
        fields.next()?.parse::<u16>().ok()?.checked_sub(1)?,
        fields.next()?.parse::<u16>().ok()?.checked_sub(1)?,
    ))
}
