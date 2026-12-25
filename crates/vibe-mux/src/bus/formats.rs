//! Format values are data, never re-evaluated as templates or shell commands.
use crate::protocol::{ClientId, ModelSnapshot, PaneId, SessionId, WindowId};
use std::collections::BTreeMap;

#[derive(Default, Debug, Clone)]
pub struct FormatContext(BTreeMap<String, String>);

impl FormatContext {
    /// Supply projection and runtime fields not owned by ModelSnapshot
    /// (geometry, layout, creation time, process, mode, size class, stacks,
    /// grid and zoom), or any @user_option, at rendering time.
    pub fn set(&mut self, name: &str, value: impl ToString) {
        self.0.insert(name.into(), value.to_string());
    }

    pub fn from_snapshot(
        model: &ModelSnapshot,
        session: SessionId,
        window: WindowId,
        pane: PaneId,
        client: Option<ClientId>,
    ) -> Self {
        let mut ctx = Self::default();
        if let Some(s) = model.sessions.get(&session) {
            ctx.set("session_id", session);
            ctx.set("session_name", &s.name);
            ctx.set("session_windows", s.links.len());
            ctx.set(
                "session_attached",
                model
                    .clients
                    .values()
                    .filter(|c| c.session == session)
                    .count(),
            );
            if let Some(link) = s.links.iter().find(|l| l.window == window) {
                ctx.set("window_index", link.index);
                ctx.set("window_active", u8::from(s.active_window == Some(window)));
            }
        }
        if let Some(w) = model.windows.get(&window) {
            ctx.set("window_id", window);
            ctx.set("window_name", &w.name);
            ctx.set(
                "window_panes",
                model.panes.values().filter(|p| p.window == window).count(),
            );
            ctx.set("pane_active", u8::from(w.active_pane == pane));
        }
        if let Some(p) = model.panes.get(&pane) {
            ctx.set("pane_id", pane);
            ctx.set("pane_title", &p.title);
            ctx.set("pane_current_path", p.cwd.display());
            if let Some(pid) = p.pid {
                ctx.set("pane_pid", pid);
            }
            ctx.set("vibemux_pane_minimized", u8::from(p.minimized));
            ctx.set("vibemux_pane_floating", u8::from(p.floating));
            ctx.set("vibemux_pane_fixed_size", u8::from(p.fixed_size.is_some()));
        }
        if let Some(c) = client.and_then(|id| model.clients.get(&id)) {
            ctx.set("client_name", &c.capabilities.label);
            ctx.set("client_width", c.capabilities.size.cols);
            ctx.set("client_height", c.capabilities.size.rows);
            ctx.set("client_readonly", u8::from(c.capabilities.read_only));
            if let Some(s) = model.sessions.get(&c.session) {
                ctx.set("client_session", &s.name);
            }
        }
        ctx
    }

    fn get(&self, name: &str) -> &str {
        self.0.get(name).map_or("", String::as_str)
    }

    pub fn expand(&self, template: &str) -> String {
        self.render(template, 0)
    }

    fn render(&self, mut text: &str, depth: usize) -> String {
        if depth >= 32 {
            return String::new();
        }
        let mut out = String::new();
        while let Some((literal, rest)) = text.split_once('#') {
            out.push_str(literal);
            if let Some(body) = rest.strip_prefix('{') {
                let Some((expr, tail)) = split(body, '}') else {
                    out.push('#');
                    out.push_str(rest);
                    return out;
                };
                out.push_str(&self.eval(expr, depth + 1));
                text = tail;
            } else if rest.starts_with(['#', ',', '}']) {
                out.push_str(&rest[..1]);
                text = &rest[1..];
            } else {
                out.push('#');
                text = rest;
            }
        }
        out.push_str(text);
        out
    }

    fn eval(&self, expr: &str, depth: usize) -> String {
        let render = |s: &str| self.render(s, depth);
        if let Some(rest) = expr.strip_prefix('?') {
            let Some((cond, yes_no)) = split(rest, ',') else {
                return String::new();
            };
            let Some((yes, no)) = split(yes_no, ',') else {
                return String::new();
            };
            let test = if cond.contains("#{") || matches!(cond, "0" | "1") {
                truth(&render(cond))
            } else {
                truth(self.get(cond))
            };
            return render(if test { yes } else { no });
        }
        let Some((op, rest)) = expr.split_once(':') else {
            return self.get(expr).into();
        };
        if matches!(op, "==" | "!=" | "&&" | "||") {
            let Some((lhs, rhs)) = split(rest, ',') else {
                return String::new();
            };
            let a = render(lhs);
            let result = match op {
                "==" => a == render(rhs),
                "!=" => a != render(rhs),
                "&&" => truth(&a) && truth(&render(rhs)),
                _ => truth(&a) || truth(&render(rhs)),
            };
            return u8::from(result).to_string();
        }
        let value = self.get(rest);
        // Literal substitution; do not interpret replacement data as code.
        if let Some(pair) = op.strip_prefix("s/").and_then(|s| s.strip_suffix('/')) {
            if let Some((pat, rep)) = pair.split_once('/') {
                if !pat.is_empty() {
                    return value.replace(pat, rep);
                }
            }
            return value.into();
        }
        if let Some(width) = op
            .strip_prefix(['=', 'p'])
            .and_then(|n| n.parse::<i16>().ok())
        {
            let n = usize::from(width.unsigned_abs());
            let len = value.chars().count();
            if op.starts_with('=') {
                let skip = if width < 0 { len.saturating_sub(n) } else { 0 };
                return value.chars().skip(skip).take(n).collect();
            }
            let pad = " ".repeat(n.saturating_sub(len));
            return if width < 0 {
                format!("{pad}{value}")
            } else {
                format!("{value}{pad}")
            };
        }
        self.get(expr).into()
    }
}

fn truth(s: &str) -> bool {
    !matches!(s, "" | "0")
}

/// Find an unescaped separator outside any nested expression.
fn split(text: &str, delimiter: char) -> Option<(&str, &str)> {
    let mut depth = 0usize;
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if c == '#' {
            if let Some((_, escape)) = chars.next_if(|(_, c)| matches!(c, '{' | '}' | '#' | ',')) {
                if escape == '{' {
                    depth += 1;
                }
            }
        } else if depth == 0 && c == delimiter {
            return Some((&text[..i], &text[i + delimiter.len_utf8()..]));
        } else if c == '}' {
            depth = depth.saturating_sub(1);
        }
    }
    None
}
