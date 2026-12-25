#![deny(unsafe_code)]
use super::*;
pub(super) fn presets(p: &mut Paint, r: Rect, d: &Dialog, name: &str, st: &Stage) {
    let l = p.lang;
    let t = p.theme;
    let target = st.layout.current().and_then(|id| st.sessions.get(id));
    let provider = target.and_then(|v| v.provider).map_or("", Tier1Agent::slug);
    let waiting =
        target.is_some_and(|v| v.consent.is_some() || v.attention == Some(AttentionState::Asking));
    let state = if waiting {
        l.tr(" · waiting", " · ждёт вас")
    } else {
        ""
    };
    panel(
        p,
        r,
        l.tr("Presets", "Заготовки"),
        &format!("{} {name}{state}", l.tr("for", "для")),
        Role::Love,
    );
    let w = 32.min(r.width * 2 / 5);
    let h = r.height - 4;
    let a = Rect::new(r.x + 1, r.y + 1, w, h);
    let b = Rect::new(a.right() + 2, a.y, r.width - w - 5, h);
    p.buf.set_style(Rect { height: 1, ..a }, t.row_selection());
    p.line(a, 0, l.tr(" > filter", " > фильтр"), t.dim());
    for y in 0..h {
        p.line(Rect::new(a.right(), a.y + y, 1, 1), 0, "│", t.dim());
    }
    let mut group = None;
    let mut y = 1;
    let mut selected = ("", "", false, 0);
    for (i, (label, item)) in d.rows.iter().enumerate() {
        let (title, body, enter, kind) = match item {
            Item::Run(_, q) => (q.label.as_str(), q.text.as_str(), q.enter, 2),
            Item::Slot(k) => {
                let Some(slot) = st.slots.get(k) else {
                    continue;
                };
                (
                    slot.label.as_str(),
                    slot.text.as_str(),
                    slot.enter(),
                    if slot.kind == vibe_settings::agents::Kind::ShellCommand {
                        2
                    } else if slot.origin == vibe_settings::agents::Origin::Project {
                        0
                    } else {
                        1
                    },
                )
            }
            _ => continue,
        };
        if group != Some(kind) {
            y += 1;
            group = Some(kind);
            p.line(
                a,
                y,
                [
                    l.tr(" PROJECT", " ПРОЕКТ"),
                    l.tr(" PERSONAL", " ЛИЧНЫЕ"),
                    l.tr(" SHELL COMMANDS", " КОМАНДЫ ОБОЛОЧКИ"),
                ][kind],
                t.dim().add_modifier(Modifier::BOLD),
            );
            y += 1;
        }
        let sel = d.index == i;
        if sel {
            selected = (title, body, enter, kind);
            if y < h as usize {
                p.buf
                    .set_style(Rect::new(a.x, a.y + y as u16, w, 1), t.row_selection());
                p.line(a, y, "▌", p.style(Role::Iris));
            }
        }
        let key = match item {
            Item::Slot(k) => label
                .strip_prefix('[')
                .and_then(|v| v.chars().next())
                .unwrap_or(*k),
            _ => ' ',
        };
        p.line(
            Rect {
                x: a.x + 2,
                width: 1,
                ..a
            },
            y,
            key.to_string(),
            p.style(if sel { Role::Iris } else { Role::Muted })
                .add_modifier(Modifier::REVERSED),
        );
        p.line(
            Rect {
                x: a.x + 4,
                width: w - 4,
                ..a
            },
            y,
            format!("{}{title}", if kind == 2 { "$ " } else { "" }),
            if sel {
                t.role_fg_bold(Role::Text)
            } else if kind == 2 {
                p.style(Role::Gold)
            } else {
                t.text()
            },
        );
        y += 1;
    }
    let (title, body, enter, kind) = selected;
    let scope = [
        l.tr("project", "проект"),
        l.tr("personal", "личная"),
        l.tr("shell", "оболочка"),
    ][kind];
    p.line(
        Rect {
            width: b.width - 9,
            ..b
        },
        0,
        title,
        t.role_fg_bold(Role::Text),
    );
    p.line(
        Rect {
            x: b.right() - 8,
            width: 8,
            ..b
        },
        0,
        scope,
        t.dim(),
    );
    let compact = h < 18;
    let top = if compact { 1 } else { 2 };
    let box_h = if compact { 5 } else { 7 };
    let body_rect = Rect::new(b.x, b.y + top, b.width, box_h);
    p.buf.set_style(body_rect, t.row_selection());
    for (i, line) in body.lines().take(box_h as usize).enumerate() {
        p.line(
            Rect {
                x: b.x + 1,
                width: b.width - 1,
                ..body_rect
            },
            i,
            line,
            t.text(),
        );
        use unicode_width::UnicodeWidthStr;
        for token in ["<selection>", "<выделенное>"] {
            for (offset, _) in line.match_indices(token) {
                let x = line[..offset].width();
                if x + token.width() < b.width as usize {
                    p.buf.set_style(
                        Rect::new(
                            b.x + 1 + x as u16,
                            body_rect.y + i as u16,
                            token.width() as u16,
                            1,
                        ),
                        t.role_fg_bold(Role::Iris),
                    );
                }
            }
        }
    }
    let dest = if compact { 6 } else { 10 };
    let mode = if compact { 8 } else { 13 };
    let right = Rect {
        x: b.x + 8,
        width: b.width - 8,
        ..b
    };
    p.line(b, dest, l.tr("To", "Кому"), t.dim());
    p.line(
        right,
        dest,
        format!("◆ {name}  {provider}{state}"),
        t.role_fg_bold(if waiting { Role::Love } else { Role::Text }),
    );
    if waiting {
        p.line(
            right,
            dest + 1,
            l.tr(
                "Queued until permission is answered",
                "вставлю, когда ответите на разрешение",
            ),
            t.dim(),
        );
    }
    p.line(b, mode, l.tr("Mode", "Как"), t.dim());
    let insert = l.tr("Insert in input", "Вставить в ввод");
    let send = l.tr("Send now", "Отправить сразу");
    p.line(
        right,
        mode,
        format!(
            "{} {insert}  {} {send}",
            if enter { "○" } else { "●" },
            if enter { "●" } else { "○" }
        ),
        t.text(),
    );
    if !enter {
        p.line(
            right,
            mode + 1,
            l.tr(
                "Press Enter after reviewing the text",
                "Enter нажмёте вы, после проверки текста",
            ),
            t.dim(),
        );
    }
    let placeholder = l.tr("<selection>", "<выделенное>");
    if let Some((_, excerpt)) = body.split_once(placeholder)
        && !excerpt.trim().is_empty()
    {
        let n = excerpt.trim().lines().count();
        p.line(
            b,
            16,
            format!(
                "{}  {placeholder} ← {n} {}",
                l.tr("Substituted", "Подставлено"),
                l.tr("log lines", "строки лога")
            ),
            t.key_desc(),
        );
    }
    let f = Rect::new(a.x, r.bottom() - 3, r.width - 2, 2);
    p.line(f, 0, "─".repeat(f.width as usize), t.dim());
    p.line(
        f,
        1,
        if compact {
            format!(
                " [Enter] {} {name}   Esc",
                if enter { send } else { insert }
            )
        } else {
            format!(
                " [Enter] {} {name}  Ctrl+Enter {}  F4 {}  Esc",
                if enter { send } else { insert },
                if enter { insert } else { send },
                l.tr("edit", "изменить")
            )
        },
        t.role_fg_bold(Role::Text),
    );
}
