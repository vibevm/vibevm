#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A08-pult-and-sets#rail");
use super::super::agents_bridge::format_agent_detail;
use super::*;
use RailGroup::*;
#[path = "cards.rs"]
mod cards;
#[cfg(test)]
#[path = "rail_bots_tests.rs"]
mod rail_bots_tests;
pub(super) fn bot_member(m: &SetMember) -> bool {
    !matches!(m, SetMember::Worktree(_)) && m.key().id.starts_with("bot:")
}
fn color(g: RailGroup) -> Role {
    match g {
        WaitingForYou => Role::Love,
        ReadyForReview => Role::Success,
        Working => Role::Foam,
        Finished => Role::Muted,
    }
}
struct Line {
    text: String,
    timed: Option<(String, String, String, String)>,
    role: Role,
    header: bool,
    selected: bool,
    dim: bool,
    wait: Option<SetMember>,
    tick: bool,
}
pub(super) fn draw(
    s: &Pult,
    p: &mut Paint,
    a: Rect,
    rows: &[AgentStatusRecord],
    wide: bool,
    live: bool,
) {
    if a.height < 2 {
        return;
    }
    let ru = p.lang == UiLang::Ru;
    let v = s.project(rows);
    let iris = p.style(Role::Iris);
    if live {
        desk::roster(p, a, desk::total(s, &v), v.waiting);
    } else {
        let mut selector = format!("{} {}", p.tr("View:", "Видно:"), p.tr("All", "Все"));
        for set in s.sets.sets() {
            let name = set.title(ru);
            if s.view == View::OnlySet(set.id.clone()) {
                selector = format!("{} [★ {name}]", p.tr("View:", "Видно:"));
                break;
            }
            selector.push_str(&format!(" · ★ {name}"))
        }
        if s.view == View::All {
            p.line(a, 0, selector, iris);
        }
        p.line(
            a,
            1,
            format!(
                "{}   {} · {} {}",
                p.tr("Roster", "Состав"),
                desk::total(s, &v),
                v.waiting,
                p.tr("waiting", waiting_verb(v.waiting))
            ),
            p.theme.title(),
        );
    }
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
                p.tr("waiting", waiting_verb(b.waiting))
            ),
            Role::Iris,
            b.set.collapsed,
            b.rows.as_slice(),
        ))
    }
    let (working_items, unknown_items) =
        split_working_unknown(v.groups.get(&Working).map_or(&[], Vec::as_slice), rows);
    if s.view == View::All {
        for (title, role, folded, items) in [
            (
                p.tr("WAITING FOR YOU", "ЖДУТ ВАС"),
                color(WaitingForYou),
                false,
                v.groups.get(&WaitingForYou).map_or(&[][..], Vec::as_slice),
            ),
            (
                p.tr("READY FOR REVIEW", "ГОТОВ К ПРОВЕРКЕ"),
                color(ReadyForReview),
                false,
                v.groups.get(&ReadyForReview).map_or(&[][..], Vec::as_slice),
            ),
            (
                p.tr("WORKING", "РАБОТАЮТ"),
                color(Working),
                false,
                working_items.as_slice(),
            ),
        ] {
            sections.push((
                format!("{} {title} {}", marker(folded), items.len()),
                role,
                folded,
                items,
            ));
        }
        if !unknown_items.is_empty() {
            let folded = s.unknown_collapsed && s.query.is_empty();
            sections.push((
                format!(
                    "{} {} {}",
                    marker(folded),
                    p.tr("UNKNOWN", "НЕИЗВЕСТНО"),
                    unknown_items.len()
                ),
                Role::Muted,
                folded,
                unknown_items.as_slice(),
            ));
        }
        let fin = v.groups.get(&Finished).map_or(&[][..], Vec::as_slice);
        let folded = !s.finished && s.query.is_empty();
        sections.push((
            format!(
                "{} {} {}",
                marker(folded),
                p.tr("FINISHED", "ЗАВЕРШЕНЫ"),
                fin.len()
            ),
            color(Finished),
            folded,
            fin,
        ));
    }
    let index: BTreeMap<_, _> = rows.iter().map(|r| (SetMember::agent(r), r)).collect();
    let mut lines = vec![];
    let mut pos = 0;
    let mut focus = 0;
    for (text, role, collapsed, items) in sections {
        if items.is_empty() {
            continue;
        }
        lines.push(Line {
            text,
            timed: None,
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
            let session = s.stage.sessions.get(m);
            let runs_vibe = session.is_some_and(session_runs_vibe);
            let raw_base = session
                .filter(|s| s.hosted && !s.title.is_empty())
                .map(|s| s.title.as_str())
                .unwrap_or(name);
            let base_name = if runs_vibe && (raw_base == "—" || raw_base == m.key().id) {
                "vibe"
            } else {
                raw_base
            };
            let mut text = if session.is_some_and(|s| s.hosted) && m.key().host.0 == "local" {
                base_name.to_owned()
            } else {
                format!("{host}{base_name}")
            };
            if let Some(session) = session {
                if session.shell
                    && !base_name.eq_ignore_ascii_case("shell")
                    && base_name != "оболочка"
                {
                    text.push_str(p.tr(" · shell", " · оболочка"));
                }
                if session.sleeping {
                    text.push_str(p.tr(" · sleeping", " · спит"))
                } else if session.queued {
                    text.push_str(p.tr(" · queued", " · в очереди · предел автоматизаций"))
                }
            }
            let mut role = Role::Iris;
            let mut dim = false;
            let mut detail = String::new();
            let mut wait = None;
            let mut tick = false;
            let mut timed = None;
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
                    Working => p.glyph(["-", "\\", "|", "/"][(s.now_ms / 250) as usize % 4], "⠹"),
                    Finished => "-",
                };
                let d = &r.lead.details;
                let state = p.tr(&label.en, &label.ru);
                let secs = s.now_ms.saturating_sub(r.state_started_ms) / 1000;
                let runs_vibe = runs_vibe || is_vibe_cmd(base_name) || is_vibe_cmd(name);
                let cli = if runs_vibe || session.is_some_and(|s| s.shell) {
                    ""
                } else {
                    r.owner.provider.map_or("", Tier1Agent::slug)
                };
                let mark = if r.unseen && p.ascii && label.group == Working {
                    "*"
                } else {
                    ""
                };
                let failed = r.attention_state == AttentionState::Failed;
                let suffix = if failed && !wide {
                    state
                } else if cli.is_empty()
                    || cli.eq_ignore_ascii_case(base_name)
                    || cli.eq_ignore_ascii_case(name)
                    || cli.eq_ignore_ascii_case(&text)
                {
                    ""
                } else {
                    cli
                };
                let is_new = session.is_some_and(|s| s.new);
                let new_badge = if is_new {
                    p.tr(" new", " новый")
                } else {
                    ""
                };
                if failed && !wide {
                    if !suffix.is_empty() {
                        text.push(' ');
                        text.push_str(suffix);
                    }
                    text = format!("{glyph}{mark} {text}{new_badge}");
                } else {
                    let lead = format!("{glyph}{mark} ");
                    let tail = format!(" {}:{:02}{new_badge}", secs / 60, secs % 60);
                    let title_part = text.clone();
                    if !suffix.is_empty() {
                        text.push(' ');
                        text.push_str(suffix);
                    }
                    text = format!("{lead}{text}{tail}");
                    timed = Some((lead, title_part, suffix.to_owned(), tail));
                }
                if is_new {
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
                timed,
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
                    timed: None,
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
    if live && wide && !s.search && s.query.is_empty() && lines.len() + 4 <= a.height as usize {
        cards::draw(s, p, a, &lines);
        return;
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
                p.tr("waiting", waiting_verb(above))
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
    let has_bar = overflow && cap > 0;
    let row_budget = (a.width as usize).saturating_sub(2 + usize::from(has_bar));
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
            if live
                && wide
                && let Some((title, n)) =
                    l.text.split_once(" ").and_then(|(_, v)| v.rsplit_once(" "))
                && let Ok(n) = n.parse()
            {
                crate::commands::tree::tui::ui::editor_chrome::draw_section_header(
                    Rect::new(a.x, a.y + (y + i) as u16, row_budget as u16 + 2, 1),
                    title,
                    n,
                    l.role,
                    !l.text.starts_with("▸") && !l.text.starts_with("+"),
                    p.theme,
                    p.buf,
                );
            } else {
                p.line(a, y + i, &l.text, stripe)
            }
        } else {
            let row_text = match &l.timed {
                Some((lead, title, kind, tail)) => {
                    fit_timed_row(lead, title, kind, tail, row_budget, p.ascii, p.lang)
                }
                None => l.text.clone(),
            };
            p.line(a, y + i, format!("  {row_text}"), style);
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
        all_footer(p, a.width).to_owned()
    } else {
        format!(
            "{}: {} {} · {}",
            p.tr("Outside set", "Вне подборки"),
            v.outside_set_summary,
            p.tr("waiting", waiting_verb(v.outside_set_summary)),
            p.tr("show a", "показать a")
        )
    };
    p.line(
        a,
        h - 1,
        foot,
        if s.view == View::All {
            iris
        } else {
            p.style(Role::Love)
        },
    )
}

pub(super) fn all_footer(p: &Paint, width: u16) -> &'static str {
    let full = p.tr(
        "* Pin  s Sets  f Finished",
        "* Закрепить s Подборки f Завершённые",
    );
    if disp_width(full, p.ascii, p.lang) <= usize::from(width) {
        full
    } else {
        p.tr("* Pin  s Sets", "* Закрепить  s Подборки")
    }
}

fn disp_width(s: &str, ascii: bool, lang: UiLang) -> usize {
    use unicode_width::UnicodeWidthStr;
    super::super::agents_bridge::display_text(s, ascii, lang).width()
}

fn truncate_to(s: &str, max_w: usize, ascii: bool, lang: UiLang) -> String {
    use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};
    let clean = super::super::agents_bridge::display_text(s, ascii, lang);
    if clean.width() <= max_w {
        return clean;
    }
    let end = if ascii { "..." } else { "…" };
    let end_w = end.width();
    if max_w <= end_w {
        return end.chars().take(max_w).collect();
    }
    let mut left = max_w - end_w;
    let mut out = clean;
    if let Some((i, _)) = out.char_indices().find(|(_, c)| {
        let n = c.width().unwrap_or(0);
        if n > left {
            true
        } else {
            left -= n;
            false
        }
    }) {
        out.truncate(i);
    }
    out.push_str(end);
    out
}

