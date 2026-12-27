#![deny(unsafe_code)]
use super::*;
use crate::{
    bus::formats::FormatContext,
    term::{Color, Grid, Style},
};
fn key(k: &str) -> String {
    match k {
        "Enter" | "C-m" => "\r",
        "Escape" | "Esc" => "\x1b",
        "Space" => " ",
        "Tab" => "\t",
        "BSpace" => "\x7f",
        "Up" => "\x1b[A",
        "Down" => "\x1b[B",
        "Right" => "\x1b[C",
        "Left" => "\x1b[D",
        "Home" => "\x1b[H",
        "End" => "\x1b[F",
        "DC" => "\x1b[3~",
        "NPage" => "\x1b[6~",
        "PPage" => "\x1b[5~",
        _ if k.starts_with("C-") && k.len() == 3 => {
            return char::from(k.as_bytes()[2] & 31).to_string();
        }
        _ if k.starts_with("M-") => return format!("\x1b{}", &k[2..]),
        _ => k,
    }
    .into()
}
fn sgr(style: Style) -> String {
    if style == Style::default() {
        return "\x1b[0m".into();
    }
    let mut attrs = vec![];
    for (on, n) in [
        (style.bold, 1),
        (style.dim, 2),
        (style.italic, 3),
        (style.underline, 4),
        (style.reverse, 7),
        (style.strike, 9),
    ] {
        if on {
            attrs.push(n.to_string())
        }
    }
    for (base, color) in [(30, style.fg), (40, style.bg)] {
        match color {
            Color::Default => (),
            Color::Indexed(i) if i < 8 => attrs.push((base + i).to_string()),
            Color::Indexed(i) if i < 16 => attrs.push((base + 60 + i - 8).to_string()),
            Color::Indexed(i) => attrs.push(format!("{};5;{i}", base + 8)),
            Color::Rgb(r, g, b) => attrs.push(format!("{};2;{r};{g};{b}", base + 8)),
        }
    }
    format!("\x1b[{}m", attrs.join(";"))
}
fn capture(g: &Grid, c: &Command) -> Reply {
    let h = g.history.len();
    let len = h + g.rows.len();
    let line = |k, default, edge| -> Result<usize, String> {
        match c.value(k) {
            None => Ok(default),
            Some("-") => Ok(edge),
            Some(n) => Ok(h
                .saturating_add_signed(n.parse().map_err(|_| "line")?)
                .min(len - 1)),
        }
    };
    let a = line('S', h, 0)?;
    let b = line('E', len - 1, len - 1)?;
    let mut result = String::new();
    let mut style = Style::default();
    for (i, row) in g
        .history
        .iter()
        .chain(&g.rows)
        .enumerate()
        .take(a.max(b) + 1)
        .skip(a.min(b))
    {
        let n = if c.has('J') {
            row.cells.len()
        } else {
            row.cells
                .iter()
                .rposition(|cell| !cell.text.trim().is_empty())
                .map_or(0, |x| x + 1)
        };
        for cell in &row.cells[..n] {
            if cell.continuation {
                continue;
            }
            if c.has('e') && style != cell.style {
                style = cell.style;
                result.push_str(&sgr(style))
            }
            if cell.text.is_empty() {
                result.push(' ')
            } else {
                result.push_str(&cell.text)
            }
        }
        if !c.has('J') || !row.wrapped || i == a.max(b) {
            if c.has('J') {
                result.truncate(result.trim_end_matches(' ').len());
            }
            result.push('\n')
        }
    }
    Ok(result)
}
impl Actor {
    fn store(&mut self, c: &Command, text: String) {
        let name = c.value('b').map(str::to_owned).unwrap_or_else(|| {
            let n = self.cli.sequence;
            self.cli.sequence += 1;
            format!("buffer{n}")
        });
        let bytes = self.state.paste_buffers.entry(name.clone()).or_default();
        if !c.has('a') {
            bytes.clear()
        }
        bytes.extend(text.bytes());
        self.cli.buffers.retain(|n| n != &name);
        self.cli.buffers.push(name)
    }
    pub fn io_command(&mut self, id: ClientId, c: &Command) -> Reply {
        let name = c.spec.name;
        let mut out = String::new();
        match name {
            "set-buffer" => {
                let text = c.args.first().ok_or("text")?;
                if c.has('w')
                    && self.state.options.value("set-clipboard") != "off"
                    && let Ok(Target(_, w, p)) = self.resolve(id, None, Level::Pane)
                {
                    runtime::Runtime::publish(
                        &mut self.runtime.writes,
                        &self.state.clients,
                        &self.state.sessions,
                        w,
                        p,
                        text,
                    );
                }
                self.store(c, text.clone());
            }
            "list-buffers" => {
                for n in self.cli.buffers.iter().rev() {
                    let data = &self.state.paste_buffers[n];
                    let mut f = FormatContext::default();
                    f.set("buffer_name", n);
                    f.set("buffer_size", data.len());
                    f.set("buffer_sample", String::from_utf8_lossy(data));
                    out.push_str(&f.expand(
                        c.value('F').unwrap_or(
                            "#{buffer_name}: #{buffer_size} bytes: \"#{buffer_sample}\"",
                        ),
                    ));
                    out.push('\n')
                }
            }
            "show-buffer" | "delete-buffer" | "paste-buffer" => {
                let n = c
                    .value('b')
                    .map(str::to_owned)
                    .or_else(|| self.cli.buffers.last().cloned())
                    .ok_or("no buffers")?;
                let data = self.state.paste_buffers.get(&n).ok_or("unknown buffer")?;
                let text = String::from_utf8_lossy(data);
                if name == "show-buffer" {
                    return Ok(text.into_owned());
                }
                if name == "paste-buffer" {
                    let p = self.resolve(id, c.value('t'), Level::Pane)?.2;
                    let mut value = text.replace(
                        '\n',
                        c.value('s').unwrap_or(if c.has('r') { "\n" } else { "\r" }),
                    );
                    let child = self.children.get_mut(&p).unwrap();
                    if c.has('p')
                        && child
                            .pty
                            .screen()
                            .lock()
                            .map_err(|_| "terminal lock")?
                            .modes()
                            .bracketed_paste
                    {
                        value = format!("\x1b[200~{value}\x1b[201~")
                    }
                    child.input(value.as_bytes())?;
                }
                if name == "delete-buffer" || c.has('d') {
                    self.state.paste_buffers.remove(&n);
                    self.cli.buffers.retain(|x| x != &n)
                }
            }
            _ => {
                let t @ Target(_, _, p) = self.resolve(id, c.value('t'), Level::Pane)?;
                if name == "capture-pane" {
                    let screen = self.children[&p].pty.screen();
                    let mut text = capture(screen.lock().map_err(|_| "terminal lock")?.grid(), c)?;
                    if c.has('p') {
                        return Ok(text);
                    }
                    text.pop();
                    self.store(c, text)
                } else {
                    let keys = if name == "send-prefix" {
                        key(self.effective(t, "prefix").unwrap_or("C-b"))
                    } else if c.has('l') {
                        c.args.concat()
                    } else {
                        let opts = &self.state.options;
                        let extended = opts.value("extended-keys") == "always"
                            || opts.value("extended-keys") == "on"
                                && self.children[&p]
                                    .pty
                                    .screen()
                                    .lock()
                                    .map_err(|_| "terminal lock")?
                                    .grid()
                                    .flags()
                                    != 0;
                        c.args
                            .iter()
                            .map(|k| {
                                if extended && k.len() == 3 && k.is_ascii() {
                                    let code = k.as_bytes()[2];
                                    let modifier = match &k[..2] {
                                        "C-" => 5,
                                        "M-" => 3,
                                        "S-" => 2,
                                        _ => return key(k),
                                    };
                                    if opts.value("extended-keys-format") == "csi-u" {
                                        return format!("\x1b[{code};{modifier}u");
                                    }
                                    return format!("\x1b[27;{modifier};{code}~");
                                }
                                key(k)
                            })
                            .collect()
                    };
                    let count = c
                        .value('N')
                        .unwrap_or("1")
                        .parse::<u16>()
                        .map_err(|_| "count")?;
                    for _ in 0..count {
                        self.send_input(t, keys.as_bytes())?;
                    }
                }
            }
        }
        Ok(out)
    }
}
