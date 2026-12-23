#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A08-pult-and-sets#rail");
use super::super::agents_bridge::format_agent_detail;
use super::*;
pub(super) fn draw(s: &Pult, p: &mut Paint, a: Rect, rows: &[AgentStatusRecord]) {
    let iris = p.style(Role::Iris);
    for y in 0..a.height {
        p.line(a, y as usize, "│", iris)
    }
    let a = Rect::new(
        a.x.saturating_add(2),
        a.y,
        a.width.saturating_sub(2),
        a.height,
    );
    let Some(m) = s.selected() else {
        p.line(a, 0, p.tr("F2 New agent", "F2 Новый агент"), iris);
        return;
    };
    let k = m.key();
    let i = s.info.get(m);
    let name = i
        .map(|i| i.name.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(&k.id);
    if k.host.0.is_empty() || k.host.0 == "local" {
        p.line(a, 0, name, iris);
    } else {
        p.line(a, 0, format!("{name} · {}", k.host.0), iris);
    }
    let Some(r) = rows.iter().find(|r| &SetMember::agent(r) == m) else {
        return;
    };
    let d = &r.lead.details;
    let l = r.label();
    let text = p.theme.text();
    p.line(
        a,
        1,
        format!(
            "{} · {}",
            r.owner.provider.map_or("-", Tier1Agent::display_name),
            r.owner.workspace.worktree_id
        ),
        text,
    );
    p.line(a, 2, i.map_or("", |i| &i.branch), p.theme.dim());
    p.line(
        a,
        4,
        p.tr(&l.en, &l.ru),
        p.style(if l.group == RailGroup::WaitingForYou {
            Role::Love
        } else {
            Role::Foam
        }),
    );
    p.line(
        a,
        5,
        format!(
            "{} · {}",
            match r.source {
                Some(SignalSource::ManagedHook) => p.tr("hook", "хук"),
                Some(SignalSource::Osc7501) => "OSC 7501",
                Some(SignalSource::CorrelatedNotify) => p.tr("notification", "уведомление"),
                Some(SignalSource::Osc9Hint) => "OSC 9",
                Some(SignalSource::ScreenHint) => p.tr("screen", "экран"),
                Some(SignalSource::ProcessActivity) =>
                    p.tr("process activity", "активность процесса"),
                Some(SignalSource::ProcessExit) => p.tr("process exit", "выход процесса"),
                None => p.tr("no signal", "нет сигнала"),
            },
            match r.confidence {
                Confidence::High => p.tr("high", "высокая"),
                Confidence::Medium => p.tr("medium", "средняя"),
                Confidence::Low => p.tr("low", "низкая"),
            }
        ),
        p.theme.dim(),
    );
    let changes = i
        .map(|i| i.changes.as_str())
        .filter(|x| !x.is_empty())
        .unwrap_or(if r.changed_files {
            p.tr("Files changed", "Файлы изменены")
        } else {
            p.tr("No changes", "Нет изменений")
        });
    p.line(a, 6, changes, text);
    let h = a.height as usize;
    let mut y = 8;
    for msg in [
        &d.interactive_prompt,
        &d.tool_name,
        &d.tool_input,
        &d.prompt,
        &d.last_assistant_message,
    ]
    .into_iter()
    .flatten()
    {
        for line in format_agent_detail(msg, p.lang).lines() {
            for chunk in line
                .chars()
                .collect::<Vec<_>>()
                .chunks(a.width.max(1) as usize)
            {
                if y + 3 >= h {
                    break;
                }
                p.line(a, y, chunk.iter().collect::<String>(), text);
                y += 1
            }
        }
    }
    p.line(
        a,
        h.saturating_sub(2),
        p.tr("P Checked", "П Проверено"),
        iris,
    );
    p.line(
        a,
        h - 1,
        p.tr("Enter — enter agent", "Enter — войти в агента"),
        iris,
    );
}
