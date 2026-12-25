#![deny(unsafe_code)]
use super::super::agents_stage::{Request, layout::Preset};
use super::*;

pub(super) fn draw(s: &mut Pult, p: &mut Paint, r: Rect, all: Rect, rows: &[AgentStatusRecord]) {
    let pult_depth = s.depth;
    let st = &mut s.stage;
    st.presets_rect = None;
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
        overlays::overlay(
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
        overlays::overlay(p, all, &title, rows, page.row);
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
            let hint = if st.pass_all {
                p.tr(
                    "Agent · Pass-through · F12 to unlock",
                    "Агент · Проброс · F12 — вернуть внешний",
                )
            } else {
                p.tr("Agent · Ctrl+] to Desk", "Агент · Ctrl+] — к пульту")
            };
            format!("{prefix} · {hint}")
        } else if st.layout.zoomed() {
            format!(
                "{} · {label}",
                p.tr("Zoomed · Z — restore", "Развёрнуто · Z — вернуть")
            )
        } else {
            format!(
                "{label} · {} · Ctrl+E · Z · Shift+F10",
                p.tr("Desk · V View", "Пульт · V Вид")
            )
        };
        let header = if !st.agent {
            use unicode_width::UnicodeWidthStr;
            let presets = p.tr("Presets", "Заготовки");
            let prefix = format!("{header} · ");
            if r.height > 0 {
                let pre_w =
                    super::super::agents_bridge::display_text(&prefix, p.ascii, p.lang).width();
                let lbl_w =
                    super::super::agents_bridge::display_text(presets, p.ascii, p.lang).width();
                let rw = usize::from(r.width);
                let x = r.x.saturating_add(pre_w.min(rw) as u16);
                let w = lbl_w.min(rw.saturating_sub(pre_w)) as u16;
                st.presets_rect = Some(Rect::new(x, r.y, w, 1));
            }
            format!("{prefix}{presets}")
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
            let depth = pane_depth_tag(pult_depth, Some(session));
            p.line(cell, 0, format!("{marker}{slot}{depth} · {title}"), style);
            if !session.queue.is_empty() {
                p.line(
                    cell,
                    0,
                    format!(
                        "{marker}{slot}{depth} · {}: {} · {title}",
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
                    format!(
                        "{marker}{slot}{depth} · {} · {title}",
                        session.delivery_notice
                    ),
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
    let switch = match (p.ascii, st.agent) {
        (true, true) => p.tr("Desk | [Agent]", "Пульт | [Агент]"),
        (true, false) => p.tr("[Desk] | Agent", "[Пульт] | Агент"),
        _ if st.status.contains('→') => p.tr("Desk · Agent", "Пульт · Агент"),
        _ => p.tr("Desk | Agent", "Пульт | Агент"),
    };
    let mut status = if st.message.is_some() {
        p.tr(
            "F2 / Ctrl+Enter send · F5 to · F6 Pocket · Esc close",
            "F2 / Ctrl+Enter — отправить · F5 кому · F6 Карман · Esc закрыть",
        )
        .into()
    } else {
        let mut s_line = st.status_line();
        if let Some(h) = &st.hints
            && let Some(hit) = h.hits.get(h.active)
        {
            s_line = format!("[{}] {} · {s_line}", hit.label, hit.raw);
        }
        s_line
    };
    if (st.activated || st.message.is_some()) && st.dialog.is_none() {
        if st.message.is_none()
            && status.is_empty()
            && !st.agent
            && st.layout.view.preset == Preset::Focus
        {
            status = p
                .tr(
                    "Enter — enter agent · 1 2 3 — answer from Desk · Ctrl+] — to Desk",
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
        let back = p.tr("Ctrl+] — to Desk", "Ctrl+] — к пульту");
        if st.agent && !st.pass_all && st.message.is_none() {
            let body = status
                .strip_prefix(switch)
                .unwrap_or(&status)
                .trim_start_matches(" · ");
            let hints = body
                .split(" · ")
                .filter(|h| !h.is_empty() && *h != back)
                .collect::<Vec<_>>();
            status = [switch, back]
                .into_iter()
                .chain(hints)
                .collect::<Vec<_>>()
                .join(" · ");
        }
        let display = |s: &str| super::super::agents_bridge::display_text(s, p.ascii, p.lang);
        let mut line = display(&status);
        while unicode_width::UnicodeWidthStr::width(line.as_str()) > usize::from(all.width) {
            let Some((shorter, _)) = status.rsplit_once(" · ") else {
                line = clip_status(&line, all.width.into(), p.ascii);
                break;
            };
            status.truncate(shorter.len());
            line = display(&status);
        }
        let y = all.height.saturating_sub(1);
        st.rail_height = y;
        let toggle = switch;
        if line.starts_with(toggle) {
            st.layout.toggle = Rect::new(all.x, all.y + y, toggle.chars().count() as u16, 1);
        }
        p.clear(Rect::new(all.x, all.y + y, all.width, all.height - y));
        p.line(all, y as usize, &line, iris);
        if !p.ascii && line.starts_with(toggle) && y < all.height {
            let split = p.tr("Desk", "Пульт").chars().count() as u16;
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
    overlays::draw_popups(s, p, r, all);
}

pub(super) fn pane_depth_tag(
    pult_depth: u32,
    session: Option<&super::super::agents_stage::Session>,
) -> String {
    let env_level = std::env::var("VIBE_MUX_DEPTH")
        .ok()
        .and_then(|d| d.parse::<u32>().ok())
        .map_or(1, |d| d.saturating_add(1));
    let outer = pult_depth.max(env_level);
    let level = if pult_depth == 0 && session.is_some_and(session_runs_vibe) {
        outer.saturating_add(1)
    } else {
        outer
    };
    if level >= 2 {
        format!(" L{level}")
    } else {
        String::new()
    }
}

pub(super) fn clip_status(text: &str, width: usize, ascii: bool) -> String {
    use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};
    let suffix = if ascii { "..." } else { "…" };
    let mut left = width.saturating_sub(suffix.width());
    let mut out = String::new();
    for c in text.chars() {
        let Some(rest) = left.checked_sub(c.width().unwrap_or(0)) else {
            break;
        };
        left = rest;
        out.push(c);
    }
    out.extend(suffix.chars().take(width));
    out
}