fn fit_timed_row(
    lead: &str,
    title: &str,
    kind: &str,
    tail: &str,
    budget: usize,
    ascii: bool,
    lang: UiLang,
) -> String {
    let (lead_w, tail_w) = (disp_width(lead, ascii, lang), disp_width(tail, ascii, lang));
    if lead_w + tail_w >= budget {
        let trimmed = tail.trim_start();
        return if lead_w + disp_width(trimmed, ascii, lang) <= budget {
            format!("{lead}{trimmed}")
        } else {
            trimmed.to_owned()
        };
    }
    let (mid, title_w) = (budget - lead_w - tail_w, disp_width(title, ascii, lang));
    let end_w = if ascii { 3 } else { 1 };
    let middle = if !kind.is_empty() && title_w + 1 + disp_width(kind, ascii, lang) <= mid {
        format!("{title} {kind}")
    } else if !kind.is_empty() && title_w + 2 + end_w <= mid {
        format!(
            "{title} {}",
            truncate_to(kind, mid - title_w - 1, ascii, lang)
        )
    } else {
        truncate_to(title, mid, ascii, lang)
    };
    format!("{lead}{middle}{tail}")
}

pub(super) fn waiting_verb(n: usize) -> &'static str {
    if n % 10 == 1 && n % 100 != 11 {
        "ждёт"
    } else {
        "ждут"
    }
}
