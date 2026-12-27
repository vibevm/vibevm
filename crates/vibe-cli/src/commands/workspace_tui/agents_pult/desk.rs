#![deny(unsafe_code)]
use super::super::agents_stage::{Stage, layout::Preset};
use super::*;
use crate::commands::tree::tui::ui::{
    editor_chrome::*,
    system::panel::{ChromePanelSpec, Panel},
};
use ratatui_core::text::{Line, Span};
fn ribbon(l: UiLang) -> AgentsRibbonSpec {
    let tabs = [
        ('A', 'А', "Agent", "Агент"),
        ('T', 'Т', "Text", "Текст"),
        ('V', 'В', "View", "Вид"),
        ('R', 'П', "Review", "Проверка"),
    ]
    .into_iter()
    .map(|(en, ru, a, b)| AgentsRibbonTab {
        key: if l == UiLang::Ru { ru } else { en },
        label: l.tr(a, b).into(),
    })
    .collect();
    let groups = [
        (
            27,
            "Launch",
            "Запуск",
            "+ New   From task",
            "+ Новый   Из задачи",
            "Repeat ×N   Templates",
            "Повторить ×N  Шаблоны",
        ),
        (
            23,
            "Control",
            "Управление",
            "Enter   Interrupt",
            "Войти   Прервать",
            "Continue   Reply",
            "Продолжить   Ответ",
        ),
        (
            24,
            "Context",
            "Контекст",
            "Send   Fork",
            "Передать   Ответвить",
            "Resume   Snapshot",
            "Возобновить   Снимок",
        ),
        (
            21,
            "Attention",
            "Внимание",
            "Next waiting",
            "Следующий ждущий",
            "Read   Mute",
            "Прочитано   Тише",
        ),
        (
            20,
            "Result",
            "Итог",
            "Changes   PR",
            "Изменения   PR",
            "Merge   Remove",
            "Слить   Убрать",
        ),
    ]
    .into_iter()
    .map(|(width, a, b, c, d, e, f)| AgentsRibbonGroup {
        width,
        label: l.tr(a, b).into(),
        row1: vec![l.tr(c, d).into()],
        row2: vec![l.tr(e, f).into()],
    })
    .collect();
    AgentsRibbonSpec {
        tabs,
        groups,
        active_tab: 0,
        expanded: true,
        right_context: String::new(),
        all_commands_label: l.tr("All commands", "Все команды").into(),
    }
}
fn keys(b: &mut Buffer, t: &Theme, l: UiLang, a: Rect) {
    draw_agents_fkeys(
        a,
        &[
            ("F1", l.tr("Search", "Поиск")),
            ("F2", l.tr("New", "Новый")),
            ("F3", l.tr("Changes", "Изменения")),
            ("F4", l.tr("Inspector", "Инспектор")),
            ("F5", l.tr("Send", "Отправить")),
            ("F6", l.tr("Pocket", "Карман")),
            ("F7", l.tr("Find", "Найти")),
            ("F8", l.tr("Interrupt", "Прервать")),
            ("F9", l.tr("Ribbon", "Лента")),
            ("F10", l.tr("Exit", "Выход")),
        ],
        t,
        b,
    );
}
pub(super) fn active(s: &Pult, a: Rect) -> bool {
    let st = &s.stage;
    a.width >= 60
        && a.height >= 18
        && st.activated
        && !st.agent
        && st.message.is_none()
        && st.page.is_none()
        && st.recovery.is_none()
        && !st.layout.zoomed()
        && matches!(st.layout.view.preset, Preset::Focus | Preset::Grid(_))
        && st.link.is_none()
        && st.status.is_empty()
        && st
            .layout
            .current()
            .and_then(|id| st.sessions.get(id))
            .is_some_and(|v| v.terminal.is_some() && !session_runs_vibe(v))
}
pub(super) fn grid(s: &Pult) -> bool {
    matches!(s.stage.layout.view.preset, Preset::Grid(_))
}
fn badge(p: &Paint, r: &AgentStatusRecord, now: u64, grid: bool) -> (&'static str, Role, String) {
    let (g, c, label) = match r.label().group {
        RailGroup::WaitingForYou => (
            p.glyph("!", "◆"),
            Role::Love,
            p.tr("waiting", if grid { "ждёт" } else { "ждёт вас" }),
        ),
        RailGroup::ReadyForReview => (p.glyph("+", "✓"), Role::Success, p.tr("ready", "готов")),
        RailGroup::Working if r.attention_state == AttentionState::Unknown => {
            ("?", Role::Muted, p.tr("unknown", "неизвестно"))
        }
        RailGroup::Working => (p.glyph("*", "⠹"), Role::Foam, p.tr("working", "работает")),
        RailGroup::Finished => ("-", Role::Muted, p.tr("finished", "завершён")),
    };
    let sec = now.saturating_sub(r.state_started_ms) / 1000;
    let time = if sec == 0 {
        String::new()
    } else {
        format!(" {}:{:02}", sec / 60, sec % 60)
    };
    (g, c, format!("{label}{time}"))
}
pub(super) fn frame(
    p: &mut Paint,
    cell: Rect,
    slot: u32,
    focus: bool,
    st: &Stage,
    id: Option<&SetMember>,
    rows: &[AgentStatusRecord],
    info: &BTreeMap<SetMember, CardInfo>,
    now: u64,
    depth: u32,
) -> Rect {
    let t = p.theme;
    let grid = matches!(st.layout.view.preset, Preset::Grid(_));
    let sess = id.and_then(|m| st.sessions.get(m));
    let r = rows.iter().find(|r| Some(&SetMember::agent(r)) == id);
    let tag = super::panels::pane_depth_tag(depth, sess);
    let (glyph, role, state) =
        r.map(|r| badge(p, r, now, grid))
            .unwrap_or(("", Role::Muted, String::new()));
    let mut name = sess.map(|v| v.title.clone()).unwrap_or_default();
    if name.is_empty() {
        name = id
            .map(|m| m.key().id.clone())
            .unwrap_or_else(|| slot.to_string());
    }
    let mut detail = String::new();
    if let Some(v) = sess {
        if let Some((_, strip, _)) = &v.consent {
            name = strip.to_string();
        } else if !v.delivery_notice.is_empty() {
            name = format!("{} · {name}", v.delivery_notice);
        } else if !v.queue.is_empty() {
            name = format!(
                "{}: {} · {name}",
                p.tr("queued", "в очереди"),
                v.queue.len()
            );
        }
        if let Some(provider) = v.provider {
            detail = format!(" · {}", provider.slug());
        }
        if !grid && !v.branch.is_empty() {
            detail.push_str(&format!(" · ⎇ {}", v.branch));
            if let Some(row) = r {
                detail.push_str(&format!(" · {}", row.owner.workspace.worktree_id));
            }
        }
    }
    let prefix = if !tag.is_empty()
        || sess.is_some_and(|v| !v.delivery_notice.is_empty())
        || matches!(st.layout.view.preset, Preset::Pair(_))
    {
        format!("{}{slot}{tag} · ", if focus { ">" } else { " " })
    } else {
        format!(" {glyph} ")
    };
    let clean = |s: &str| super::super::agents_bridge::display_text(s, p.ascii, p.lang);
    let foot = if focus && !st.agent && st.message.is_none() {
        if grid {
            p.tr(
                "Enter — enter · 1 2 3 — reply · Z",
                "Enter — войти · 1 2 3 — ответ · Z",
            )
        } else {
            p.tr(
                "Enter — enter agent · 1 2 3 — answer from Desk · Ctrl+] — to Desk",
                "Enter — войти в агента · 1 2 3 — ответить с пульта · Ctrl+] — к пульту",
            )
        }
    } else if grid {
        id.and_then(|id| info.get(id))
            .map_or("", |v| v.status.as_str())
    } else {
        ""
    };
    Panel::paint_chrome(
        cell,
        ChromePanelSpec {
            left_title: Line::from(vec![
                Span::styled(clean(&prefix), t.role_fg(role)),
                Span::styled(clean(&name), t.role_fg_bold(Role::Text)),
                Span::styled(clean(&format!("{detail} ")), t.dim()),
            ]),
            right_title: (!state.is_empty())
                .then(|| Line::styled(format!(" {state} "), t.role_fg_bold(role))),
            bottom_right: (!foot.is_empty()).then(|| {
                Line::styled(
                    clean(&format!(" {foot} ")),
                    if grid {
                        t.role_fg(if focus { Role::Iris } else { Role::Gold })
                    } else {
                        t.dim()
                    },
                )
            }),
            border_style: if focus {
                t.role_fg(if st.agent { Role::Gold } else { Role::Iris })
            } else {
                t.dim()
            },
            bg: t.base(),
            rounded: true,
            focused: focus,
            inset_x: 1,
        },
        t,
        p.buf,
    )
    .inner
}
pub(super) fn total(s: &Pult, v: &VisibleGroups) -> usize {
    v.total.saturating_sub(
        v.groups
            .get(&RailGroup::Finished)
            .into_iter()
            .flatten()
            .filter(|id| {
                s.stage
                    .sessions
                    .get(id)
                    .is_some_and(|session| session.hosted && session.ended)
            })
            .count(),
    )
}
pub(super) fn roster(p: &mut Paint, a: Rect, total: usize, waiting: usize) {
    p.buf.set_style(a, p.theme.surface_band());
    let summary = format!(
        "{total} · {waiting} {}",
        p.tr("waiting", rail::waiting_verb(waiting))
    );
    p.line(
        a,
        0,
        format!(" {}", p.tr("Roster", "Состав")),
        p.theme.role_fg_bold(Role::Text),
    );
    let w = summary.chars().count() as u16 + 1;
    if w + 9 <= a.width {
        p.line(
            Rect::new(a.right() - w, a.y, w, 1),
            0,
            summary,
            p.style(Role::Love),
        );
    }
}
pub(super) fn mini(s: &Pult, p: &mut Paint, a: Rect, rows: &[AgentStatusRecord]) {
    let v = s.project(rows);
    let a = Rect { width: 5, ..a };
    p.buf.set_style(a, p.theme.surface_band());
    p.line(a, 0, "  +", p.style(Role::Iris));
    let mut y = 2;
    for g in [
        RailGroup::WaitingForYou,
        RailGroup::ReadyForReview,
        RailGroup::Working,
        RailGroup::Finished,
    ] {
        let Some(items) = v.groups.get(&g) else {
            continue;
        };
        if items.is_empty() {
            continue;
        }
        if g == RailGroup::Finished {
            p.line(a, y, format!(" ▸{}", items.len()), p.theme.dim());
            break;
        }
        for id in items {
            if y + 3 >= a.height as usize {
                break;
            }
            if let Some(r) = rows.iter().find(|r| SetMember::agent(r) == *id) {
                let (glyph, role, _) = badge(p, r, s.now_ms, true);
                draw_card_frame(
                    Rect::new(a.x, a.y + y as u16, 5, 1),
                    role,
                    s.selected() == Some(id),
                    p.theme,
                    p.buf,
                );
                p.line(a, y, format!("▌ {glyph}"), p.style(role));
                y += 1;
            }
        }
        y += 1;
    }
    p.line(
        a,
        a.height as usize - 2,
        format!(" {}", total(s, &v)),
        p.theme.text(),
    );
    p.line(
        a,
        a.height as usize - 1,
        format!(" {}!", v.waiting),
        p.style(Role::Love),
    );
}
pub(super) fn chrome(s: &mut Pult, p: &mut Paint, a: Rect, rows: &[AgentStatusRecord]) -> Rect {
    let t = p.theme;
    let l = p.lang;
    let grid = grid(s);
    let id = s.stage.layout.current().unwrap();
    let name = s.stage.title(id).to_string();
    let info = s.info.get(id);
    let mut spec = ribbon(l);
    spec.expanded = !grid;
    let grid_title = if s.stage.layout.view.preset == Preset::Grid(3) {
        l.tr("Grid 3×3", "Сетка 3×3")
    } else {
        l.tr("Grid 2×2", "Сетка 2×2")
    };
    spec.right_context = if grid {
        grid_title.into()
    } else {
        name.clone()
    };
    let rh = agents_ribbon_height(a.width, a.height, !grid);
    spec.right_context.push_str(p.glyph(" v", " ▾"));
    draw_agents_ribbon(Rect { height: rh, ..a }, &spec, t, p.buf);
    let mut parts = vec![];
    let mut add = |text: String, role| {
        parts.push(StatusSegmentStyled {
            text,
            role: Some(role),
            bold: false,
        })
    };
    let mut hint = String::new();
    let pause = s.stage.paused.as_ref().map(|_| {
        format!(
            "{} {}",
            p.glyph("||", "‖"),
            l.tr("automation paused", "автоматизации на паузе")
        )
    });
    if grid {
        add(grid_title.into(), Role::Text);
        add(format!("{} {name}", l.tr("focus", "в фокусе")), Role::Text);
        let v = s.project(rows);
        add(
            format!(
                "{} {}",
                v.waiting,
                l.tr("waiting", rail::waiting_verb(v.waiting))
            ),
            Role::Love,
        );
        if let Some(text) = &pause {
            add(text.clone(), Role::Warning);
        }
        let n = v.groups.get(&RailGroup::Working).map_or(0, Vec::len);
        add(format!("{n} {}", l.tr("working", "работают")), Role::Foam);
        if let Some(id) = v
            .groups
            .get(&RailGroup::ReadyForReview)
            .and_then(|r| r.first())
        {
            add(
                format!("{} {} ●", s.stage.title(id), l.tr("ready", "готов")),
                Role::Success,
            );
        }
        hint=l.tr("Grid: Alt+arrows — switch panes · Z — zoom · Enter — enter · drop a roster card on a pane","Сетка: Alt+стрелки — между окнами · Z — развернуть · Enter — войти · карточку из «Состава» можно бросить на окно").into();
    } else {
        add(name.clone(), Role::Text);
        if let Some(r) = rows.iter().find(|r| SetMember::agent(r) == *id) {
            let (_, role, label) = badge(p, r, s.now_ms, false);
            add(label, role);
            if let Some(cmd) = &r.lead.details.tool_input
                && r.label().group == RailGroup::WaitingForYou
            {
                hint = format!(
                    "{name} {}: {cmd}  ·  {}",
                    l.tr("awaits permission", "ждёт разрешения"),
                    l.tr("1 Yes  ·  2 Always  ·  3 No", "1 Да  ·  2 Всегда  ·  3 Нет")
                );
            }
        }
        if let Some(i) = info {
            if !i.branch.is_empty() {
                add(format!("{} {}", p.glyph("@", "⎇"), i.branch), Role::Subtext);
            }
            if !i.changes.is_empty() {
                add(i.changes.clone(), Role::Success);
            }
        }
        if let Some(text) = &pause {
            add(text.clone(), Role::Warning);
        }
        if let Some(i) = info {
            for x in i.extra.split(" · ").filter(|x| {
                !x.is_empty()
                    && (pause.is_none()
                        || !i.extra.contains(" · ")
                        || x.starts_with(l.tr("context", "контекст")))
            }) {
                add(x.into(), Role::Subtext);
            }
        }
    }
    if let Some(h) = &s.stage.hints
        && let Some(hit) = h.hits.get(h.active)
    {
        hint = format!("[{}] {}", hit.label, hit.raw);
    }
    let line = |n| Rect::new(a.x, a.bottom() - n, a.width, 1);
    p.line(
        line(3),
        0,
        hint,
        p.style(if grid { Role::Iris } else { Role::Gold }),
    );
    let mode = ModeToggle {
        left: l.tr("Desk", "Пульт").into(),
        right: l.tr("Agent", "Агент").into(),
        right_active: false,
    };
    draw_agents_status(line(2), &parts, Some(&mode), t, p.buf);
    keys(p.buf, t, l, line(1));
    Rect::new(a.x, a.y + rh, a.width, a.height - rh - 3)
}

pub(super) fn browser(s: &mut Pult, p: &mut Paint, a: Rect, rows: &[AgentStatusRecord]) -> bool {
    if s.browser_active() {
        s.bind_browser();
        let body = if a.width >= 60 && a.height >= 18 && s.stage.layout.current().is_some() {
            chrome(s, p, a, rows)
        } else {
            a
        };
        let w = if a.width >= 92 { 32 } else { 0 };
        if w > 0 {
            rail::draw(s, p, Rect { width: w, ..body }, rows, true, true);
        }
        let mut pane = Rect::new(body.x + w, body.y, body.width - w, body.height);
        if s.stage
            .link
            .as_ref()
            .is_some_and(|h| h.label == "browser:split")
            && pane.width >= 60
        {
            let left = Rect {
                width: pane.width / 2,
                ..pane
            };
            let link = s.stage.link.take();
            super::panels::draw(s, p, left, body, rows, true);
            s.stage.link = link;
            pane.x += left.width;
            pane.width -= left.width;
        }
        s.browser.draw(p.buf, p.theme, p.lang, pane, p.ascii);
        overlays::confirmations(s, a, p.buf, p.theme, p.lang, rows);
        return true;
    }
    false
}
