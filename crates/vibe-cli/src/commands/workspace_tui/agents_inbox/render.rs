#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A09-inbox-and-search#inbox"
);
use super::super::agents_bridge::format_agent_detail;
use super::*;
use crate::commands::tree::tui::theme::{Role, Tier};
use ratatui_core::{buffer::Buffer, layout::Rect, style::Style};
use vibe_agents::{
    AskKind, TurnOutcome,
    sets::{HostQualifiedId, SetMember},
};

fn detail(r: &Row) -> &str {
    if let Some(summary) = r.item.summary.as_deref() {
        return summary;
    }
    if let Some(live) = r
        .live
        .as_ref()
        .filter(|l| l.attention_state == r.item.attention_state && l.turn_id == r.item.turn_id)
    {
        let d = &live.lead.details;
        return d
            .interactive_prompt
            .as_deref()
            .or(d.tool_input.as_deref())
            .or(d.last_assistant_message.as_deref())
            .or(d.prompt.as_deref())
            .unwrap_or("");
    }
    match r.item.host_id.0.as_str() {
        "local" => "",
        host => host,
    }
}
fn label(r: &Row, l: UiLang) -> String {
    match r.item.attention_state {
        State::Asking => match r.item.ask_kind {
            Some(AskKind::Question) => l.tr("waiting for you · question", "ждёт вас · вопрос"),
            Some(AskKind::Permission) => {
                l.tr("waiting for you · permission", "ждёт вас · разрешение")
            }
            _ => l.tr("waiting for you · input", "ждёт вас · ввод"),
        },
        State::Failed if r.item.outcome == Some(TurnOutcome::Interruption) => {
            l.tr("interrupted", "прерван")
        }
        State::Failed if r.item.outcome == Some(TurnOutcome::Refusal) => {
            l.tr("model refusal", "отказ модели")
        }
        State::Failed if r.item.outcome == Some(TurnOutcome::OutputLimit) => {
            l.tr("hit output limit", "упёрся в лимит ответа")
        }
        State::Failed if r.item.outcome == Some(TurnOutcome::UsageLimit) => {
            l.tr("account usage limit", "лимит аккаунта")
        }
        State::Failed => l.tr("failed", "упал"),
        State::Review => l.tr("ready for review", "готов к проверке"),
        State::Working => l.tr("working", "работает"),
        State::Unknown => l.tr("unknown", "неизвестно"),
        State::Idle => l.tr("idle", "простаивает"),
        State::Exited => l.tr("exited", "завершён"),
    }
    .into()
}
fn clip_ellipsis(text: &str, max: usize, ascii: bool) -> String {
    use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};
    if UnicodeWidthStr::width(text) <= max {
        return text.to_owned();
    }
    let suffix = if ascii { "..." } else { "…" };
    let sw = UnicodeWidthStr::width(suffix);
    if max <= sw {
        return suffix.chars().take(max).collect();
    }
    let limit = max - sw;
    let mut out = String::new();
    let mut used = 0;
    for ch in text.chars() {
        let cw = UnicodeWidthChar::width(ch).unwrap_or(0);
        if used + cw > limit {
            break;
        }
        out.push(ch);
        used += cw;
    }
    while out.ends_with(' ') {
        out.pop();
    }
    out.push_str(suffix);
    out
}

fn wrap_preview(text: &str, max_width: usize, max_lines: usize, ascii: bool) -> Vec<String> {
    use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};
    if max_width == 0 || max_lines == 0 {
        return Vec::new();
    }
    let mut wrapped = Vec::new();
    for raw in text.lines() {
        if raw.trim().is_empty() {
            wrapped.push(String::new());
            continue;
        }
        let mut line = String::new();
        let mut used = 0;
        for word in raw.split_whitespace() {
            let ww = UnicodeWidthStr::width(word);
            if used > 0 && used + 1 + ww <= max_width {
                line.push(' ');
                line.push_str(word);
                used += 1 + ww;
                continue;
            }
            if used > 0 {
                wrapped.push(std::mem::take(&mut line));
                used = 0;
            }
            if ww <= max_width {
                line.push_str(word);
                used = ww;
                continue;
            }
            for ch in word.chars() {
                let cw = UnicodeWidthChar::width(ch).unwrap_or(0);
                if used > 0 && used + cw > max_width {
                    wrapped.push(std::mem::take(&mut line));
                    used = 0;
                }
                line.push(ch);
                used += cw;
            }
        }
        if !line.is_empty() {
            wrapped.push(line);
        }
    }
    if wrapped.len() > max_lines {
        let rest = wrapped.split_off(max_lines - 1).join(" ");
        wrapped.push(clip_ellipsis(&rest, max_width, ascii));
    }
    wrapped
}

