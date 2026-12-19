#![deny(unsafe_code)]

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use console::measure_text_width as cells;
use ratatui_core::{style::Style, text::Span};

// Keep grapheme clusters intact, including combining marks and joined emoji.
pub(super) fn clip(text: &str, width: usize, rich: bool, tail: bool) -> String {
    if cells(text) <= width {
        return text.into();
    }
    let mark = if rich { "…" } else { &"..."[..width.min(3)] };
    let budget = width.saturating_sub(cells(mark));
    if width == 0 {
        return String::new();
    }
    let span = Span::raw(text);
    let mut parts = span.styled_graphemes(Style::default()).collect::<Vec<_>>();
    if tail {
        parts.reverse();
    }
    let mut used = 0;
    let mut bytes = 0;
    for g in parts {
        used += cells(g.symbol);
        if used > budget {
            break;
        }
        bytes += g.symbol.len();
    }
    if tail {
        let suffix = &text[text.len() - bytes..];
        let start = suffix
            .find(['/', '\\'])
            .filter(|&i| i + 1 < suffix.len())
            .unwrap_or(0);
        format!("{mark}{}", &suffix[start..])
    } else {
        format!("{}{mark}", &text[..bytes])
    }
}

pub(super) fn preview_lines(body: &str, tab: usize, width: usize, rich: bool) -> Vec<String> {
    let mut out = Vec::new();
    if width == 0 {
        return out;
    }
    for line in body.lines() {
        if cells(line) <= width {
            out.push(line.into());
        } else if tab == 0 && line.starts_with("Path:") {
            let path = line[5..].trim_start();
            let prefix = if width >= 22 {
                "Path:        "
            } else if width >= 10 {
                "Path: "
            } else {
                ""
            };
            out.push(format!(
                "{prefix}{}",
                clip(path, width - prefix.len(), rich, true)
            ));
        } else if matches!(tab, 1 | 2) {
            out.push(clip(line, width, rich, false));
        } else {
            let indent = line
                .split_once(": ")
                .map_or(2, |(_, value)| line.len() - value.trim_start().len());
            let hanging = " ".repeat(indent.min(width / 2));
            let mut row = String::new();
            for word in line.split_whitespace() {
                let gap = if row.ends_with(':') && tab == 0 {
                    13usize.saturating_sub(cells(&row)).max(1)
                } else {
                    usize::from(!row.is_empty())
                };
                if !row.is_empty() && cells(&row) + gap + cells(word) > width {
                    out.push(row);
                    row = hanging.clone();
                } else {
                    row.push_str(&" ".repeat(gap));
                }
                row.push_str(&clip(word, width - cells(&row), rich, false));
            }
            out.push(row);
        }
    }
    out
}
