#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::ui::editor_chrome::{draw_card_frame, draw_section_header};
pub(super) fn draw(s: &Pult, p: &mut Paint, a: Rect, lines: &[Line]) {
    let t = p.theme;
    let mut y = 2;
    let count = s.stage.pocket.search(None, None, "").count();
    let info = s
        .selected()
        .and_then(|id| s.info.get(id))
        .filter(|i| !i.branch.is_empty());
    let gaps = lines.len()
        + lines.iter().filter(|l| l.timed.is_some()).count()
        + 2
        + usize::from(info.is_some())
        + if count > 0 { 3 } else { 0 }
        <= a.height as usize;
    for (i, l) in lines.iter().enumerate() {
        let rect = Rect::new(a.x, a.y + y, a.width, 1);
        if l.header {
            if let Some((title, n)) = l.text.split_once(' ').and_then(|(_, v)| v.rsplit_once(' '))
                && let Ok(n) = n.parse()
            {
                draw_section_header(
                    rect,
                    title,
                    n,
                    l.role,
                    !l.text.starts_with(['▸', '+']),
                    t,
                    p.buf,
                );
            } else {
                p.line(rect, 0, &l.text, p.style(l.role));
            }
        } else {
            draw_card_frame(rect, l.role, l.selected, t, p.buf);
            let put = |p: &mut Paint, x: u16, w: u16, text: &str, style| {
                p.line(Rect::new(rect.x + x, rect.y, w, 1), 0, text, style)
            };
            if let Some((glyph, name, provider, time)) = &l.timed {
                let time = if time == " 0:00" { "" } else { time.trim() };
                let x = a.width.saturating_sub(time.len() as u16 + 1);
                let end = x.saturating_sub(provider.len() as u16 + 1);
                put(p, 2, 2, glyph, p.style(l.role));
                put(
                    p,
                    4,
                    end.saturating_sub(5),
                    name,
                    t.role_fg_bold(Role::Text),
                );
                put(p, end, x - end, provider, t.dim());
                put(p, x, a.width - x, time, p.style(l.role));
            } else {
                put(
                    p,
                    4,
                    a.width - 4,
                    l.text.trim(),
                    if l.role == Role::Love {
                        p.style(Role::Gold)
                    } else {
                        t.key_desc()
                    },
                );
                if l.selected
                    && let Some(info) = info
                {
                    y += 1;
                    let r = Rect { y: a.y + y, ..rect };
                    draw_card_frame(r, l.role, true, t, p.buf);
                    p.line(
                        Rect {
                            x: r.x + 4,
                            width: r.width - 4,
                            ..r
                        },
                        0,
                        format!("⎇ {} {}", info.branch, info.changes),
                        t.dim(),
                    );
                }
            }
            if gaps
                && !lines
                    .get(i + 1)
                    .is_some_and(|n| !n.header && n.timed.is_none())
            {
                y += 1;
            }
        }
        y += 1;
    }
    if count > 0 && y + 3 <= a.height {
        let y = a.height as usize - 3;
        p.line(
            a,
            y,
            format!(" {} {count}", p.tr("Pocket", "Карман")),
            t.role_fg_bold(Role::Text),
        );
        p.line(
            Rect::new(a.right() - 4, a.y, 4, a.height),
            y,
            p.glyph("S4", "⇧4"),
            t.dim(),
        );
        for (i, f) in s.stage.pocket.search(None, None, "").take(2).enumerate() {
            if f.secret {
                continue;
            }
            let agent = f.provenance.agent_id.as_deref().unwrap_or("");
            let w = (agent.len() as u16 + 1).min(a.width / 2);
            p.line(
                Rect {
                    width: a.width - w,
                    ..a
                },
                y + 1 + i,
                format!(" ❝ {}", f.text.lines().next().unwrap_or("")),
                t.key_desc(),
            );
            p.line(
                Rect {
                    x: a.right() - w,
                    width: w,
                    ..a
                },
                y + 1 + i,
                agent,
                t.dim(),
            );
        }
    }
}
