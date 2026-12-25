#![deny(unsafe_code)]
use super::*;
use crate::{model::DesktopSizePolicy, term};
impl Actor {
    pub(super) fn refresh_exit_policy(&mut self) {
        for (&sid, session) in &self.state.sessions {
            for link in &session.links {
                for id in self.state.windows[&link.window].intention.ids() {
                    let p = PaneId(id);
                    let keep =
                        self.effective(Target(sid, link.window, p), "remain-on-exit") == Some("on");
                    self.state.panes.get_mut(&p).unwrap().keep_on_exit = keep;
                }
            }
        }
    }
    pub fn effective(&self, Target(s, w, p): Target, key: &str) -> Option<&str> {
        [p.to_string(), w.to_string(), s.to_string(), String::new()]
            .iter()
            .find_map(|scope| self.cli.options.get(scope)?.get(key).map(String::as_str))
    }
    pub fn apply_mode(&self, s: SessionId, w: WindowId, p: PaneId) {
        let mode = match self.effective(Target(s, w, p), "allow-passthrough") {
            Some("all") => term::AllowPassthrough::All,
            Some("on") => term::AllowPassthrough::On,
            _ => term::AllowPassthrough::Off,
        };
        if let Ok(mut terminal) = self.children[&p].pty.screen().lock() {
            terminal.set_allow_passthrough(mode)
        }
    }
    pub fn settings(&mut self, id: ClientId, c: &Command) -> Reply {
        if c.spec.name == "list-keys" {
            return Ok(
                "bind-key -T prefix C-b send-prefix\nbind-key -T prefix r refresh-client\n".into(),
            );
        }
        let key = c.args.first();
        let val = c.args.get(1);
        let mut text = String::new();
        if c.spec.name.ends_with("environment") {
            let sid = if c.has('g') {
                None
            } else {
                Some(self.sid(id, c.value('t'))?)
            };
            let vars = self.cli.env.entry(sid).or_default();
            if c.spec.name == "set-environment" {
                let k = key.ok_or("variable")?;
                if k.is_empty() || k.contains(['=', '\0']) {
                    return Err("invalid variable".into());
                }
                if c.has('u') || c.has('r') {
                    vars.remove(k);
                } else {
                    vars.insert(k.clone(), val.ok_or("value")?.clone());
                }
            } else {
                for (k, v) in vars {
                    if key.is_none_or(|x| x == k) {
                        text.push_str(&format!("{k}={v}\n"))
                    }
                }
                if key.is_some() && text.is_empty() {
                    return Err("unknown variable".into());
                }
            }
            return Ok(text);
        }
        let k = key.map_or("", String::as_str);
        let window = c.has('w')
            || matches!(
                k,
                "remain-on-exit" | "pane-border-status" | "window-size" | "allow-passthrough"
            );
        let target = if c.has('g') {
            None
        } else {
            Some(self.resolve(
                id,
                c.value('t'),
                if c.has('p') {
                    Level::Pane
                } else if window {
                    Level::Window
                } else {
                    Level::Session
                },
            )?)
        };
        let scope = target.map_or_else(String::new, |Target(s, w, p)| {
            if c.has('p') {
                p.to_string()
            } else if window {
                w.to_string()
            } else {
                s.to_string()
            }
        });
        let defaults = [
            ("base-index", "0"),
            ("remain-on-exit", "off"),
            ("pane-border-status", "off"),
            ("window-size", "latest"),
            ("allow-passthrough", "off"),
            ("prefix", "C-b"),
            ("repeat-time", "500"),
            ("default-size", "80x24"),
        ];
        if c.spec.name == "show-options" {
            let mut values = BTreeMap::new();
            for (n, v) in defaults {
                values.insert(n.to_string(), v.to_string());
            }
            if let Some(Target(s, w, _)) = target {
                let opts = &self.state.sessions[&s].options;
                values.insert(
                    "pane-border-status".into(),
                    format!("{:?}", opts.pane_border_status()).to_lowercase(),
                );
                if matches!(
                    self.state.windows[&w].sizing().policy(),
                    DesktopSizePolicy::Manual(..)
                ) {
                    values.insert("window-size".into(), "manual".into());
                }
            }
            for source in ["", &scope] {
                if let Some(extra) = self.cli.options.get(source) {
                    values.extend(extra.clone());
                }
            }
            if let Some(t) = target
                && let Some(v) = self.effective(t, k)
            {
                values.insert(k.into(), v.into());
            }
            for (n, v) in values {
                if key.is_none_or(|x| x == &n) {
                    if !c.has('v') {
                        text.push_str(&n);
                        text.push(' ');
                    }
                    if n.starts_with('@') && !c.has('v') {
                        text.push_str(&format!("{v:?}"))
                    } else {
                        text.push_str(&v)
                    }
                    text.push('\n')
                }
            }
            if text.is_empty() && !c.has('q') {
                return Err("unknown option".into());
            }
            return Ok(text);
        }
        if k.is_empty() {
            return Err("option name".into());
        }
        let local = self.cli.options.entry(scope).or_default();
        if c.has('o') && local.contains_key(k) {
            return Ok(text);
        }
        if c.has('u') {
            local.remove(k);
        } else {
            let v = val.ok_or("value")?;
            let valid = match k {
                "remain-on-exit" => matches!(v.as_str(), "on" | "off"),
                "base-index" => v.parse::<u32>().is_ok(),
                "allow-passthrough" => matches!(v.as_str(), "off" | "on" | "all"),
                "pane-border-status" => matches!(v.as_str(), "off" | "top" | "bottom"),
                "window-size" => matches!(v.as_str(), "latest" | "manual" | "largest" | "smallest"),
                _ => true,
            };
            if !valid {
                return Err("invalid option value".into());
            }
            local.insert(k.into(), v.clone());
        }
        if target.is_none() {
            self.state
                .options
                .update(k, self.cli.options[""].get(k).map(String::as_str), false);
        }
        for (&s, session) in &mut self.state.sessions {
            if target.is_some_and(|t| t.0 != s) {
                continue;
            }
            let ui = self.state.clients.values().any(|x| {
                x.session == s && x.capabilities.is_ui_client && !x.capabilities.read_only
            });
            let val = self
                .cli
                .options
                .get(&s.to_string())
                .and_then(|o| o.get(k))
                .or_else(|| self.cli.options.get("")?.get(k));
            if target.is_none() || (!window && !c.has('p')) {
                session.options.update(k, val.map(String::as_str), ui);
            }
        }
        for (&s, session) in &self.state.sessions {
            for l in &session.links {
                let w = l.window;
                let a = self.state.windows[&w].active_pane;
                if k == "window-size" && target.is_none_or(|t| t.1 == w) {
                    let d = self.state.windows[&w].sizing().size();
                    let policy = match self.effective(Target(s, w, a), k) {
                        Some("largest") => DesktopSizePolicy::Largest,
                        Some("smallest") => DesktopSizePolicy::Smallest,
                        Some("manual") => DesktopSizePolicy::Manual(d.cols, d.rows),
                        _ => DesktopSizePolicy::Latest,
                    };
                    self.state.windows.get_mut(&w).unwrap().set_policy(policy);
                }
                if k == "allow-passthrough" {
                    for p in self.state.windows[&w].intention.ids() {
                        self.apply_mode(s, w, PaneId(p))
                    }
                }
            }
        }
        Ok(text)
    }
}
