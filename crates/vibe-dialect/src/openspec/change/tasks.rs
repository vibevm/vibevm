//! The task lines of tasks.md become work items (PROP-082 TASK-LINES).
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-082#TASK-LINES");

use super::super::{
    diagnostic,
    lex::{heading, lex, line_number},
};
use crate::{Diagnostic, LoweredWorkItem, Severity, diagnostic::UNSUPPORTED_CONSTRUCT};

/// The outer option recognizes a task; the inner option carries its marker, if any.
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#TASK-LINES")]
pub fn task_marker(line: &str) -> Option<Option<char>> {
    let line = line.trim_start();
    let rest = if let Some(rest) = line.strip_prefix(['-', '*', '+']) {
        rest
    } else {
        let digits = line.bytes().take_while(u8::is_ascii_digit).count();
        if !(1..=9).contains(&digits) {
            return None;
        }
        line[digits..].strip_prefix(['.', ')'])?
    };
    let inner = rest.trim_start().strip_prefix('[')?;
    let content = inner.trim_start();
    if let Some(tail) = content.strip_prefix(']') {
        // A whitespace-only box has a second grammar alternative with no link lookahead.
        return (inner.len() != content.len() || !tail.starts_with(['(', '['])).then_some(None);
    }
    let mut chars = content.chars();
    let marker = chars.next()?;
    let tail = chars.as_str().trim_start().strip_prefix(']')?;
    (!tail.starts_with(['(', '['])).then_some(Some(marker))
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-082#TASK-TEXT-AND-MARKS")]
pub fn work_items(
    path: &str,
    bytes: &[u8],
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<LoweredWorkItem> {
    let Some(lexed) = lex(bytes) else {
        diagnostics.push(diagnostic(
            Severity::Error,
            UNSUPPORTED_CONSTRUCT,
            "this file is not valid UTF-8, so it is not read".into(),
            path,
            None,
        ));
        return Vec::new();
    };
    let mut items = Vec::new();
    let mut group = None;
    for (i, line) in lexed.lines.iter().enumerate() {
        if let Some(h) = heading(line).filter(|h| h.level == 2) {
            group = Some((line_number(i), h.title));
            continue;
        }
        let Some(marker) = task_marker(line) else {
            continue;
        };
        let title = group.as_ref().and_then(|(n,title)| {
            if title.is_empty() || title.contains(char::is_control) {
                diagnostics.push(diagnostic(Severity::Warning,UNSUPPORTED_CONSTRUCT,"this heading gives the task lines below it no group, because its text is empty or holds a control character".into(),path,Some((*n,*n))));
                None
            } else {Some(title.clone())}
        });
        items.push(LoweredWorkItem {
            id: format!("work-t{}", items.len() + 1),
            group: title,
            parallel: false,
            serves: Vec::new(),
            checked: matches!(marker, Some('x' | 'X')),
            source: path.into(),
            line: line_number(i),
        });
    }
    items
}
