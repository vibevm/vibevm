#![deny(unsafe_code)]
use super::super::agents_stage::menu::Item;
use super::*;

pub(super) fn draw_popups(s: &mut Pult, p: &mut Paint, r: Rect, all: Rect) {
    let st = &mut s.stage;
    let iris = p.style(if st.agent { Role::Gold } else { Role::Iris });
    let normal = p.theme.text();
    st.paint_hints(p.buf, all, iris.add_modifier(Modifier::REVERSED));
    if let Some(h) = &st.link {
        if h.x < all.right() && h.y < all.bottom() {
            p.buf[(h.x, h.y)].set_style(iris.add_modifier(Modifier::REVERSED));
        }
        if st.link_popup && !st.unc {
            let pane = st
                .sizes
                .get(&h.target.0)
                .copied()
                .unwrap_or(r)
                .intersection(Rect::new(r.x, r.y, r.width, st.rail_height.min(r.height)));
            let web = h.web();
            let w = 50.min(pane.width);
            let height = pane.height.min(if web { 9 } else { 11 });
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
                for (row, accent, text) in st.link_popup_rows() {
                    p.line(rect, row, text, if accent { iris } else { normal });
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
        if d.destructive().is_some() {
            return;
        }
        if popups::draw(st, p, all) {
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

use super::super::agents_stage::Stage;
use crate::commands::tree::tui::ui::{
    DangerModal, DangerModalState,
    danger_modal_rich::{ConfirmTone, DangerRow},
    editor_chrome::draw_pause_banner,
};
pub(crate) fn workspace(
    st: &mut Stage,
    mut a: Rect,
    buf: &mut Buffer,
    t: &Theme,
    l: UiLang,
) -> Rect {
    st.ru = l == UiLang::Ru;
    if st.paused.is_some() && a.height > 1 {
        let n = st.paused_pending;
        let reason = st.pause_reason();
        let info = if l == UiLang::Ru {
            let noun = match (n % 100, n % 10) {
                (11..=14, _) => "запусков",
                (_, 1) => "запуск",
                (_, 2..=4) => "запуска",
                _ => "запусков",
            };
            format!("{reason} · пропущено {n} {noun}")
        } else {
            format!("{reason} · {n} runs skipped")
        };
        draw_pause_banner(a, &info, l.tr("R", "К"), l, t, buf);
        a.y += 1;
        a.height -= 1;
    }
    a
}
pub(super) fn show(
    a: Rect,
    b: &mut Buffer,
    t: &Theme,
    l: UiLang,
    m: DangerModal,
    state: &DangerModalState,
    tone: ConfirmTone,
) {
    if a.is_empty() {
        return;
    }
    let y = a.bottom() - 1;
    m.render(
        Rect {
            height: a.height - 1,
            ..a
        },
        b,
        t,
        state,
    );
    let (ink, hint) = match tone {
        ConfirmTone::Danger => (
            Role::Danger,
            l.tr(
                "dangerous action — Cancel focused by default",
                "опасное действие — фокус по умолчанию на «Отмена»",
            ),
        ),
        ConfirmTone::Normal if m.has_anchor() => (
            Role::Iris,
            l.tr(
                "normal action — action focused; the link in question is highlighted",
                "обычное действие — фокус на нём; ссылка, о которой вопрос, подсвечена",
            ),
        ),
        ConfirmTone::Normal => (
            Role::Iris,
            l.tr(
                "normal action — action focused; background hints hidden",
                "обычное действие — фокус на нём; подсказки фона на время окна скрыты",
            ),
        ),
    };
    for x in a.x..a.right() {
        b[(x, y)].reset();
        b[(x, y)].set_style(t.base());
    }
    let x = b
        .set_stringn(
            a.x,
            y,
            l.tr("Confirmation: ", "Подтверждение: "),
            a.width as usize,
            t.role_fg(ink),
        )
        .0;
    let hint = if tone == ConfirmTone::Normal && a.width < 90 {
        l.tr(
            "normal action — action focused",
            "обычное действие — фокус на нём",
        )
    } else {
        hint
    };
    let hint = super::super::agents_bridge::display_text(hint, t.tier() == Tier::T0, l);
    b.set_stringn(
        x,
        y,
        hint,
        a.right().saturating_sub(x) as usize,
        t.key_desc(),
    );
}
fn normal(l: UiLang, title: &str, action: &str, yes: bool) -> DangerModal {
    let footer = if yes {
        format!(
            "Enter — {} · Esc — {}",
            action.to_lowercase(),
            l.tr("cancel", "отмена")
        )
    } else {
        l.tr(
            "Enter — cancel · Tab — switch · Esc",
            "Enter — отмена · Tab — к кнопке · Esc",
        )
        .into()
    };
    DangerModal::new("", vec![], footer, l)
        .with_tone(ConfirmTone::Normal)
        .with_title(title)
        .with_buttons(l.tr("Cancel", "Отмена"), action)
}
pub(super) fn resume(
    l: UiLang,
    yes: bool,
    reason: &str,
    n: usize,
    since: Option<&str>,
    rows: Vec<DangerRow>,
    next: &str,
) -> DangerModal {
    let prefix = if let Some(time) = since {
        format!(
            "{} {time} · {}: ",
            l.tr("Paused since", "На паузе с"),
            l.tr("reason", "причина")
        )
    } else {
        l.tr("Paused · reason: ", "На паузе · причина: ").to_owned()
    };
    let mut m = normal(
        l,
        l.tr("Resume automations?", "Возобновить автоматизации?"),
        l.tr("Resume", "Возобновить"),
        yes,
    )
    .with_max_width(72)
    .with_highlighted_headline(prefix, reason, Role::Warning)
    .with_subheadline(format!(
        "{}: {n}",
        l.tr(
            "Runs skipped while paused will not start",
            "Пропущенные на паузе запуски не выполнятся"
        )
    ));
    if n > 0 {
        // The daemon currently reports only an aggregate, never infer job identities.
        let rows = if rows.is_empty() {
            vec![DangerRow {
                glyph: "⊘".into(),
                glyph_role: Role::Muted,
                name: l.tr("Skipped runs", "Пропущено запусков").into(),
                detail: String::new(),
                status: n.to_string(),
                status_role: Role::Muted,
            }]
        } else {
            rows
        };
        m = m.with_affected(l.tr("Skipped", "Пропущено"), rows, None);
    }
    m.with_unaffected(vec![("▸".into(), Role::Success, next.into())])
}
pub(super) fn stop(
    l: UiLang,
    title: &str,
    action: &str,
    yes: bool,
    rows: Vec<DangerRow>,
    remote: usize,
    quit: bool,
    sleep: bool,
) -> DangerModal {
    let intro = if sleep {
        l.tr(
            "Sessions in this worktree will sleep.",
            "Сеансы в этом дереве будут усыплены.",
        )
    } else if quit {
        l.tr("Local agents will stop. Unsaved progress will be lost; the log and worktree will remain.","Локальные агенты будут остановлены. Несохранённый ход\nагента пропадёт; журнал и дерево останутся.")
    } else {
        l.tr(
            "Unsaved progress may be lost.",
            "Несохранённый ход агента может пропасть.",
        )
    };
    let footer = if yes {
        format!("Enter — {} · Tab · Esc", action.to_lowercase())
    } else if quit && l == UiLang::Ru {
        "Enter — отмена · Tab — к кнопке · Alt+В — выйти и остановить · Esc".into()
    } else {
        l.tr(
            "Enter — cancel · Tab — switch · Esc",
            "Enter — отмена · Tab — к кнопке · Esc",
        )
        .into()
    };
    let header = if sleep {
        l.tr("Will sleep", "Уснут")
    } else {
        l.tr("Will stop", "Остановятся")
    };
    let mut m = DangerModal::new(intro, vec![], footer, l)
        .with_title(title)
        .with_buttons(l.tr("Cancel", "Отмена"), action)
        .with_affected(format!("{header} · {}", rows.len()), rows, None);
    if remote > 0 {
        let mut notes = vec![(
            "●".into(),
            Role::Success,
            if l == UiLang::Ru {
                format!("Сеансы на удалённых хостах ({remote}) продолжат работу.")
            } else {
                format!("Remote sessions ({remote}) will keep running.")
            },
        )];
        if quit {
            notes.push((
                "↺".into(),
                Role::Muted,
                l.tr(
                    "You can reconnect to them on the next launch.",
                    "При следующем запуске их можно будет подключить снова.",
                )
                .into(),
            ));
        }
        m = m.with_unaffected(notes);
    }
    m
}
pub(crate) fn confirmations(
    s: &Pult,
    a: Rect,
    b: &mut Buffer,
    t: &Theme,
    l: UiLang,
    records: &[AgentStatusRecord],
) {
    let st = &s.stage;
    if st.confirm_resume || st.unc {
        let state = st.normal_focus.unwrap_or_else(DangerModalState::normal);
        let m = if st.confirm_resume {
            resume(
                l,
                state.confirmed_selected,
                st.pause_reason(),
                st.paused_pending,
                None,
                vec![],
                l.tr(
                    "Future runs follow the schedule.",
                    "Дальше — по расписанию.",
                ),
            )
        } else if let Some(h) = &st.link {
            panels::network(
                l,
                &h.raw,
                st.title(&h.target.0),
                None,
                (h.x, h.y),
                state.confirmed_selected,
            )
        } else {
            return;
        };
        show(a, b, t, l, m, &state, ConfirmTone::Normal);
        return;
    }
    let Some(d) = &st.dialog else {
        return;
    };
    let (targets, verb) = match d.destructive() {
        Some(Item::Quit(v)) => (v, l.tr("Quit and stop", "Выйти и остановить")),
        Some(Item::Batch(v, _)) => (v, d.rows[1].0.as_str()),
        Some(Item::Stop(v, true)) => (v, l.tr("Sleep", "Усыпить")),
        Some(Item::Stop(v, false)) => (v, l.tr("Stop", "Остановить")),
        _ => return,
    };
    let rows = targets
        .iter()
        .map(|target| {
            let id = &target.0;
            let session = st.sessions.get(id);
            let record = records.iter().find(|r| SetMember::agent(r) == *id);
            let waiting = record.is_some_and(|r| r.label().group == RailGroup::WaitingForYou);
            let role = if waiting { Role::Danger } else { Role::Foam };
            let status = record
                .map(|r| {
                    let elapsed = s.now_ms.saturating_sub(r.state_started_ms) / 1000;
                    let label = r.label();
                    format!(
                        "{} {}:{:02}",
                        l.tr(&label.en, &label.ru),
                        elapsed / 60,
                        elapsed % 60
                    )
                })
                .unwrap_or_default();
            let detail = session
                .and_then(|s| {
                    s.running
                        .as_deref()
                        .or_else(|| s.provider.map(Tier1Agent::slug))
                })
                .unwrap_or_default();
            DangerRow {
                glyph: if waiting { "◆" } else { "⠹" }.into(),
                glyph_role: role,
                name: st.title(id).into(),
                detail: detail.into(),
                status,
                status_role: role,
            }
        })
        .collect();
    let remote = if matches!(d.destructive(), Some(Item::Quit(_) | Item::Batch(..))) {
        st.order
            .iter()
            .filter(|id| st.live(id) && !st.sessions[*id].local)
            .count()
    } else {
        0
    };
    let title = if d.guard.is_some() {
        l.tr("Stop terminal command?", "Остановить команду терминала?")
    } else {
        &d.title
    };
    if let Some(Item::Batch(_, restart)) = d.destructive() {
        let m = panels::batch(l, *restart, rows, remote, None, t.tier());
        show(a, b, t, l, m, &d.focus, ConfirmTone::Danger);
        return;
    }
    let m = stop(
        l,
        title,
        verb,
        d.focus.confirmed_selected,
        rows,
        remote,
        matches!(d.destructive(), Some(Item::Quit(_))),
        matches!(d.destructive(), Some(Item::Stop(_, true))),
    );
    show(a, b, t, l, m, &d.focus, ConfirmTone::Danger);
}
