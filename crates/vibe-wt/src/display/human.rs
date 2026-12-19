#![deny(unsafe_code)]
use super::{DisplayPolicy, safe_text};
use Role::*;
use std::io::{self, IsTerminal, Write};

#[derive(Clone, Copy)]
pub(crate) enum Role {
    Body,
    Secondary,
    Warning,
    Error,
    Success,
    Command,
}
pub(crate) struct ErrorParts {
    pub what: String,
    pub why: String,
    pub fix: String,
}
pub(crate) struct HumanPrinter<W: Write> {
    out: W,
    width: usize,
    policy: DisplayPolicy,
    started: bool,
}
fn cells(s: &str) -> usize {
    #[cfg(feature = "tui")]
    {
        console::measure_text_width(s)
    }
    #[cfg(not(feature = "tui"))]
    {
        s.chars().count()
    }
}
pub(crate) fn human(policy: DisplayPolicy) -> Option<HumanPrinter<io::Stdout>> {
    terminal(io::stdout(), policy)
}
pub(super) fn terminal<W: Write>(out: W, policy: DisplayPolicy) -> Option<HumanPrinter<W>> {
    if !policy.allows_prompt() || !io::stdout().is_terminal() || !io::stderr().is_terminal() {
        return None;
    }
    #[cfg(feature = "tui")]
    let width = usize::from(console::Term::stdout().size().1);
    #[cfg(not(feature = "tui"))]
    let width = 80;
    Some(HumanPrinter {
        out,
        width: if width == 0 { 80 } else { width },
        policy,
        started: false,
    })
}
impl<W: Write> HumanPrinter<W> {
    pub(crate) fn span(&self, role: Role, text: &str) -> String {
        let text = safe_text(text);
        if self.policy != DisplayPolicy::Rich || text.is_empty() {
            return text;
        }
        let sgr = match role {
            Body => return text,
            Secondary => "2;1",
            Warning => "1;33",
            Error => "1;31",
            Success => "32",
            Command => "36",
        };
        format!("\x1b[{sgr}m{text}\x1b[0m")
    }
    pub(crate) fn arrow(&self) -> &'static str {
        if self.policy == DisplayPolicy::Rich {
            "→"
        } else {
            "->"
        }
    }
    pub(crate) fn section(&mut self) {
        if self.started {
            let _ = writeln!(self.out);
            self.started = false
        }
    }
    pub(crate) fn paragraph(&mut self, prefix: &str, text: &str, hanging: usize) {
        self.label(Secondary, prefix, text, hanging)
    }
    pub(crate) fn label(&mut self, role: Role, prefix: &str, text: &str, hanging: usize) {
        let indent = " ".repeat(hanging.min(self.width / 2));
        let mut line = self.span(role, prefix);
        let mut used = cells(&line);
        let mut gap = false;
        let clean = safe_text(text);
        let mut quoted = false;
        for word in clean
            .split(|c: char| {
                if c == '`' {
                    quoted = !quoted
                }
                !quoted && c.is_whitespace()
            })
            .filter(|s| !s.is_empty())
        {
            let n = cells(word);
            if used > 0
                && used + n + usize::from(gap) > self.width
                && (gap || word.starts_with('`') || n <= self.width - indent.len())
            {
                let _ = writeln!(self.out, "{}", line.trim_end());
                line = indent.clone();
                used = line.len();
                gap = false;
            }
            if gap {
                line.push(' ');
                used += 1
            }
            if word.starts_with('`') {
                line.push_str(&self.span(Command, word));
                used += n
            } else {
                for ch in word.chars() {
                    let n = cells(ch.encode_utf8(&mut [0; 4]));
                    if used + n > self.width {
                        let _ = writeln!(self.out, "{line}");
                        line = indent.clone();
                        used = line.len()
                    }
                    line.push(ch);
                    used += n
                }
            }
            gap = true;
        }
        let _ = writeln!(self.out, "{line}");
        self.started = true;
    }
    pub(crate) fn block(&mut self, lines: &[String]) {
        if !lines.is_empty() {
            self.section();
            for l in lines {
                let n = l.len() - l.trim_start().len();
                self.paragraph(&" ".repeat(n), l.trim_start(), n + 2)
            }
        }
    }
    pub(crate) fn finish(&mut self, summary: &str, undo: bool) {
        self.section();
        self.paragraph("", summary, 2);
        if undo {
            self.paragraph("Undo: ", "vwt undo", 6)
        }
    }
    pub(crate) fn error(&mut self, e: ErrorParts) {
        self.label(Error, "vwt error: ", &e.what, 11);
        self.paragraph("Why: ", &e.why, 5);
        self.paragraph("Fix: ", &e.fix, 5)
    }
    // A leading > in a column specification selects numeric alignment.
    pub(crate) fn table(&mut self, columns: &[&str], rows: &[Vec<String>]) {
        let mut widths: Vec<_> = columns
            .iter()
            .map(|s| cells(s.trim_start_matches('>')))
            .collect();
        for row in rows {
            for (w, v) in widths.iter_mut().zip(row) {
                *w = (*w).max(cells(&safe_text(v)))
            }
        }
        let gap = 2 * columns.len().saturating_sub(1);
        while widths.iter().sum::<usize>() + gap > self.width {
            let Some((i, _)) = widths
                .iter()
                .enumerate()
                .filter(|(i, w)| **w > if columns[*i].starts_with('>') { 6 } else { 4 })
                .max_by_key(|(_, w)| **w)
            else {
                break;
            };
            widths[i] -= 1;
        }
        let header: Vec<_> = columns
            .iter()
            .map(|s| s.trim_start_matches('>').to_owned())
            .collect();
        for (index, row) in std::iter::once(&header).chain(rows).enumerate() {
            let mut line = String::new();
            for (i, (&width, value)) in widths.iter().zip(row).enumerate() {
                let mut v = safe_text(value);
                let col = header[i].as_str();
                if cells(&v) > width {
                    let left = col == "PATH";
                    let dots = if self.policy == DisplayPolicy::Rich {
                        "…"
                    } else {
                        "..."
                    };
                    let mut part = String::new();
                    let mut room = width.saturating_sub(cells(dots));
                    let mut chars = v.chars();
                    while let Some(c) = if left {
                        chars.next_back()
                    } else {
                        chars.next()
                    } {
                        let n = cells(c.encode_utf8(&mut [0; 4]));
                        if n > room {
                            break;
                        }
                        room -= n;
                        part.push(c)
                    }
                    v = if left {
                        format!("{dots}{}", part.chars().rev().collect::<String>())
                    } else {
                        format!("{part}{dots}")
                    }
                }
                let role = match (index, col, value.as_str()) {
                    (0, _, _) | (_, "HASH" | "DATE", _) => Secondary,
                    (_, "STATUS", "dirty") => Warning,
                    (_, "STATUS", "clean") => Success,
                    (_, "REFS", _) => Command,
                    _ => Body,
                };
                let pad = " ".repeat(width.saturating_sub(cells(&v)));
                let right = columns[i].starts_with('>');
                if i > 0 {
                    line.push_str("  ")
                }
                if right {
                    line.push_str(&pad)
                }
                line.push_str(&self.span(role, &v));
                if !right {
                    line.push_str(&pad)
                }
            }
            let _ = writeln!(self.out, "{}", line.trim_end());
            self.started = true;
        }
    }
}

#[cfg(all(test, feature = "tui"))]
mod tests;
