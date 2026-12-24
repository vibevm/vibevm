#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A09-inbox-and-search#inbox"
);
use super::super::agents_bridge::format_agent_detail;
use super::*;
use crate::commands::tree::tui::theme::{Role, Tier};
use ratatui_core::{buffer::Buffer, layout::Rect, style::Style};
use vibe_agents::TurnOutcome;

fn detail(r: &Row) -> &str {
    let Some(live) = &r.live else {
        return match r.item.host_id.0.as_str() {
            "local" => "",
            host => host,
        };
    };
    let d = &live.lead.details;
    d.interactive_prompt
        .as_deref()
        .or(d.tool_input.as_deref())
        .or(d.last_assistant_message.as_deref())
        .or(d.prompt.as_deref())
        .unwrap_or("")
}
fn label(r: &Row, l: UiLang) -> String {
    if let Some(live) = &r.live {
        let a = live.label();
        return l.tr(&a.en, &a.ru).into();
    }
    match r.item.attention_state {
        State::Failed if r.item.outcome == Some(TurnOutcome::Interruption) => {
            l.tr("interrupted", "прерван")
        }
        State::Failed => l.tr("failed", "упал"),
        State::Asking => l.tr("waiting for you", "ждёт вас"),
        _ => l.tr("done", "готово"),
    }
    .into()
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
        r.live
            .as_ref()
            .and_then(|row| inbox.titles.get(&vibe_agents::sets::SetMember::agent(row)))
            .map_or(lang.tr("Agent", "Агент"), String::as_str)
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
        let safe = super::super::agents_bridge::display_text(text, ascii, l);
        buf.set_stringn(
            area.x + x,
            area.y + y,
            safe,
            usize::from(w.min(area.width - x)),
            style,
        );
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
            format!("{cursor}{mark} {}  {}", title(r), label(r, l)),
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
    if let Some(r) = inbox.rows.get(inbox.cursor) {
        let i = &r.item;
        put(
            px + 2,
            py,
            pw,
            &format!("{}  {}", l.tr("Live preview", "Живое превью"), title(r)),
            iris,
        );
        let text = preview
            .filter(|(id, _)| *id == &i.event_id && r.live.is_some())
            .map(|p| p.1)
            .unwrap_or_else(|| detail(r));
        for (n, s) in format_agent_detail(text, l)
            .lines()
            .take(usize::from(height.saturating_sub(py + 2)))
            .enumerate()
        {
            put(px + 2, py + 1 + n as u16, pw, s, theme.text())
        }
        if r.asking() {
            put(
                px + 2,
                height - 1,
                pw,
                l.tr("1 2 3  Answer here", "1 2 3  Ответить на месте"),
                theme.warning(),
            )
        }
    }
    put(
        0,
        height,
        area.width,
        l.tr(
            "J/K Move  Enter Open  U Read  E/Backspace Clear",
            if ascii {
                "Вверх/Вниз Выбор  Enter Пульт  П Прочитано  У/Backspace Убрать"
            } else {
                "↑/↓ Выбор  Enter Пульт  П Прочитано  У/Backspace Убрать"
            },
        ),
        theme.text(),
    );
    put(
        0,
        height + 1,
        area.width,
        l.tr(
            "Z Snooze 15m  Shift+U Read visible  Right/Left History",
            if ascii {
                "О Отложить 15 мин  Shift+П Прочитать все  Вправо/Влево История"
            } else {
                "О Отложить 15 мин  Shift+П Прочитать все  →/← История"
            },
        ),
        iris,
    );
}
