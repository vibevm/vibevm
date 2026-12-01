//! Bounded block surfaces shared by live and reading layouts.
use super::tokens::Projection;
use crate::commands::tree::tui::theme::Theme;
use ratatui_core::{style::Style, text::Span};

pub(super) fn literal(text: &str, style: Style) -> Projection {
    let mut out = Projection::new(text);
    out.literal(text, 0, text.len(), style);
    out
}

pub(super) fn next_fence(state: Option<(char, usize)>, text: &str) -> Option<(char, usize)> {
    let trimmed = text.trim_start_matches(' ');
    if text.len() - trimmed.len() > 3 {
        return state;
    }
    let Some(marker) = trimmed.chars().next().filter(|ch| matches!(ch, '`' | '~')) else {
        return state;
    };
    let count = trimmed.chars().take_while(|ch| *ch == marker).count();
    if count < 3 {
        return state;
    }
    match state {
        Some((old, n)) if old == marker && count >= n && trimmed[count..].trim().is_empty() => None,
        Some(_) => state,
        None if marker != '`' || !trimmed[count..].contains('`') => Some((marker, count)),
        None => None,
    }
}

pub(super) fn edge(
    source: &str,
    width: usize,
    top: bool,
    label: &str,
    theme: &Theme,
) -> Projection {
    let mut out = Projection::new(source);
    if width == 0 {
        return out;
    }
    let (left, right) = if top { ("╭", "╮") } else { ("╰", "╯") };
    let label = if label.is_empty() || width < 7 {
        String::new()
    } else {
        super::images::clip_metadata(&format!(" {label} "), width - 4)
    };
    let length = Span::raw(&label).width();
    let text = if width == 1 {
        left.to_owned()
    } else {
        format!(
            "{left}─{label}{}{right}",
            "─".repeat(width.saturating_sub(length + 3))
        )
    };
    out.replace(source, 0, source.len(), &text, theme.code());
    out
}

pub(super) fn is_rule(text: &str) -> bool {
    let text = text.trim();
    let mut chars = text.chars().filter(|ch| !ch.is_whitespace());
    let Some(marker) = chars.next().filter(|ch| matches!(ch, '-' | '*' | '_')) else {
        return false;
    };
    let tail: Vec<char> = chars.collect();
    tail.len() >= 2 && tail.iter().all(|ch| *ch == marker)
}

pub(super) fn rule(text: &str, width: usize, theme: &Theme) -> Projection {
    let mut out = Projection::new(text);
    out.replace(text, 0, text.len(), &"─".repeat(width), theme.dim());
    out
}

pub(super) fn is_table(text: &str) -> bool {
    let trimmed = text.trim();
    trimmed.starts_with('|') && trimmed.ends_with('|') && trimmed.matches('|').count() >= 2
}

fn cells(text: &str) -> Vec<&str> {
    text.trim()
        .trim_matches('|')
        .split('|')
        .map(str::trim)
        .collect()
}

fn separator(text: &str) -> bool {
    cells(text).iter().all(|cell| {
        !cell.is_empty() && cell.contains('-') && cell.chars().all(|ch| matches!(ch, '-' | ':'))
    })
}

pub(super) fn table_widths(lines: &[String], width: usize) -> Vec<usize> {
    let mut widths = Vec::new();
    for line in lines.iter().take_while(|line| is_table(line)) {
        if separator(line) {
            continue;
        }
        for (index, cell) in cells(line).iter().enumerate() {
            if index >= widths.len() {
                widths.push(1);
            }
            widths[index] = widths[index].max(Span::raw(*cell).width());
        }
    }
    let available = width.saturating_sub(1 + widths.len() * 3);
    while widths.iter().sum::<usize>() > available {
        let Some((index, longest)) = widths.iter().enumerate().max_by_key(|(_, n)| **n) else {
            break;
        };
        if *longest <= 1 {
            break;
        }
        widths[index] -= 1;
    }
    widths
}

pub(super) fn table(text: &str, widths: &[usize], theme: &Theme) -> Projection {
    let mut output = String::from("│");
    let rule = separator(text);
    for (index, cell) in cells(text).iter().enumerate() {
        let width = widths.get(index).copied().unwrap_or(1);
        if rule {
            output.push_str(&format!("{}┼", "─".repeat(width + 2)));
        } else {
            let plain = super::tokens::project(cell, None, false, theme)
                .spans
                .into_iter()
                .map(|span| span.content.into_owned())
                .collect::<String>();
            let clipped = super::images::clip_metadata(&plain, width);
            let padding = width.saturating_sub(Span::raw(&clipped).width());
            output.push_str(&format!(" {clipped}{} │", " ".repeat(padding)));
        }
    }
    let mut out = Projection::new(text);
    out.replace(
        text,
        0,
        text.len(),
        &output,
        if rule { theme.dim() } else { theme.text() },
    );
    out
}
