#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A08-pult-and-sets#rail");
use super::super::agents_bridge::format_agent_detail;
use super::*;
use RailGroup::*;
fn color(g: RailGroup) -> Role {
    match g {
        WaitingForYou => Role::Love,
        ReadyForReview => Role::Foam,
        Working => Role::Gold,
        Finished => Role::Muted,
    }
}
struct Line {
    text: String,
    role: Role,
    header: bool,
    selected: bool,
    dim: bool,
    wait: Option<SetMember>,
    tick: bool,
}
pub(super) fn draw(s: &Pult, p: &mut Paint, a: Rect, rows: &[AgentStatusRecord], wide: bool) {
    if a.height < 2 {
        return;
    }
    let ru = p.lang == UiLang::Ru;
    let v = s.project(rows);
    let iris = p.style(Role::Iris);
    let mut selector = format!("{} {}", p.tr("View:", "Видно:"), p.tr("All", "Все"));
    for set in s.sets.sets() {
        let name = set.title(ru);
        if s.view == View::OnlySet(set.id.clone()) {
            selector = format!("{} [★ {name}]", p.tr("View:", "Видно:"));
            break;
        }
        selector.push_str(&format!(" · ★ {name}"))
    }
    p.line(a, 0, selector, iris);
    p.line(
        a,
        1,
        format!(
            "{}   {} · {} {}",
            p.tr("Roster", "Состав"),
            v.total.saturating_sub(
                v.groups
                    .get(&Finished)
                    .into_iter()
                    .flatten()
                    .filter(|id| s
                        .stage
                        .sessions
                        .get(id)
                        .is_some_and(|session| session.hosted && session.ended))
                    .count()
            ),
            v.waiting,
            p.tr("waiting", "ждут")
        ),
        p.theme.title(),
    );
    let marker = |folded| {
        if folded {
            p.glyph("+", "▸")
        } else {
            p.glyph("-", "▾")
        }
    };
    let mut sections = vec![];
    for b in &v.bands {
        sections.push((
            format!(
                "{} ★ {}  {} · {} {}",
                marker(b.set.collapsed),
                b.set.title(ru).to_uppercase(),
                b.rows.len(),
                b.waiting,
                p.tr(
                    "waiting",
                    if b.waiting == 1 {
                        "ждёт"
                    } else {
                        "ждут"
                    }
                )
            ),
            Role::Iris,
            b.set.collapsed,
            b.rows.as_slice(),
        ))
    }
    if s.view == View::All {
        for (g, title) in [
            (WaitingForYou, p.tr("WAITING FOR YOU", "ЖДУТ ВАС")),
            (ReadyForReview, p.tr("READY FOR REVIEW", "ГОТОВ К ПРОВЕРКЕ")),
            (Working, p.tr("WORKING", "РАБОТАЮТ")),
            (Finished, p.tr("FINISHED", "ЗАВЕРШЕНЫ")),
        ] {
            let items = v.groups.get(&g).map(Vec::as_slice).unwrap_or_default();
            let folded = g == Finished && !s.finished && s.query.is_empty();
            sections.push((
                format!("{} {title} {}", marker(folded), items.len()),
                color(g),
                folded,
                items,
            ))
        }
    }
    let index: BTreeMap<_, _> = rows.iter().map(|r| (SetMember::agent(r), r)).collect();
    let mut lines = vec![];
    let mut pos = 0;
    let mut focus = 0;
    for (text, role, collapsed, items) in sections {
        lines.push(Line {
            text,
            role,
            header: true,
            selected: false,
            dim: false,
            wait: None,
            tick: false,
        });
        if collapsed {
            continue;
        }
        for m in items {
            let selected = pos == s.cursor;
            if selected {
                focus = lines.len()
            }
            pos += 1;
            let info = s.info.get(m);
            let name = info
                .map(|i| i.name.as_str())
                .filter(|n| !n.is_empty())
                .unwrap_or(&m.key().id);
            let host = if m.key().host.0 == "local" {
                String::new()
            } else {
                format!("@{} ", m.key().host.0)
            };
            let mut text = format!("{host}{name}");
            if let Some(session) = s.stage.sessions.get(m) {
                if session.hosted {
                    text = session.title.clone();
                }
                if session.shell {
                    text.push_str(p.tr(" · shell", " · оболочка"));
                }
                if session.sleeping {
                    text.push_str(p.tr(" · sleeping", " · спит"))
                } else if session.queued {
                    text.push_str(p.tr(" · queued", " · в очереди · предел автоматики"))
                }
            }
            let mut role = Role::Iris;
            let mut dim = false;
            let mut detail = String::new();
            let mut wait = None;
            let mut tick = false;
            if let Some(r) = index.get(m) {
                let label = r.label();
                role = color(label.group);
                if r.attention_state == AttentionState::Unknown {
                    role = Role::Muted
                }
                dim = label.group == ReadyForReview && !r.unseen;
                if label.group == WaitingForYou {
                    wait = Some(m.clone())
                }
                tick = wait.is_some() || label.group == ReadyForReview;
                let glyph = match label.group {
                    WaitingForYou => p.glyph("!", "◆"),
                    ReadyForReview => p.glyph("+", "✓"),
                    Working if r.attention_state == AttentionState::Unknown => "?",
                    Working => p.glyph(["*", "=", ".", ":"][(s.now_ms / 250) as usize % 4], "⠹"),
                    Finished => "-",
                };
                let d = &r.lead.details;
                let state = p.tr(&label.en, &label.ru);
                let secs = s.now_ms.saturating_sub(r.state_started_ms) / 1000;
                let cli = if s.stage.sessions.get(m).is_some_and(|s| s.shell) {
                    ""
                } else {
                    r.owner.provider.map_or("", Tier1Agent::slug)
                };
                let mark = if r.unseen { p.glyph("*", "●") } else { "" };
                let failed = r.attention_state == AttentionState::Failed;
                let suffix = if failed && !wide {
                    state
                } else if cli.eq_ignore_ascii_case(name) {
                    ""
                } else {
                    cli
                };
                if !suffix.is_empty() {
                    text.push(' ');
                    text.push_str(suffix);
                }
                text = if failed && !wide {
                    format!("{glyph}{mark} {text}")
                } else {
                    format!("{glyph}{mark} {text} {}:{:02}", secs / 60, secs % 60)
                };
                if s.stage.sessions.get(m).is_some_and(|s| s.new) {
                    text.push_str(p.tr(" new", " новый"));
                    detail = p.tr("started outside vibevm", "запущен вне vibevm").into();
                } else {
                    detail = if failed {
                        state.to_owned()
                    } else {
                        format_agent_detail(
                            d.interactive_prompt
                                .as_ref()
                                .or(d.last_assistant_message.as_ref())
                                .or(d.prompt.as_ref())
                                .map_or(state, String::as_str),
                            p.lang,
                        )
                    };
                }
            } else {
                text = format!(
                    "{} {text}",
                    if matches!(m, SetMember::Chat(_)) {
                        p.tr("Chat", "Чат")
                    } else {
                        p.tr("Tree", "Дерево")
                    }
                )
            }
            lines.push(Line {
                text,
                role,
                header: false,
                selected,
                dim,
                wait,
                tick,
            });
            if wide && !detail.is_empty() {
                lines.push(Line {
                    text: format!("  {detail}"),
                    role,
                    header: false,
                    selected,
                    dim,
                    wait: None,
                    tick: false,
                })
            }
        }
    }
    let h = a.height as usize;
    let overflow = lines.len() + 3 > h;
    let mut y = 2;
    if overflow || s.search || !s.query.is_empty() {
        let chips = s
            .query
            .split_whitespace()
            .map(|t| {
                if t.contains(':') {
                    format!("[{t}]")
                } else {
                    t.into()
                }
            })
            .collect::<Vec<_>>()
            .join(" ");
        p.line(
            a,
            y,
            format!(
                "/ {}{}",
                if chips.is_empty() {
                    p.tr("find agent", "найти агента")
                } else {
                    &chips
                },
                if s.search { "_" } else { "" }
            ),
            iris,
        );
        y += 1
    }
    let cap = h.saturating_sub(y + 1);
    let start = if focus >= cap {
        (focus + 3).saturating_sub(cap).min(focus)
    } else {
        0
    };
    let above = lines[..start]
        .iter()
        .filter_map(|l| l.wait.as_ref())
        .collect::<std::collections::BTreeSet<_>>()
        .len();
    if above > 0 {
        p.line(
            a,
            y,
            format!(
                "▲ {}: {above} {}  Home",
                p.tr("above", "выше"),
                p.tr("waiting", "ждут")
            ),
            p.style(Role::Love),
        );
        y += 1
    }
    if start > 0
        && !lines[start].header
        && let Some(l) = lines[..start].iter().rev().find(|l| l.header)
    {
        p.line(a, y, &l.text, p.style(l.role));
        y += 1
    }
    for (i, l) in lines
        .iter()
        .skip(start)
        .take(h.saturating_sub(y + 1))
        .enumerate()
    {
        let style = if l.selected {
            p.theme.row_selection().add_modifier(Modifier::BOLD)
        } else if l.dim {
            p.theme.dim()
        } else {
            p.theme.text()
        };
        let stripe = p.style(l.role);
        if l.header {
            p.line(a, y + i, &l.text, stripe)
        } else {
            p.line(a, y + i, format!("  {}", l.text), style);
            p.line(
                a,
                y + i,
                if l.selected && start + i == focus {
                    ">"
                } else {
                    "▌"
                },
                stripe,
            )
        }
    }
    if overflow && cap > 0 {
        let bar = Rect::new(a.right() - 1, a.y, 1, a.height);
        let top = h - cap - 1;
        for i in 0..cap {
            p.line(
                bar,
                top + i,
                if i == focus * cap / lines.len() {
                    "#"
                } else {
                    "│"
                },
                p.theme.dim(),
            )
        }
        for (i, l) in lines.iter().enumerate().rev().filter(|(_, l)| l.tick) {
            p.line(
                bar,
                top + i * cap / lines.len(),
                p.glyph("!", "▬"),
                p.style(l.role),
            )
        }
    }
    let foot = if s.view == View::All {
        p.tr(
            "* Pin  s Sets  f Finished",
            if a.width >= 34 {
                "* Закрепить s Подборки f Заверш."
            } else {
                "* Закрепить  s Подборки"
            },
        )
        .to_owned()
    } else {
        format!(
            "{}: {} {} · {}",
            p.tr("Outside set", "Вне подборки"),
            v.outside_set_summary,
            p.tr("waiting", "ждут"),
            p.tr("show a", "показать a")
        )
    };
    p.line(a, h - 1, foot, iris)
}