/// Preview lines are supplied by the owning viewport for this event only.
pub(crate) fn draw(
    area: Rect,
    buf: &mut Buffer,
    inbox: &Inbox,
    theme: &Theme,
    lang: UiLang,
    preview: Option<(&EventId, &str)>,
) {
    if area.width < 4 || area.height < 6 {
        return;
    }
    let title = |r: &Row| {
        inbox
            .titles
            .get(&SetMember::Agent(HostQualifiedId {
                host: r.item.host_id.clone(),
                id: r.item.agent_id.0.clone(),
            }))
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .unwrap_or(lang.tr("Agent", "Агент"))
    };
    let ascii = theme.tier() == Tier::T0;
    let l = lang;
    let iris = theme.text().fg(theme.color(Role::Iris));
    let stacked = area.width < 90;
    let width = if stacked {
        area.width
    } else {
        area.width * 45 / 100
    };
    let height = area.height - 2;
    let list_h = if stacked { height * 3 / 5 } else { height };
    let (mut px, mut py) = (width, 0);
    if stacked {
        px = 0;
        py = list_h
    }
    let mut put = |x: u16, y: u16, w: u16, text: &str, style: Style| {
        if x >= area.width || y >= area.height {
            return;
        }
        let max = usize::from(w.min(area.width - x));
        if max == 0 {
            return;
        }
        let safe = super::super::agents_bridge::display_text(text, ascii, l);
        let shown = clip_ellipsis(&safe, max, ascii);
        buf.set_stringn(area.x + x, area.y + y, shown, max, style);
    };
    put(0, 0, width, l.tr("Inbox", "Входящие"), iris);
    let mut lines = Vec::new();
    let mut selected = 0;
    let mut last = None;
    for (n, r) in inbox.rows.iter().enumerate() {
        if last != Some(&r.section) {
            let name = match &r.section {
                Section::Ask => l.tr("Needs answer", "Нужен ответ"),
                Section::Failed => l.tr("Failures", "Сбои"),
                Section::Review => l.tr("Done", "Готово"),
                Section::Read => l.tr("Read today", "Прочитано сегодня"),
                Section::Named(name) => name,
                Section::Flat => "",
            };
            if !name.is_empty() {
                lines.push((name.to_owned(), iris))
            }
            last = Some(&r.section);
        }
        let active = n == inbox.cursor;
        if active {
            selected = lines.len()
        }
        let mark = if r.item.read {
            " "
        } else if ascii {
            "*"
        } else {
            "●"
        };
        let cursor = if active {
            if ascii { ">" } else { "▌" }
        } else {
            " "
        };
        let style = if active {
            theme.selection()
        } else {
            theme.text()
        };
        lines.push((
            format!("{cursor}{mark} {} {}", title(r), label(r, l)),
            style,
        ));
        if !inbox.filter.compact {
            let detail = detail(r);
            if !detail.trim().is_empty() {
                lines.push((
                    format!("   {}", format_agent_detail(detail, l)),
                    theme.dim(),
                ))
            }
        }
    }
    if !inbox.filter.expand_read {
        lines.push((
            format!(
                "{} {} ({})",
                if ascii { "+" } else { "▸" },
                l.tr("Read today", "Прочитано сегодня"),
                inbox.collapsed
            ),
            theme.dim(),
        ))
    }
    let available = usize::from(list_h.saturating_sub(1));
    let skip = (selected + 2).saturating_sub(available);
    for (n, (s, style)) in lines.iter().skip(skip).take(available).enumerate() {
        put(0, n as u16 + 1, width, s, *style)
    }
    let pw = area.width - px;
    for y in py..height {
        put(px, y, 1, if ascii { "|" } else { "│" }, iris)
    }
    let card = inbox.rows.get(inbox.cursor).and_then(|r| r.suggestion(l));
    let preview_width = usize::from(pw.saturating_sub(2));
    let wrapped_lines = usize::from(height.saturating_sub(py + 2));
    if let Some(card) = &card {
        put(px + 2, py, pw, card.title, iris);
        let safe = super::super::agents_bridge::display_text(
            &format_agent_detail(card.summary, l),
            ascii,
            l,
        );
        for (n, line) in wrap_preview(&safe, preview_width, wrapped_lines, ascii)
            .into_iter()
            .enumerate()
        {
            put(px + 2, py + 1 + n as u16, pw, &line, theme.text());
        }
        put(
            px + 2,
            height - 1,
            pw,
            &format!("Enter {}", card.primary),
            theme.warning(),
        );
    } else if let Some(r) = inbox.rows.get(inbox.cursor) {
        let i = &r.item;
        put(
            px + 2,
            py,
            pw,
            &format!("{}  {}", l.tr("Preview", "Просмотр"), title(r)),
            iris,
        );
        let text = i
            .summary
            .as_deref()
            .or_else(|| {
                preview
                    .filter(|(id, _)| *id == &i.event_id && r.live.is_some())
                    .map(|p| p.1)
            })
            .unwrap_or_else(|| detail(r));
        let safe =
            super::super::agents_bridge::display_text(&format_agent_detail(text, l), ascii, l);
        for (n, s) in wrap_preview(&safe, preview_width, wrapped_lines, ascii)
            .into_iter()
            .enumerate()
        {
            put(px + 2, py + 1 + n as u16, pw, &s, theme.text())
        }
        if r.asking() {
            let hint = match &inbox.answer {
                Some((id, choice, true)) if id == &i.event_id => {
                    if l == UiLang::En {
                        format!("Sent answer {choice}")
                    } else {
                        format!("Ответ {choice} отправлен")
                    }
                }
                Some((id, _, false)) if id == &i.event_id => l
                    .tr("Answer not sent", "Не удалось отправить ответ")
                    .to_owned(),
                _ => l
                    .tr("1 2 3  Answer here", "1 2 3  Ответить на месте")
                    .to_owned(),
            };
            put(px + 2, height - 1, pw, &hint, theme.warning())
        }
    }
    let undo = inbox.undo_clear.as_ref().map(|_| {
        l.tr(
            "Mark cleared · Ctrl+Z — undo",
            "Метка снята · Ctrl+Z — вернуть",
        )
    });
    if let Some(card) = card {
        let options = card
            .options
            .iter()
            .enumerate()
            .map(|(n, label)| format!("{} {label}", n + 1))
            .collect::<Vec<_>>()
            .join(if ascii { " | " } else { " · " });
        put(0, height, area.width, &options, theme.text());
        put(
            0,
            height + 1,
            area.width,
            undo.unwrap_or(l.tr("J/K Move", "↑/↓ Выбор")),
            iris,
        );
        return;
    }
    put(
        0,
        height,
        area.width,
        l.tr(
            "J/K Move  Enter Open  U Read  E/Backspace Clear",
            if ascii {
                "Вверх/Вниз Выбор  Enter Открыть  Г Прочитано  У/Backspace Убрать"
            } else {
                "↑/↓ Выбор  Enter Открыть  Г Прочитано  У/Backspace Убрать"
            },
        ),
        theme.text(),
    );
    put(
        0,
        height + 1,
        area.width,
        undo.unwrap_or(l.tr(
            "Z Snooze 15m  Shift+U Read visible  Right/Left History",
            if ascii {
                "Я Отложить 15 мин  Shift+Г Прочитать все  Вправо/Влево История"
            } else {
                "Я Отложить 15 мин  Shift+Г Прочитать все  →/← История"
            },
        )),
        iris,
    );
}

