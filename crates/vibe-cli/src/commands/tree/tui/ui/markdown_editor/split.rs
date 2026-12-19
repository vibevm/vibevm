#![deny(unsafe_code)]
use super::{Buffer, MarkdownEditor, PreviewMode, Rect, Theme, body};

pub(super) fn draw(e: &mut MarkdownEditor, sheet: Rect, buf: &mut Buffer, t: &Theme) {
    let ascii = t.tier().uses_ascii_frames();
    let read = e.mode == PreviewMode::Reading;
    let framed = sheet.width >= 6 && sheet.height >= 5;
    let mut inner = sheet;
    if framed {
        let [tl, h, tr, v, bl, br] = if ascii {
            ["+", "-", "+", "|", "+", "+"]
        } else if read {
            ["┌", "─", "┐", "│", "└", "┘"]
        } else {
            ["╔", "═", "╗", "║", "╚", "╝"]
        };
        let border = t.panel_border(false);
        let line = h.repeat(sheet.width as usize - 2);
        buf.set_string(sheet.x, sheet.y, format!("{tl}{line}{tr}"), border);
        buf.set_string(
            sheet.x,
            sheet.bottom() - 1,
            format!("{bl}{line}{br}"),
            border,
        );
        inner = sheet.inner(ratatui_core::layout::Margin::new(1, 1));
        for y in inner.y..inner.bottom() {
            for x in [sheet.x, inner.right()] {
                buf.set_string(x, y, v, border);
            }
        }
        let dirty = if e.is_dirty() { " *" } else { "" };
        let ro = if read { " [RO]" } else { "" };
        let label = std::path::Path::new(&e.title)
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty() && e.title.contains(['/', '\\']))
            .unwrap_or(&e.title);
        let width = if e.mode == PreviewMode::Split && inner.width >= 44 {
            inner.width / 2
        } else {
            inner.width
        };
        buf.set_stringn(
            inner.x + 1,
            sheet.y,
            format!(" {label}{dirty}{ro} "),
            width as usize - 2,
            t.context_primary(),
        );
    }
    e.set_viewport(inner.width, inner.height);
    if e.mode != PreviewMode::Split || inner.width < 44 {
        return body::draw(e, inner, buf, t);
    }
    let mid = inner.x + inner.width / 2;
    let (top, bar, bottom) = if ascii {
        ("+", "|", "+")
    } else {
        ("╦", "║", "╩")
    };
    if framed {
        buf.set_string(mid, sheet.y, top, t.panel_border(false));
        if inner.right() - mid >= 12 {
            buf.set_string(
                mid + 2,
                sheet.y,
                e.lang.tr(" Preview ", " Просмотр "),
                t.context_muted(),
            );
        }
        buf.set_string(mid, sheet.bottom() - 1, bottom, t.panel_border(false));
    }
    for y in inner.y..inner.bottom() {
        buf.set_string(mid, y, bar, t.panel_border(false));
    }
    let left = Rect {
        width: mid - inner.x,
        ..inner
    };
    let right = Rect {
        x: mid + 1,
        width: inner.right() - mid - 1,
        ..inner
    };
    body::pane(e, left, buf, t, PreviewMode::Source);
    body::pane(e, right, buf, t, PreviewMode::Reading);
}
