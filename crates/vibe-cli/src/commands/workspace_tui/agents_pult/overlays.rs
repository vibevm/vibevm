#![deny(unsafe_code)]
use super::super::agents_stage::menu::Item;
use super::*;

pub(super) fn draw_popups(s: &mut Pult, p: &mut Paint, r: Rect, all: Rect) {
    let st = &mut s.stage;
    let iris = p.style(if st.agent { Role::Gold } else { Role::Iris });
    let normal = p.theme.text();
    if let Some(h) = &st.hints {
        for hit in &h.hits {
            if hit.x < all.right() && hit.y < all.bottom() {
                let badge = if hit.picked {
                    format!("*{}", hit.label)
                } else {
                    format!("[{}]", hit.label)
                };
                let left = hit.x.saturating_sub(badge.chars().count() as u16);
                let x = if left >= r.x && (left..hit.x).all(|x| p.buf[(x, hit.y)].symbol() == " ") {
                    left
                } else {
                    hit.x
                };
                p.buf.set_stringn(
                    x,
                    hit.y,
                    badge,
                    (all.right() - x) as usize,
                    iris.add_modifier(Modifier::REVERSED),
                );
            }
        }
    }
    if let Some(h) = &st.link {
        if h.x < all.right() && h.y < all.bottom() {
            p.buf[(h.x, h.y)].set_style(iris.add_modifier(Modifier::REVERSED));
        }
        if st.link_popup {
            let pane = st
                .sizes
                .get(&h.target.0)
                .copied()
                .unwrap_or(r)
                .intersection(Rect::new(r.x, r.y, r.width, st.rail_height.min(r.height)));
            let web = h.web();
            let w = 50.min(pane.width);
            let height = pane.height.min(if st.unc {
                4
            } else if web {
                9
            } else {
                11
            });
            if w > 0 && height > 0 {
                let rect = panel(
                    p,
                    Rect::new(
                        h.x.max(pane.x).min(pane.right() - w),
                        h.y.saturating_add(1)
                            .max(pane.y)
                            .min(pane.bottom() - height),
                        w,
                        height,
                    ),
                );
                p.line(rect, 0, &h.raw, iris);
                if st.unc {
                    p.line(
                        rect,
                        1,
                        p.tr(
                            "Network path · Enter allow · Esc stop",
                            "Сетевой путь · Enter да · Esc нет",
                        ),
                        normal,
                    );
                } else if web {
                    p.line(
                        rect,
                        1,
                        p.tr("Enter Open in browser", "Enter Открыть в браузере"),
                        iris,
                    );
                    if let Some(preview) = &st.preview
                        && let Ok(data) = preview.lock()
                        && let Some(text) = data.as_ref()
                    {
                        p.line(rect, 2, text, normal);
                    }
                    p.line(rect, 3, p.tr("D Add to Pocket", "В Взять в Карман"), normal);
                    p.line(
                        rect,
                        4,
                        p.tr("W Quote in Message", "Ц Цитировать в сообщение"),
                        normal,
                    );
                    p.line(rect, 5, p.tr("R Copy URL", "К Копировать URL"), normal);
                    p.line(
                        rect,
                        6,
                        p.tr("Tab next link · Esc", "Tab — следующая ссылка · Esc"),
                        normal,
                    );
                } else {
                    let labels = if st.ru {
                        [
                            "Enter Открыть в редакторе",
                            "Alt+Enter Открыть рядом с агентом",
                            "В Взять в Карман",
                            "Ц Цитировать в сообщение",
                            "Ф Показать в 2 Файлы",
                            "Ж История строки в 4 Журнал",
                            "К Копировать путь",
                            "Tab — следующая ссылка · Esc",
                        ]
                    } else {
                        [
                            "Enter Open in editor",
                            "Alt+Enter Open next to agent",
                            "D Add to Pocket",
                            "W Quote in Message",
                            "A Show in 2 Files",
                            "; Line history in 4 Log",
                            "R Copy path",
                            "Tab next link · Esc",
                        ]
                    };
                    for (i, label) in labels.iter().enumerate() {
                        p.line(rect, i + 1, label, normal);
                    }
                }
            }
        }
    }
    if let Some(m) = &st.message {
        let rail_w = r.x.saturating_sub(all.x).saturating_sub(1);
        let reserve_full_footer = u16::from(rail_w < 34 && all.width >= 34 && s.view == View::All);
        let stage_h = st
            .rail_height
            .min(r.height)
            .saturating_sub(reserve_full_footer);
        let top_keep = if stage_h >= 20 { 2 } else { 0 };
        let stage_area = Rect::new(
            r.x,
            r.y + top_keep,
            r.width,
            stage_h.saturating_sub(top_keep),
        );
        if !stage_area.is_empty() {
            let content = st.message_rows_for(m, p.ascii);
            let needed_h = (content.len() as u16).saturating_add(3).max(22);
            let w = stage_area.width.min(82);
            let h = stage_area.height.min(needed_h);
            let rect = Rect::new(
                stage_area.x + (stage_area.width - w) / 2,
                stage_area.y + (stage_area.height - h) / 2,
                w,
                h,
            );
            let inner = panel(p, rect);
            p.line(
                inner,
                0,
                p.tr(
                    "Message · F2 / Ctrl+Enter send",
                    "Сообщение · F2 / Ctrl+Enter — отправить",
                ),
                iris,
            );
            for (i, line) in content.iter().enumerate() {
                p.line(inner, i + 1, line, normal);
            }
        }
        return;
    }
    if let Some(d) = &st.dialog {
        if d.guard.is_some() {
            let y = all.height.saturating_sub(1);
            st.rail_height = y;
            p.clear(Rect::new(all.x, all.y + y, all.width, 1));
            p.line(all, y as usize, &d.title, iris);
            return;
        }
        let rows = d
            .rows
            .iter()
            .map(|(label, item)| match item {
                Item::Pick(id) if s.sets.sets().iter().any(|set| set.members.contains(id)) => {
                    format!("★ {label}")
                }
                Item::Rename(_) => format!("{}▏", d.rename.as_deref().unwrap_or_default()),
                _ => label.clone(),
            })
            .collect();
        overlay(p, all, &d.title, rows, d.index)
    }
}