#[cfg(test)]
mod render_tests {
    use super::*;
    use crate::commands::tree::tui::theme::PaletteName;
    use vibe_agents::{
        PaneOwner, StatusEngine, StatusEvent, WorkspaceRef,
        attention::{Context, Router},
    };

    fn make_row(id: &str, state: State, t: u64) -> AgentStatusRecord {
        let mut e = StatusEngine::default();
        assert!(e.register(
            PaneOwner {
                id: id.into(),
                workspace: WorkspaceRef {
                    host: "local".into(),
                    worktree_id: "tree".into(),
                },
                provider: None,
                pid: None,
                session_id: None,
                launch_token: "launch".into(),
                structured: false,
                local: true,
            },
            t,
        ));
        let mut r = e.snapshot().rows.remove(0);
        r.attention_state = state;
        r.state_started_ms = t;
        r.received_ms = t;
        r.unseen = true;
        r
    }

    #[test]
    fn turn_permission_then_stop_renders_one_done_row_and_keeps_item_own_text() {
        let tmp = tempfile::tempdir().unwrap();
        let marks_path = tmp.path().join("marks.json");
        let mut marks = ActivityMarksStore::default();
        let mut router = Router::default();
        let mut inbox = Inbox::default();
        let theme = Theme::new(PaletteName::RosePine, Tier::T3);
        let area = Rect::new(0, 0, 120, 22);
        let mut agent = make_row("claude", State::Working, 10);
        inbox
            .titles
            .insert(SetMember::agent(&agent), "claude".into());
        marks
            .record_event(
                &mut router,
                &StatusEvent::Upsert(Box::new(agent.clone())),
                EventId("e-work".into()),
                Context::default(),
                10,
                &marks_path,
            )
            .unwrap();
        agent.attention_state = State::Asking;
        agent.ask_kind = Some(AskKind::Permission);
        agent.lead.details.interactive_prompt =
            Some(r#"{"approval":{"tool":"Read","summary":"src/main.rs"}}"#.into());
        marks
            .record_event(
                &mut router,
                &StatusEvent::Upsert(Box::new(agent.clone())),
                EventId("e-ask".into()),
                Context::default(),
                20,
                &marks_path,
            )
            .unwrap();
        let ask_snap = StatusSnapshot {
            rows: vec![agent.clone()],
        };
        inbox.refresh(&ask_snap, &marks, None, 25);
        assert_eq!(inbox.rows.len(), 1);
        for (lang, wait_label, perm_text) in [
            (
                UiLang::Ru,
                "ждёт вас",
                "Просит разрешение: Read src/main.rs",
            ),
            (
                UiLang::En,
                "waiting for you",
                "Asks permission: Read src/main.rs",
            ),
        ] {
            let mut buf = Buffer::empty(area);
            draw(area, &mut buf, &inbox, &theme, lang, None);
            let screen: String = buf.content().iter().map(|c| c.symbol()).collect();
            assert!(screen.contains(wait_label), "{screen}");
            assert!(screen.contains(perm_text), "{screen}");
            assert!(!screen.contains('{'), "{screen}");
        }
        agent.attention_state = State::Review;
        agent.ask_kind = None;
        agent.outcome = Some(TurnOutcome::Success);
        agent.lead.details.interactive_prompt = None;
        agent.lead.details.last_assistant_message = Some("Checks passed".into());
        marks
            .record_event(
                &mut router,
                &StatusEvent::Upsert(Box::new(agent.clone())),
                EventId("e-stop".into()),
                Context::default(),
                30,
                &marks_path,
            )
            .unwrap();
        let done_snap = StatusSnapshot {
            rows: vec![agent.clone()],
        };
        inbox.refresh(&done_snap, &marks, None, 35);
        assert_eq!(inbox.rows.len(), 1, "completed turn must yield 1 row");
        for (lang, sec, status) in [
            (UiLang::Ru, "Готово", "готов к проверке"),
            (UiLang::En, "Done", "ready for review"),
        ] {
            let mut buf = Buffer::empty(area);
            draw(area, &mut buf, &inbox, &theme, lang, None);
            let screen: String = buf.content().iter().map(|c| c.symbol()).collect();
            assert!(screen.contains(sec), "{screen}");
            assert_eq!(screen.matches(status).count(), 1, "{screen}");
            assert!(screen.contains("Checks passed"), "{screen}");
            assert!(!screen.contains("Read src/main.rs"), "{screen}");
        }
        let mut prior_fail = agent.clone();
        prior_fail.attention_state = State::Failed;
        prior_fail.outcome = Some(TurnOutcome::Failure);
        prior_fail.lead.details.last_assistant_message = Some("Build broke earlier".into());
        marks.insert(ActivityItem::new(EventId("e-fail".into()), &prior_fail, 15));
        inbox.refresh(&done_snap, &marks, None, 40);
        assert_eq!(inbox.rows.len(), 2);
        let mut buf = Buffer::empty(area);
        draw(area, &mut buf, &inbox, &theme, UiLang::Ru, None);
        let screen: String = buf.content().iter().map(|c| c.symbol()).collect();
        assert!(
            screen.contains("упал") && screen.contains("Build broke earlier"),
            "{screen}"
        );
        assert_eq!(screen.matches("готов к проверке").count(), 1, "{screen}");
        assert_eq!(screen.matches("Build broke earlier").count(), 1, "{screen}");
        assert_eq!(screen.matches("Checks passed").count(), 2, "{screen}");
    }
}
