#![deny(unsafe_code)]
use super::*;
mod actions;
mod composer;
mod find;
#[cfg(test)]
mod input_tests;
use crate::commands::tree::tui::ui::{
    editor_chrome::{ModeToggle, StatusSegmentStyled, draw_agents_status},
    system::panel::{ChromePanelSpec, Panel},
};
use ratatui_core::text::{Line, Span};
use vibe_agents::review::{
    comments::List,
    notes::{Holds, Menu, Scope},
};
#[cfg(test)]
pub(in super::super) mod frames;
#[derive(Default)]
pub struct Change {
    pub path: String,
    pub stats: String,
    pub diff: Vec<String>,
    pub line: u32,
    pub annotation: String,
}
#[derive(Default)]
pub struct ViewState {
    pub open: bool,
    pub turns: usize,
    pub steps: Vec<String>,
    pub summary: String,
    pub children: Vec<String>,
    pub files: Vec<Change>,
    pub notes: List,
    pub holds: Holds,
    pub tests: String,
    pub status: String,
    pub stats: String,
    pub request: Option<Action>,
    pub find: Option<String>,
    input: composer::Input,
    interaction: actions::Interaction,
    changes: bool,
    index: usize,
    fold: bool,
    expanded: bool,
}
pub enum Action {
    MergeReview,
    Compare,
    Open(String),
    Note(String, u32),
    Range(String, u32),
}
pub(super) fn key(s: &mut Pult, k: KeyEvent, rows: &[AgentStatusRecord]) -> bool {
    if s.stage.agent || s.stage.message.is_some() || s.stage.dialog.is_some() || desk::grid(s) {
        return false;
    }
    let Some(id) = s.stage.layout.current().cloned() else {
        return false;
    };
    if let Some(v) = s
        .conversations
        .get_mut(&id)
        .filter(|v| v.open && v.find.is_some())
    {
        v.find_key(k);
        return true;
    }
    let Some(row) = rows.iter().find(|r| SetMember::agent(r) == id) else {
        return false;
    };
    if let Some(v) = s
        .conversations
        .get_mut(&id)
        .filter(|v| v.open && v.input.active)
    {
        v.input.key(&mut s.stage, &id, k);
        return true;
    }
    if k.modifiers.intersects(M::CONTROL | M::ALT) {
        return false;
    }
    if let Some(v) = s.conversations.get_mut(&id).filter(|v| v.open)
        && v.interact(&s.stage, &id, row, k.code, s.now_ms)
    {
        return true;
    }
    let details = &row.lead.details;
    if k.code == K::Char('t') {
        if !s.conversations.contains_key(&id)
            && let Some(text) = &details.last_assistant_message
        {
            s.conversations.insert(
                id.clone(),
                ViewState {
                    summary: text.clone(),
                    steps: details.tool_name.iter().cloned().collect(),
                    ..Default::default()
                },
            );
        }
        if let Some(v) = s.conversations.get_mut(&id) {
            v.open = !v.open;
            if v.open {
                v.refresh(&s.stage, &id);
            }
            return true;
        }
        return false;
    }
    let Some(v) = s.conversations.get_mut(&id).filter(|v| v.open) else {
        return false;
    };
    match k.code {
        K::Esc => v.open = false,
        K::Char('i') => v.input.open(&s.stage, &id),
        K::PageUp => v.input.back = v.input.back.saturating_add(5),
        K::PageDown => v.input.back = v.input.back.saturating_sub(5),
        K::Char('y') => {
            let raw = details
                .last_assistant_message
                .as_deref()
                .unwrap_or(&v.summary);
            s.stage
                .copy_text(chat::markdown::plain_text(&chat::markdown::render(raw)));
        }
        K::Tab => v.changes = !v.changes,
        K::Up if v.changes => v.index = v.index.saturating_sub(1),
        K::Down if v.changes => v.index = (v.index + 1).min(v.files.len().saturating_sub(1)),
        K::Left => v.fold = true,
        K::Right => v.fold = false,
        K::Char(' ') => v.expanded = !v.expanded,
        K::Char('1') if row.attention_state == AttentionState::Review => {
            v.request = Some(Action::MergeReview)
        }
        K::Char('3') => v.request = Some(Action::Compare),
        K::Char('2') => {
            v.refresh_notes(&s.stage, &id);
            let menu = Menu {
                owner: row.owner.workspace.worktree_id.clone(),
                host: String::new(),
                scope: Scope::All,
            };
            if let Some(text) = v
                .holds
                .menu(&v.notes, &menu)
                .and_then(|b| b.conversation_draft())
            {
                s.stage.compose(None);
                if let Some(m) = s.stage.message.as_mut() {
                    m.draft = text
                }
            }
        }
        code => {
            let Some(action) = v
                .files
                .get(v.index)
                .and_then(|file| review_action(code, file))
            else {
                return false;
            };
            v.request = Some(action);
        }
    }
    v.consume(&mut s.stage, &id);
    true
}
fn region(a: Rect, x: u16, y: u16, w: u16, h: u16) -> Rect {
    Rect::new(a.x.saturating_add(x), a.y.saturating_add(y), w, h).intersection(a)
}
pub(super) fn draw(s: &Pult, p: &mut Paint, a: Rect, body: Rect, rows: &[AgentStatusRecord]) {
    let Some(id) = s.stage.layout.current() else {
        return;
    };
    let v = &s.conversations[id];
    let t = p.theme;
    let l = p.lang;
    let name = s.stage.title(id);
    let r = rows.iter().find(|r| SetMember::agent(r) == *id);
    let info = s.info.get(id);
    let branch = info.map_or("", |i| i.branch.as_str());
    let provider = r.and_then(|r| r.owner.provider).map_or("", |x| x.slug());
    let age = r.map_or(0, |r| s.now_ms.saturating_sub(r.state_started_ms) / 60000);
    let ready = r.is_some_and(|r| r.attention_state == AttentionState::Review);
    let state = if ready {
        l.tr("ready for review", "готов к проверке")
    } else {
        l.tr("Chat", "Беседа")
    };
    let role = if ready { Role::Success } else { Role::Foam };
    let accent = t.role_fg_bold(role);
    let ascii = p.ascii;
    let clean = |text: &str| super::super::agents_bridge::display_text(text, ascii, l);
    let inner = Panel::paint_chrome(
        a,
        ChromePanelSpec {
            left_title: Line::from(vec![
                Span::styled(
                    clean(&format!(" {} {name} ", if ready { "✓" } else { "·" })),
                    t.role_fg_bold(Role::Text),
                ),
                Span::styled(
                    clean(&format!(
                        "· {provider} · ⎇ {branch} ·  {} ",
                        l.tr("Terminal", "Терминал")
                    )),
                    t.dim(),
                ),
                Span::styled(
                    l.tr(" Chat ", " Беседа "),
                    accent.add_modifier(Modifier::REVERSED),
                ),
            ]),
            right_title: Some(Line::styled(
                format!(" {state} {age}{} ", l.tr("m", "м")),
                accent,
            )),
            bottom_right: None,
            border_style: t.role_fg(role),
            bg: t.base(),
            rounded: true,
            focused: true,
            inset_x: 1,
        },
        t,
        p.buf,
    )
    .inner;
    let h = inner.height.saturating_sub(3);
    let w = (inner.width / 2).saturating_sub(1);
    let narrow = inner.width < 68;
    let left = region(
        inner,
        0,
        1,
        if narrow {
            inner.width
        } else {
            w.saturating_sub(1)
        },
        h.saturating_sub(1),
    );
    let right = if narrow {
        left
    } else {
        region(inner, w + 2, 1, w, h.saturating_sub(1))
    };
    if !narrow {
        for y in 1..h {
            p.line(region(inner, w, y, 1, 1), 0, p.glyph("|", "│"), t.dim())
        }
    }
    let count = v.notes.values().filter(|n| n.sent_at.is_none()).count();
    if !narrow || !v.changes {
        let latest = r
            .and_then(|r| r.lead.details.last_assistant_message.as_deref())
            .unwrap_or(&v.summary);
        chat_column(
            p,
            left,
            v,
            count,
            latest,
            v.find.as_deref().unwrap_or(&s.query),
        )
    }
    if !narrow || v.changes {
        changes(p, right, v)
    }
    let footer = region(inner, 0, h, inner.width, 3);
    p.buf.set_style(footer, t.surface_band());
    p.line(
        footer,
        0,
        format!(" {} {name}", l.tr("Decision for", "Решение по")),
        t.role_fg_bold(Role::Text),
    );
    for (x, key, label, ink) in [
        (
            1,
            " 1 ",
            l.tr("Accept and merge", "Принять и слить").to_owned(),
            role,
        ),
        (
            23,
            " 2 ",
            format!("{} ({count})", l.tr("Send notes", "Отправить заметки")),
            Role::Warning,
        ),
        (
            51,
            " 3 ",
            l.tr("Compare with variant…", "Сравнить с вариантом…")
                .into(),
            Role::Subtext,
        ),
    ] {
        p.line(
            region(footer, x, 1, 3, 1),
            0,
            key,
            t.role_fg_bold(ink).add_modifier(Modifier::REVERSED),
        );
        p.line(region(footer, x + 4, 1, 30, 1), 0, label, t.text())
    }
    p.line(
        footer,
        2,
        l.tr(
            " Enter — open file · N — line · R — range · F — file note · Tab — chat / changes",
            " Enter — открыть · Н — строка · R — диапазон · F — файл · Tab — беседа/изменения",
        ),
        t.dim(),
    );
    let hint = v.interaction.hint(l);
    if !hint.is_empty() {
        p.line(footer, 2, hint, t.role_fg_bold(Role::Gold));
    }
    v.draw_find(p, footer);
    if v.input.active {
        v.input.draw(p, footer, provider);
    }
    let bar = Rect::new(body.x, body.bottom(), body.width, 2).intersection(p.buf.area);
    p.clear(bar);
    p.line(
        bar,
        0,
        l.tr(
            "i — Reply · Review: 1 Accept and merge · 2 Send notes · 3 Compare",
            "i — Ответ · Проверка: 1 Принять и слить · 2 Отправить заметки · 3 Сравнить",
        ),
        p.style(role),
    );
    let parts = [
        (name, Role::Text),
        (state, role),
        (branch, Role::Subtext),
        (&v.stats, Role::Success),
        (info.map_or("", |i| i.extra.as_str()), Role::Subtext),
    ]
    .map(|(text, role)| StatusSegmentStyled {
        text: clean(text),
        role: Some(role),
        bold: false,
    });
    draw_agents_status(
        region(bar, 0, 1, bar.width, 1),
        &parts,
        Some(&ModeToggle {
            left: l.tr("Desk", "Пульт").into(),
            right: l.tr("Agent", "Агент").into(),
            right_active: false,
        }),
        t,
        p.buf,
    );
}
fn chat_column(p: &mut Paint, a: Rect, v: &ViewState, count: usize, latest: &str, query: &str) {
    let t = p.theme;
    let l = p.lang;
    let dim = t.role_fg_bold(Role::Muted);
    p.line(
        a,
        0,
        format!(
            "{} · {} {}",
            l.tr("CHAT", "БЕСЕДА"),
            v.turns,
            l.tr("turns", "ход")
        ),
        dim,
    );
    p.line(
        a,
        1,
        format!(
            "{} {} · {} {}",
            if v.fold { "▸" } else { "▾" },
            l.tr("Plan", "План"),
            v.steps.len(),
            l.tr("steps", "шага")
        ),
        t.dim(),
    );
    let mut y = 2;
    if !v.fold {
        for step in v.steps.iter().take(5) {
            p.line(a, y, format!("✓ {step}"), p.style(Role::Subtext));
            p.line(a, y, "✓", p.style(Role::Success));
            y += 1
        }
    }
    if !v.children.is_empty() {
        p.line(
            a,
            y,
            format!(
                "▸ {} {}: {}",
                v.children.len(),
                l.tr("subagents", "субагента"),
                v.children.join(", ")
            ),
            t.dim(),
        );
        y += 1;
        if v.expanded {
            for child in &v.children {
                p.line(a, y, format!("  {child}"), t.text());
                y += 1
            }
        }
    }
    p.line(a, y, l.tr("● Summary", "● Итог"), t.text());
    p.line(a, y, "●", p.style(Role::Iris));
    let start = y as u16 + 2;
    let summary = region(a, 0, start, a.width, a.height.saturating_sub(start + 5));
    p.buf.set_style(summary, t.surface_band());
    let width = summary.width.saturating_sub(2);
    let (rendered, cursor) = chat::markdown::render_stream(latest, latest.len());
    let prefix = &rendered[..cursor];
    let matches = !query.is_empty()
        && chat::markdown::plain_text(prefix)
            .to_lowercase()
            .contains(&query.to_lowercase());
    let lines = crate::commands::tree::tui::ui::markdown_editor::render_safe(prefix, width, t);
    let offset = v.match_offset(&lines).unwrap_or_else(|| {
        lines
            .len()
            .saturating_sub(summary.height as usize)
            .saturating_sub(v.input.back)
    });
    for (row, line) in lines
        .into_iter()
        .skip(offset)
        .take(summary.height.into())
        .enumerate()
    {
        let mut x = 1;
        for span in line.spans {
            let ink = if matches {
                span.style.add_modifier(Modifier::REVERSED)
            } else {
                span.style
            };
            p.line(
                region(summary, x, row as u16, summary.width.saturating_sub(x), 1),
                0,
                &span.content,
                ink,
            );
            x = x.saturating_add(span.width() as u16);
        }
    }
    let n = a.height.saturating_sub(4) as usize;
    p.line(
        a,
        n,
        format!("{} · {count}", l.tr("NOTES TO AGENT", "ЗАМЕТКИ АГЕНТУ")),
        dim,
    );
    for (i, c) in v
        .notes
        .values()
        .filter(|c| c.sent_at.is_none())
        .take(3)
        .enumerate()
    {
        for (j, s) in format!(
            "✎ {}:{} {}",
            review::notes::basename(&c.file_path),
            c.anchor(matches!(l, UiLang::Ru)),
            chat::markdown::plain_text(&chat::markdown::render(&c.body))
        )
        .lines()
        .enumerate()
        {
            p.line(a, n + i + j + 1, s, p.style(Role::Subtext))
        }
    }
}
fn changes(p: &mut Paint, a: Rect, v: &ViewState) {
    let t = p.theme;
    let l = p.lang;
    p.line(
        a,
        0,
        format!(
            "{} · {} {} {}",
            l.tr("CHANGES", "ИЗМЕНЕНИЯ"),
            v.files.len(),
            l.tr("files", "файла"),
            v.stats
        ),
        t.role_fg_bold(Role::Muted),
    );
    for (i, f) in v.files.iter().take(4).enumerate() {
        let row = region(a, 0, i as u16 + 1, a.width, 1);
        if i == v.index {
            p.buf.set_style(row, t.row_selection());
        }
        p.line(
            row,
            0,
            format!("  {}", f.path),
            if i == v.index {
                t.role_fg_bold(Role::Text)
            } else {
                t.role_fg(Role::Text)
            },
        );
        if i == v.index {
            p.line(row, 0, "▌", t.role_fg(Role::Success));
        }
        let x = a.width.saturating_sub(f.stats.len() as u16 + 1);
        p.line(
            region(row, x, 0, row.width, 1),
            0,
            &f.stats,
            p.style(Role::Success),
        )
    }
    if let Some(f) = v.files.get(v.index) {
        for (i, line) in f.diff.iter().take(7).enumerate() {
            let ink = match line.as_bytes().first() {
                Some(b'+') => Role::Success,
                Some(b'-') => Role::Love,
                Some(b'@') => Role::Muted,
                _ => Role::Subtext,
            };
            let row = region(a, 0, i as u16 + 5, a.width, 1);
            let style = match ink {
                Role::Success => t.role_fg(ink).bg(t.diff_added_bg()),
                Role::Love => t.role_fg(ink).bg(t.diff_removed_bg()),
                _ => t.role_fg(ink),
            };
            p.buf.set_style(row, style);
            p.line(row, 0, format!(" {line}"), style)
        }
        if !f.annotation.is_empty() {
            let badge = region(a, 0, 12, a.width, 1);
            p.buf.set_style(badge, t.surface_band());
            p.line(
                badge,
                0,
                format!(
                    " ✎ {}  {}",
                    f.line,
                    chat::markdown::plain_text(&chat::markdown::render(&f.annotation))
                ),
                t.role_fg(Role::Warning),
            )
        }
    }
    p.line(
        a,
        14,
        format!("{}   {}", l.tr("Tests", "Тесты"), v.tests),
        p.style(Role::Success),
    );
    p.line(
        a,
        15,
        format!("PR      {}", v.status),
        p.style(Role::Subtext),
    )
}

fn review_action(code: K, file: &Change) -> Option<Action> {
    Some(match code {
        K::Enter => Action::Open(file.path.clone()),
        K::Char('f' | 'F' | 'ф' | 'Ф') => Action::Note(file.path.clone(), 0),
        K::Char('r' | 'R' | 'р' | 'Р') => Action::Range(file.path.clone(), file.line),
        K::Char('n' | 'N' | 'н' | 'Н') => Action::Note(file.path.clone(), file.line),
        _ => return None,
    })
}
#[test]
fn review_keys() {
    let file = Change {
        line: 7,
        ..Default::default()
    };
    for c in "rRрР".chars() {
        assert!(matches!(
            review_action(K::Char(c), &file),
            Some(Action::Range(_, 7))
        ));
    }
    for c in "fFфФ".chars() {
        assert!(matches!(
            review_action(K::Char(c), &file),
            Some(Action::Note(_, 0))
        ));
    }
}
