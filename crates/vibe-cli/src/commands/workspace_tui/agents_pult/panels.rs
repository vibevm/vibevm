#![deny(unsafe_code)]
use super::super::agents_stage::{Request, layout::Preset, menu::Item};
use super::*;
pub(super) fn draw(s: &mut Pult, p: &mut Paint, r: Rect, all: Rect, rows: &[AgentStatusRecord]) {
    let st = &mut s.stage;
    st.layout.toggle = Rect::default();
    st.rail_height = all.height;
    st.layout.dividers.clear();
    st.ru = matches!(p.lang, UiLang::Ru);
    st.sync(rows);
    for (id, info) in &s.info {
        if let Some(session) = st.sessions.get_mut(id) {
            session.branch.clone_from(&info.branch);
        }
    }
    st.layout.area = Rect::new(
        r.x,
        r.y.saturating_add(1),
        r.width,
        r.height.saturating_sub(2),
    );
    let iris = p.style(if st.agent { Role::Gold } else { Role::Iris });
    let normal = p.theme.text();
    if let Some(recovery) = &st.recovery {
        overlay(
            p,
            all,
            p.tr("Profile recovery", "Восстановление профиля"),
            recovery.localized(st.ru),
            recovery.index,
        );
        return;
    }
    if let Some(page) = &st.page {
        let (title, rows) = page.localized(&st.settings, st.ru);
        overlay(p, all, &title, rows, page.row);
        return;
    }
    if st.activated || !st.layout.view.slots.is_empty() {
        let label = match st.layout.view.preset {
            Preset::Focus => p.tr("Focus", "Фокус"),
            Preset::Pair(axis) => {
                if axis.map_or(r.width >= 160, |a| {
                    a == super::super::agents_stage::layout::Axis::Across
                }) {
                    p.tr("Pair · [side] / stack", "Пара · [рядом] / стопкой")
                } else {
                    p.tr("Pair · side / [stack]", "Пара · рядом / [стопкой]")
                }
            }
            Preset::Main(_) => p.tr("Main", "Главный"),
            Preset::Grid(_) => p.tr("Grid", "Сетка"),
            Preset::Custom => p.tr("Custom layout", "Своя раскладка"),
        };
        let header = if st.agent {
            let prefix = if st.layout.zoomed() {
                p.tr("Zoomed", "Развёрнуто")
            } else {
                label
            };
            format!(
                "{prefix} · {}",
                p.tr("Agent · Ctrl+] to Pult", "Агент · Ctrl+] — к пульту")
            )
        } else if st.layout.zoomed() {
            format!(
                "{} · {label}",
                p.tr("Zoomed · Z — restore", "Развёрнуто · Z — вернуть")
            )
        } else {
            format!(
                "{label} · {} · Ctrl+E · Z · Shift+F10",
                p.tr("Console · V View", "Пульт · V Вид")
            )
        };
        let header = if !st.agent {
            format!("{header} · {}", p.tr("Presets", "Заготовки"))
        } else {
            header
        };
        p.line(r, 0, header, iris);
        let previous = std::mem::take(&mut st.sizes);
        for (slot, mut cell) in st.layout.render_cells() {
            if cell.right() < st.layout.area.right() && cell.width > 0 {
                cell.width -= 1;
                for y in cell.y..cell.bottom() {
                    p.buf
                        .set_string(cell.right(), y, p.glyph("|", "│"), p.theme.dim());
                }
            }
            if cell.bottom() < st.layout.area.bottom() && cell.height > 0 {
                cell.height -= 1;
                p.buf.set_string(
                    cell.x,
                    cell.bottom(),
                    p.glyph("-", "─").repeat(cell.width as usize),
                    p.theme.dim(),
                );
            }
            if cell.is_empty() {
                continue;
            }
            let focus = slot == st.layout.view.focus && !st.layout.rail;
            let style = if focus { iris } else { p.theme.dim() };
            let marker = if focus { ">" } else { " " };
            let Some(id) = st.layout.view.slots.get(&slot) else {
                p.line(
                    cell,
                    0,
                    format!(
                        "{marker}{slot} · {}",
                        p.tr(
                            "Empty · Enter in roster to place here",
                            "Пусто · Enter в «Составе» — поставить сюда"
                        )
                    ),
                    style,
                );
                continue;
            };
            let Some(session) = st.sessions.get(id) else {
                p.line(cell, 0, &id.key().id, style);
                continue;
            };
            let title = if session.title.is_empty() {
                &id.key().id
            } else {
                &session.title
            };
            let depth = std::env::var("VIBE_MUX_DEPTH")
                .ok()
                .and_then(|d| d.parse::<u32>().ok())
                .filter(|d| *d > 0)
                .map(|d| format!(" L{}", d.saturating_add(1)))
                .unwrap_or_default();
            p.line(cell, 0, format!("{marker}{slot}{depth} · {title}"), style);
            if !session.queue.is_empty() {
                p.line(
                    cell,
                    0,
                    format!(
                        "{marker}{slot} · {}: {} · {title}",
                        p.tr("queued", "в очереди"),
                        session.queue.len()
                    ),
                    style,
                );
            }
            if !session.delivery_notice.is_empty() {
                p.line(
                    cell,
                    0,
                    format!("{} · {title}", session.delivery_notice),
                    style,
                );
            }
            if let Some((_, strip, _)) = &session.consent {
                p.line(
                    cell,
                    0,
                    format!("{strip:<width$}", width = cell.width as usize),
                    iris,
                );
            }
            if session.sleeping {
                p.line(
                    cell,
                    1,
                    p.tr(
                        "Sleeping · Enter to wake",
                        "Агент спит · Enter — разбудить и продолжить сессию",
                    ),
                    normal,
                );
                continue;
            }
            if !st.live(id) {
                p.line(cell, 1, p.tr("Restart", "Перезапустить"), normal);
                if session.resumable {
                    p.line(cell, 2, p.tr("Resume session", "Продолжить сессию"), normal)
                }
                continue;
            }
            let mut body = Rect::new(cell.x, cell.y + 1, cell.width, cell.height - 1);
            if let Some(find) = &session.display.find
                && body.height >= 3
            {
                body.height -= 1;
                p.line(
                    cell,
                    usize::from(cell.height - 1),
                    format!(
                        "{} {} | {}",
                        p.tr("Find", "Найти"),
                        find.counter(),
                        find.query
                    ),
                    iris,
                );
            }
            st.sizes.insert(id.clone(), body);
            if let Some(term) = &session.terminal
                && let Ok(t) = term.lock()
            {
                if !session.display.cropped && previous.get(id) != Some(&body) && body.height >= 2 {
                    st.requests
                        .push_back(Request::TakeSize(st.target(id), body))
                }
                session.display.draw(
                    &t,
                    p.buf,
                    body,
                    &st.settings.appearance,
                    focus,
                    p.ascii,
                    st.ru,
                )
            } else {
                p.line(
                    cell,
                    1,
                    p.tr("Waiting for terminal", "Ожидание терминала"),
                    p.theme.dim(),
                )
            }
        }
    } else {
        stage::draw(s, p, r, rows)
    }
    let st = &mut s.stage;
    let mut status = st.status_line();
    if let Some(h) = &st.hints
        && let Some(hit) = h.hits.get(h.active)
    {
        status = format!("[{}] {} · {status}", hit.label, hit.raw);
    }
    let switch = match (p.ascii, st.agent) {
        (true, true) => p.tr("Pult | [Agent]", "Пульт | [Агент]"),
        (true, false) => p.tr("[Pult] | Agent", "[Пульт] | Агент"),
        _ => p.tr("Pult | Agent", "Пульт | Агент"),
    };
    if st.activated && st.dialog.is_none() {
        if status.is_empty() && !st.agent && st.layout.view.preset == Preset::Focus {
            status = p
                .tr(
                    "Enter — enter agent · 1 2 3 — answer from Pult · Ctrl+] — to Pult",
                    "Enter — войти в агента · 1 2 3 — ответить с пульта · Ctrl+] — к пульту",
                )
                .into();
        }
        status = if status.is_empty() {
            switch.into()
        } else {
            format!("{switch} · {status}")
        };
    }
    if !status.is_empty() {
        let text = super::super::agents_bridge::display_text(&status, p.ascii, p.lang);
        let mut lines = vec![String::new()];
        for word in text.split_whitespace() {
            let line = lines.last_mut().unwrap();
            if line.is_empty() {
                line.push_str(word)
            } else if line.chars().count() + 1 + word.chars().count() <= all.width as usize {
                line.push(' ');
                line.push_str(word)
            } else {
                lines.push(word.to_owned())
            }
        }
        if st.agent {
            lines.push(p.tr("Ctrl+] — to Pult", "Ctrl+] — к пульту").into());
        }
        let y = all.height.saturating_sub(lines.len() as u16);
        st.rail_height = y;
        let toggle = switch;
        if lines[0].starts_with(toggle) {
            st.layout.toggle = Rect::new(all.x, all.y + y, toggle.chars().count() as u16, 1);
        }
        p.clear(Rect::new(all.x, all.y + y, all.width, all.height - y));
        for (i, line) in lines.iter().enumerate() {
            p.line(all, y as usize + i, line, iris);
            if i == 0 && !p.ascii && line.starts_with(toggle) && y < all.height {
                let split = p.tr("Pult", "Пульт").chars().count() as u16;
                for x in 0..st.layout.toggle.width.min(all.width) {
                    let active = if st.agent { x >= split + 3 } else { x < split };
                    p.buf[(all.x + x, all.y + y)].set_style(if active {
                        iris.add_modifier(Modifier::BOLD)
                    } else {
                        p.theme.dim()
                    });
                }
            }
        }
    }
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
                .intersection(all);
            let web = h.web();
            let w = 50.min(pane.width);
            let height = pane.height.min(if st.unc {
                4
            } else if web {
                9
            } else {
                11
            });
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
    if let Some(m) = &st.message {
        let w = all.width.min(76);
        let h = all.height.min(28);
        let rect = Rect::new(
            all.x + (all.width - w) / 2,
            all.y + (all.height - h) / 2,
            w,
            h,
        );
        let rect = panel(p, rect);
        p.line(
            rect,
            0,
            p.tr(
                "Message · F2 / Ctrl+Enter send",
                "Сообщение · F2 / Ctrl+Enter — отправить",
            ),
            iris,
        );
        for (i, line) in st.message_rows(m).iter().enumerate() {
            p.line(rect, i + 1, line, normal);
        }
        return;
    }
    if let Some(d) = &st.dialog {
        if d.guard.is_some() {
            let y = all.height.saturating_sub(1);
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
fn overlay(p: &mut Paint, r: Rect, title: &str, rows: Vec<String>, index: usize) {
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
    use ratatui_core::{symbols::border, widgets::Widget};
    use ratatui_widgets::{
        block::{Block, Padding},
        clear::Clear,
    };
    let mut block = Block::bordered()
        .style(p.theme.panel())
        .padding(Padding::horizontal(1));
    if p.ascii {
        block = block.border_set(border::Set {
            top_left: "+",
            top_right: "+",
            bottom_left: "+",
            bottom_right: "+",
            vertical_left: "|",
            vertical_right: "|",
            horizontal_top: "-",
            horizontal_bottom: "-",
        });
    }
    let inner = block.inner(area);
    Clear.render(area, p.buf);
    block.render(area, p.buf);
    inner
}