pub(super) fn overlay(p: &mut Paint, r: Rect, title: &str, rows: Vec<String>, index: usize) {
    use unicode_width::UnicodeWidthStr;
    if r.is_empty() {
        return;
    }
    for y in r.y..r.bottom() {
        for x in r.x..r.right() {
            p.buf[(x, y)].reset();
        }
    }
    p.clear(r);
    p.line(r, 0, title, p.style(Role::Iris));
    let capacity = r.height.saturating_sub(2) as usize;
    let start = (index + 1).saturating_sub(capacity);
    for (i, row) in rows.iter().enumerate().skip(start).take(capacity) {
        let marker = if i == index { ">" } else { " " };
        let line = format!("{marker} {row}");
        let width = if p.ascii {
            super::super::agents_bridge::display_text(&line, true, p.lang).width()
        } else {
            line.width()
        };
        p.line(
            Rect {
                width: width.min(r.width as usize) as u16,
                ..r
            },
            i - start + 1,
            line,
            if i == index {
                p.style(Role::Iris).add_modifier(Modifier::REVERSED)
            } else {
                p.theme.text()
            },
        )
    }
    let footer = if title == "Profile recovery" || title == "Восстановление профиля"
    {
        p.tr(
            if p.ascii {
                " Up/Down Select   Enter Confirm   C Copy command   Esc Exit"
            } else {
                " ↑/↓ Select   Enter Confirm   C Copy command   Esc Exit"
            },
            if p.ascii {
                " Вверх/Вниз Выбор   Enter Подтвердить   C Копировать команду   Esc Выйти"
            } else {
                " ↑/↓ Выбор   Enter Подтвердить   C Копировать команду   Esc Выйти"
            },
        )
    } else {
        p.tr(
            if p.ascii {
                " Up/Down Select   Enter Confirm   Esc Close"
            } else {
                " ↑/↓ Select   Enter Confirm   Esc Close"
            },
            if p.ascii {
                " Вверх/Вниз Выбор   Enter Подтвердить   Esc Закрыть"
            } else {
                " ↑/↓ Выбор   Enter Подтвердить   Esc Закрыть"
            },
        )
    };
    p.line(
        r,
        r.height as usize - 1,
        {
            let hint = super::super::agents_bridge::display_text(footer, p.ascii, p.lang);
            let hint = if hint.width() > r.width as usize {
                p.tr(" Enter OK   Esc Close", " Enter Выбор   Esc Закрыть")
            } else {
                &hint
            };
            format!("{hint:<width$}", width = r.width as usize)
        },
        p.theme.status_bar(),
    );
}

fn panel(p: &mut Paint, area: Rect) -> Rect {
    use crate::commands::tree::tui::ui::system::panel::Panel;
    Panel::paint_plain(area, p.ascii, p.theme, p.buf)
}
