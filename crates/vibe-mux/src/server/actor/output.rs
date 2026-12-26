#![deny(unsafe_code)]
use super::*;
use crate::bus::formats::FormatContext;
impl Actor {
    fn format(&self, id: ClientId, t @ Target(s, w, p): Target, f: &str) -> String {
        let mut ctx = FormatContext::from_snapshot(&self.state.snapshot(), s, w, p, Some(id));
        let win = &self.state.windows[&w];
        ctx.set(
            "window_activity_flag",
            u8::from(
                win.intention
                    .ids()
                    .iter()
                    .any(|p| self.state.panes[&PaneId(*p)].activity),
            ),
        );
        ctx.set(
            "window_silence_flag",
            u8::from(
                win.intention
                    .ids()
                    .iter()
                    .any(|p| self.runtime.silent.contains(&PaneId(*p))),
            ),
        );
        let area = self.area(w);
        ctx.set("window_width", area.width);
        ctx.set("window_height", area.height);
        ctx.set(
            "window_zoomed_flag",
            u8::from(win.intention.zoomed.is_some()),
        );
        ctx.set(
            "pane_dead_status",
            self.state.panes[&p]
                .exit_code
                .map(|c| c.to_string())
                .unwrap_or_default(),
        );
        ctx.set("pane_dead", u8::from(self.state.panes[&p].pid.is_none()));
        if let Some(i) = win.intention.ids().iter().position(|&n| n == p.0) {
            ctx.set("pane_index", i)
        }
        if let Some(r) = self.rects(w).get(&p) {
            ctx.set("pane_width", r.width);
            ctx.set("pane_height", r.height);
            ctx.set("pane_left", r.x);
            ctx.set("pane_top", r.y);
            ctx.set("pane_right", r.x + r.width - 1);
            ctx.set("pane_bottom", r.y + r.height - 1)
        }
        for scope in [String::new(), s.to_string(), w.to_string(), p.to_string()] {
            if let Some(values) = self.cli.options.get(&scope) {
                for (key, v) in values {
                    ctx.set(key, v)
                }
            }
        }
        if let Some(cmd) = self.cli.commands.get(&t.2) {
            ctx.set("pane_start_command", cmd.join(" "));
            if let Some(first) = cmd.first() {
                ctx.set(
                    "pane_current_command",
                    first.split_whitespace().next().unwrap_or(""),
                );
            }
        }
        ctx.expand(f)
    }
    pub fn print_new(&self, id: ClientId, c: &Command, t: Target, default: &str) -> Reply {
        Ok(if c.has('P') {
            self.format(id, t, c.value('F').unwrap_or(default)) + "\n"
        } else {
            String::new()
        })
    }
    pub fn list(&self, id: ClientId, c: &Command) -> Reply {
        let mut text = String::new();
        let name = c.spec.name;
        let f = c.value('F');
        if name == "display-message" {
            let t = self.resolve(id, c.value('t'), Level::Pane)?;
            let mut result = self.format(
                id,
                t,
                f.or_else(|| c.args.first().map(String::as_str))
                    .unwrap_or("[#{session_name}] #{window_index}:#{window_name}.#{pane_index}"),
            );
            if !c.has('N') {
                result.push('\n')
            }
            return Ok(result);
        }
        if name == "list-clients" {
            for (&i, x) in &self.state.clients {
                let s = x.session;
                if c.value('t').is_some() && s != self.sid(id, c.value('t'))? {
                    continue;
                }
                let w = self.state.sessions[&s].active_window.unwrap();
                text.push_str(&self.format(
                    i,
                    Target(s, w, self.state.windows[&w].active_pane),
                    f.unwrap_or(
                        "#{client_name}: #{session_name} [#{client_width}x#{client_height}]",
                    ),
                ));
                text.push('\n')
            }
            return Ok(text);
        }
        let panes = matches!(name, "list-panes" | "display-panes");
        let filter = if name == "list-sessions" || c.has('a') {
            None
        } else {
            Some(self.resolve(
                id,
                c.value('t'),
                if panes && !c.has('s') {
                    Level::Window
                } else {
                    Level::Session
                },
            )?)
        };
        let mut sessions: Vec<_> = self.state.sessions.iter().collect();
        sessions.sort_by_key(|(_, x)| &x.name);
        for (&s, x) in sessions {
            if filter.is_some_and(|t| t.0 != s) {
                continue;
            }
            for link in &x.links {
                let w = link.window;
                let win = &self.state.windows[&w];
                if name == "list-sessions" && x.active_window != Some(w)
                    || panes && !c.has('s') && filter.is_some_and(|t| t.1 != w)
                {
                    continue;
                }
                let default = match name {
                    "list-sessions" => "#{session_name}: #{session_windows} windows",
                    "list-windows" => {
                        "#{window_index}: #{window_name} (#{window_panes} panes) [#{window_width}x#{window_height}]"
                    }
                    "display-panes" => "#{pane_index}: #{pane_id}",
                    _ => "#{pane_index}: [#{pane_width}x#{pane_height}] #{pane_id}",
                };
                let ids = if panes {
                    win.intention.ids()
                } else {
                    vec![win.active_pane.0]
                };
                for p in ids {
                    text.push_str(&self.format(id, Target(s, w, PaneId(p)), f.unwrap_or(default)));
                    text.push('\n')
                }
            }
        }
        Ok(text)
    }
}

impl runtime::Runtime {
    // One bounded, non-replayable write per attached viewer and pane.
    pub(super) fn publish(
        writes: &mut BTreeMap<(ClientId, PaneId), String>,
        clients: &BTreeMap<ClientId, crate::model::Client>,
        sessions: &BTreeMap<SessionId, crate::model::Session>,
        w: WindowId,
        p: PaneId,
        text: &str,
    ) {
        if let Ok(sequence) = crate::clipboard::text::osc52(text, false) {
            for (&id, client) in clients {
                if !client.capabilities.read_only
                    && sessions[&client.session].active_window == Some(w)
                {
                    writes.entry((id, p)).or_insert_with(|| sequence.clone());
                }
            }
        }
    }
}
