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
        let border = if read { t.border() } else { t.accent() };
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
        buf.set_stringn(
            inner.x + 1,
            sheet.y,
            format!(" {}{dirty}{ro} ", e.title),
            inner.width as usize - 2,
            t.selection(),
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
        buf.set_string(mid, sheet.y, top, t.accent());
        buf.set_string(mid, sheet.bottom() - 1, bottom, t.accent());
    }
    for y in inner.y..inner.bottom() {
        buf.set_string(mid, y, bar, t.accent());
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
