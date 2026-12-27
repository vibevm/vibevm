#![deny(unsafe_code)]
use super::*;
pub(super) fn row(a: Rect, y: u16) -> Rect {
    Rect::new(a.x, a.y + y, a.width, 1).intersection(a)
}
pub(in super::super::super) fn draw(
    area: Rect,
    b: &mut Buffer,
    view: &PocketView,
    st: &Stage,
    t: &Theme,
    l: UiLang,
) {
    let a = area.intersection(b.area);
    if a.width < 24 || a.height < 12 {
        return;
    }
    b.set_style(a, t.base());
    let rh = agents_ribbon_height(a.width, a.height, view.expanded);
    ribbon(a, rh, view, t, l, b);
    let body = Rect::new(a.x, a.y + rh, a.width, a.height - rh - 3);
    let entries = view.entries(st);
    let selected = entries.get(view.cursor.min(entries.len().saturating_sub(1)));
    let mut p = Paint { b, t, l };
    if a.width < 90 {
        if view.preview {
            p.preview(body, selected, st);
        } else {
            p.list(body, view, st, &entries);
        }
    } else {
        let w = (a.width as u32 * 56 / 120) as u16;
        p.list(
            Rect {
                width: w - 1,
                ..body
            },
            view,
            st,
            &entries,
        );
        p.preview(
            Rect::new(body.x + w, body.y, body.width - w, body.height),
            selected,
            st,
        );
    }
    let hint = if !st.status.is_empty() {
        st.status.as_str()
    } else if a.width < 90 {
        l.tr(
            "↑↓ select · Enter preview · Q quote · / search · Tab kind",
            "↑↓ выбор · Enter превью · Ц цитата · / поиск · Tab тип",
        )
    } else {
        l.tr("↑↓ fragment · a–z slot · Q quote · C copy · P pin · / search · Del","↑↓ — фрагмент · а–я — ячейка · Ц — цитировать · С — копировать · П — закрепить · / — найти · Del")
    };
    p.put(
        row(a, a.height - 3),
        0,
        0,
        &format!("{}:", l.tr("Pocket", "Карман")),
        t.role_fg(Role::Iris),
    );
    p.put(row(a, a.height - 3), 8, 0, hint, t.role_fg(Role::Subtext));
    draw_agents_status(
        row(a, a.height - 2),
        &[
            StatusSegmentStyled {
                text: format!(
                    "{} {}",
                    st.pocket.entries().len(),
                    l.tr("recent", "недавних")
                ),
                role: Some(Role::Text),
                bold: false,
            },
            StatusSegmentStyled {
                text: format!("{} {}", st.slots.len(), l.tr("pinned", "закреплено")),
                role: Some(Role::Subtext),
                bold: false,
            },
            StatusSegmentStyled {
                text: clipboard_label(l).into(),
                role: Some(Role::Muted),
                bold: false,
            },
        ],
        Some(&ModeToggle {
            left: l.tr("Desk", "Пульт").into(),
            right: l.tr("Agent", "Агент").into(),
            right_active: false,
        }),
        t,
        p.b,
    );
    draw_agents_fkeys(
        row(a, a.height - 1),
        &[
            ("F1", l.tr("Search", "Поиск")),
            ("F2", l.tr("New", "Новый")),
            ("F3", l.tr("Changes", "Изменения")),
            ("F4", l.tr("Edit", "Изменить")),
            ("F5", l.tr("Send", "Отправить")),
            ("F6", l.tr("Pocket", "Карман")),
            ("F7", l.tr("Find", "Найти")),
            ("F8", l.tr("Interrupt", "Прервать")),
            ("F9", l.tr("Ribbon", "Лента")),
            ("F10", l.tr("Exit", "Выход")),
        ],
        t,
        p.b,
    );
}
