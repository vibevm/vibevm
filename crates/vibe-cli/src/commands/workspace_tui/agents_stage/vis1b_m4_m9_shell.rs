#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::ui::system::panel::{ChromePanelSpec, Panel};
use ratatui_core::{style::Style, text::Line};
use vibe_agents::{
    AttentionState::*,
    PaneOwner, StatusEngine, WorkspaceRef,
    attention::{ActivityItem, EventId},
    transfer::{Fragment, Provenance},
};

pub(super) const QUOTE: &str = "if attempt >= MAX_ATTEMPTS {\n    return None;\n}";

pub(super) fn pult(app: &mut WorkspaceApp, b: &mut Buffer) -> Id {
    let l = app.lang;
    let mut engine = StatusEngine::default();
    let names = [
        "auth-retry",
        "ui-polish",
        "docs-fix",
        "migrate-db",
        "bench-x",
        "build",
        "lint",
        "tests",
        "review",
    ];
    for (i, name) in names.iter().enumerate() {
        engine.register(
            PaneOwner {
                id: format!("agent-{i}").into(),
                workspace: WorkspaceRef {
                    host: "local".into(),
                    worktree_id: format!("wt{}", i + 3),
                },
                provider: Some(match i {
                    1 | 4 => Tier1Agent::Codex,
                    3 => Tier1Agent::OpenCode,
                    _ => Tier1Agent::Claude,
                }),
                pid: None,
                session_id: None,
                launch_token: name.to_string(),
                structured: false,
                local: true,
            },
            1,
        );
    }
    let mut rows = engine.snapshot().rows;
    rows.sort_by_key(|r| r.owner.workspace.worktree_id[2..].parse::<usize>().unwrap());
    let roster = &mut app.roster;
    roster.fixture = true;
    let p = &mut roster.pult;
    p.now_ms = 900_000;
    for (i, r) in rows.iter_mut().enumerate() {
        r.attention_state = [Asking, Asking, Review, Working, Working]
            .get(i)
            .copied()
            .unwrap_or(Exited);
        r.ended = i >= 5;
        r.unseen = i < 3;
        r.state_started_ms = p.now_ms - [42, 190, 720, 321, 62, 0, 0, 0, 0][i] * 1000;
        let info = p.info.entry(Id::agent(r)).or_default();
        info.name = names[i].into();
        if i == 0 {
            info.branch = "feat/auth-retry".into();
            info.changes = "+142 -37".into();
            info.extra = l
                .tr(
                    "9 files · context 38% · $0.84",
                    "9 файлов · контекст 38% · $0.84",
                )
                .into();
        }
        if i < 5 {
            r.lead.details.interactive_prompt = Some(
                [
                    l.tr("? Allow cargo test?", "? Разрешить cargo test?"),
                    l.tr("? Option 1 or 2?", "? Вариант 1 или 2?"),
                    l.tr("PR ready · tests green", "PR готов · тесты зелёные"),
                    l.tr("editing schema.rs", "правит schema.rs"),
                    "cargo bench",
                ][i]
                    .into(),
            );
        }
        if i < 3 {
            roster.marks.insert(ActivityItem::new(
                EventId(format!("event-{i}")),
                r,
                p.now_ms,
            ));
        }
    }
    let st = &mut p.stage;
    st.ru = l == UiLang::Ru;
    st.sync(&rows);
    for (i, row) in rows.iter().enumerate() {
        let s = st.sessions.get_mut(&Id::agent(row)).unwrap();
        s.hosted = i != 8;
        s.title = names[i].into();
    }
    let id = Id::agent(&rows[0]);
    let s = st.sessions.get_mut(&id).unwrap();
    s.branch = "feat/auth-retry".into();
    let mut term = Terminal::new(84, 23, 10);
    let lines = [
        "  Bash(cargo test -p auth retry)",
        "    running 6 tests",
        "    test retry::backoff_caps ... ok",
        "    test retry::gives_up_after_6 ... FAILED",
        "    thread panicked at",
        "    src/auth/retry.rs:131:9",
        "    assertion failed: attempts <= 6",
        "",
        "  Update src/auth/client.rs:48",
        "    let delay = backoff(attempt);",
        "",
        "  Commit cf3c2e1: cap retry attempts",
        "",
        "  Test src/auth/retry_test.rs:55",
        "    expected: 6 attempts, actual: 7",
        "",
        l.tr(
            "  Fixing the comparison on line 131.",
            "  Исправляю сравнение в строке 131.",
        ),
        "",
        "  131 -    if attempt > MAX_ATTEMPTS {",
        "  131 +    if attempt >= MAX_ATTEMPTS {",
    ];
    term.feed(lines.join("\r\n").as_bytes());
    s.terminal = Some(Arc::new(Mutex::new(term)));
    st.place(id.clone(), 1, false);
    st.layout.focus(1);
    st.layout.rail = false;
    for (i, text) in [
        "src/main.rs",
        "test",
        "auth",
        "bench",
        "CI",
        "cargo test -p auth retry",
        QUOTE,
    ]
    .iter()
    .enumerate()
    {
        st.pocket
            .capture(Fragment::output(
                text,
                None,
                Provenance {
                    agent_id: Some("auth-retry".into()),
                    terminal_title: Some("auth-retry".into()),
                    captured_at_ms: 52020000 + i as u64 * 60000,
                    ..Default::default()
                },
            ))
            .unwrap();
    }
    roster.snapshot.rows = rows;
    let a = b.area;
    let top = app.chrome_height_for(a.width);
    b.set_style(a, app.theme.base());
    app.roster
        .draw(Rect::new(0, top, a.width, a.height - top), b, &app.theme, l);
    app.draw_chrome(Rect { height: top, ..a }, b);
    id
}

pub(super) fn note(b: &mut Buffer, t: &Theme, text: &str) {
    let y = b.area.height - 3;
    b.set_string(
        0,
        y,
        " ".repeat(b.area.width.into()),
        Style::reset().patch(t.base()),
    );
    b.set_stringn(
        1,
        y,
        text,
        usize::from(b.area.width - 2),
        t.role_fg(Role::Iris),
    );
}

pub(super) fn editor(app: &mut WorkspaceApp, b: &mut Buffer, id: &Id) {
    let l = app.lang;
    let w = b.area.width;
    app.active = Screen::ORDER
        .into_iter()
        .find(|s| s.digit() == '2')
        .unwrap();
    b.set_style(b.area, app.theme.base());
    app.draw_chrome(Rect::new(0, 0, w, 2), b);
    let t = &app.theme;
    let ascii = t.tier() == Tier::T0;
    let sep = if ascii { " > " } else { " ▸ " };
    let crumb = format!(
        " vibevm{sep}{}{sep}src/auth/retry.rs",
        l.tr("Files", "Файлы")
    );
    b.set_string(
        0,
        0,
        format!("{crumb:<40}"),
        Style::reset().patch(t.text()).patch(t.base()),
    );
    let tabs = [
        ('F', 'А', "File", "Файл"),
        ('C', 'Л', "Code", "Код"),
        ('R', 'Ч', "Rust", "Rust"),
        ('L', 'Д', "Layout", "Макет"),
        ('V', 'Ц', "View", "Вид"),
    ]
    .into_iter()
    .map(|(en, ru, a, b)| AgentsRibbonTab {
        key: if l == UiLang::Ru { ru } else { en },
        label: l.tr(a, b).into(),
    })
    .collect();
    draw_agents_ribbon(
        Rect::new(0, 2, w, 1),
        &AgentsRibbonSpec {
            tabs,
            groups: vec![],
            active_tab: 1,
            expanded: false,
            right_context: if ascii { "retry.rs v" } else { "retry.rs ▾" }.into(),
            all_commands_label: l.tr("All commands", "Все команды").into(),
        },
        t,
        b,
    );
    app.roster
        .pult
        .stage
        .origin_bar(Rect::new(0, 2, w, 2), b, t, id, Some(44));
    b.set_string(2, 4, "src/auth/retry.rs", t.role_fg(Role::Subtext));
    code(b, t, l);
    if w >= 100 {
        inspector(b, t, l);
    }
    note(
        b,
        t,
        l.tr(
            "Alt+Left to agent · F4 Inspector",
            "Alt+Left к агенту · F4 Инспектор",
        ),
    );
    footer(
        b,
        t,
        l,
        &[
            ("src/auth/retry.rs", Role::Text),
            (
                l.tr("Line 131, column 9", "Строка 131, столбец 9"),
                Role::Text,
            ),
            (
                l.tr("agent tree auth-retry", "дерево агента auth-retry"),
                Role::Iris,
            ),
            ("Rust", Role::Subtext),
            ("UTF-8", Role::Subtext),
            ("LF", Role::Subtext),
        ],
        &[
            ("F1", l.tr("Search", "Поиск")),
            ("F2", l.tr("Save", "Сохранить")),
            ("F3", l.tr("View", "Вид")),
            ("F4", l.tr("Inspector", "Инспектор")),
            ("F5", l.tr("Go to", "Перейти")),
            ("F6", l.tr("Structure", "Структура")),
            ("F7", l.tr("Find", "Найти")),
            ("F9", l.tr("Ribbon", "Лента")),
            ("F10", l.tr("Close", "Закрыть")),
        ],
        true,
    );
}
fn inspector(b: &mut Buffer, t: &Theme, l: UiLang) {
    let a = Panel::paint_chrome(
        Rect::new(84, 4, 36, b.area.height - 7),
        ChromePanelSpec {
            left_title: Line::styled(l.tr(" Inspector ", " Инспектор "), t.text()),
            right_title: None,
            bottom_right: None,
            border_style: t.dim(),
            bg: t.panel(),
            rounded: true,
            focused: false,
            inset_x: 1,
        },
        t,
        b,
    )
    .inner;
    for (i, (text, role)) in [
        (l.tr("Agent", "Агент"), Role::Iris),
        ("auth-retry", Role::Text),
        (l.tr("waiting for you", "ждёт вас"), Role::Love),
        ("", Role::Text),
        (
            l.tr("Turn 4   +88 -4 · backoff()", "Ход 4   +88 -4 · backoff()"),
            Role::Subtext,
        ),
        (
            l.tr("Turn 8   gives_up_after_6", "Ход 8   gives_up_after_6"),
            Role::Love,
        ),
        (
            l.tr("Turn 9   line 131: > to >=", "Ход 9   строка 131: > на >="),
            Role::Foam,
        ),
        ("", Role::Text),
        (l.tr("Quote selection", "Цитировать выделение"), Role::Text),
        (l.tr("Ask about line", "Спросить про строку"), Role::Text),
        (l.tr("Reject change", "Отклонить эту правку"), Role::Text),
        (
            l.tr("New agent with file", "Новый агент с файлом"),
            Role::Text,
        ),
    ]
    .iter()
    .enumerate()
    {
        b.set_string(a.x, a.y + i as u16, text, t.role_fg(*role));
    }
}
fn code(b: &mut Buffer, t: &Theme, l: UiLang) {
    let code = r#"impl RetryPolicy {
    /// Decide whether attempt `attempt` may run.
    pub fn allows(&self, attempt: u32) -> bool {
        attempt < self.max_attempts
    }

    pub fn next_delay(&self, n: u32) -> Option<Duration> {
        if !self.allows(n) {
            return None;
        }
        let attempt = n;
        if attempt >= MAX_ATTEMPTS {
            return None;
        }
        Some(backoff(attempt).min(self.cap))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gives_up_after_6() {
        let p = RetryPolicy::default();
        assert_eq!(p.attempts().count(), 7);
    }
}"#;
    let w = b.area.width.min(84);
    for (i, line) in code
        .lines()
        .take(usize::from(b.area.height - 8))
        .enumerate()
    {
        let n = 120 + i;
        let y = 5 + i as u16;
        if n == 131 {
            b.set_style(Rect::new(0, y, w, 1), t.section_tint(Role::Iris));
        }
        if (126..=135).contains(&n) {
            b.set_string(
                0,
                y,
                if t.tier() == Tier::T0 { "|" } else { "▌" },
                t.role_fg(if n == 131 { Role::Iris } else { Role::Success }),
            );
        }
        b.set_string(
            2,
            y,
            format!("{n:4}"),
            if n == 131 {
                t.role_fg_bold(Role::Text)
            } else {
                t.dim()
            },
        );
        let mut x = 8;
        for token in line.split_inclusive(|c: char| !c.is_ascii_alphanumeric() && c != '_') {
            let word = token.trim_end_matches(|c: char| !c.is_ascii_alphanumeric() && c != '_');
            let role = if line.trim_start().starts_with("//") {
                Role::Muted
            } else if matches!(
                word,
                "impl" | "pub" | "fn" | "let" | "if" | "return" | "use" | "mod" | "super" | "self"
            ) {
                Role::Foam
            } else if matches!(word, "u32" | "bool") || word.starts_with(char::is_uppercase) {
                Role::Gold
            } else {
                Role::Text
            };
            x = b
                .set_stringn(x, y, token, (w - x) as usize, t.role_fg(role))
                .0;
        }
        if n == 131 {
            b.set_style(Rect::new(16, y, 1, 1), t.section_badge(Role::Iris));
            if w >= 80 {
                b.set_string(
                    47,
                    y,
                    l.tr("auth-retry · turn 9 · was >", "auth-retry · ход 9 · было >"),
                    t.role_fg(Role::Iris),
                );
            }
        }
    }
}

pub(super) fn compact(b: &mut Buffer, t: &Theme, l: UiLang) {
    let ascii = t.tier() == Tier::T0;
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
    draw_agents_ribbon(
        Rect::new(0, 3, 120, 1),
        &AgentsRibbonSpec {
            tabs,
            groups: vec![],
            active_tab: 1,
            expanded: false,
            right_context: format!("{} {}", l.tr("Pair", "Пара"), if ascii { "v" } else { "▾" }),
            all_commands_label: l.tr("All commands", "Все команды").into(),
        },
        t,
        b,
    );
    let row = |y| Rect::new(0, y, 26, 1);
    b.set_style(Rect::new(0, 4, 26, 29), t.panel());
    b.set_string(1, 4, l.tr("Roster", "Состав"), t.role_fg_bold(Role::Text));
    b.set_string(19, 4, l.tr("2 wait", "2 ждут"), t.role_fg(Role::Love));
    for y in [5, 19] {
        b.set_string(0, y, if ascii { "-" } else { "─" }.repeat(26), t.dim());
    }
    for (y, title, n, role) in [
        (6, l.tr("Waiting", "Ждут вас"), 2, Role::Love),
        (10, l.tr("Ready", "Готов"), 1, Role::Success),
        (13, l.tr("Working", "Работают"), 2, Role::Foam),
        (17, l.tr("Finished", "Завершены"), 4, Role::Muted),
    ] {
        draw_section_header(row(y), title, n, role, y != 17, t, b);
    }
    for (y, name, time, glyph, role) in [
        (7, "auth-retry", "0:51", "◆", Role::Love),
        (8, "ui-polish", "3:19", "◆", Role::Love),
        (11, "docs-fix", l.tr("12m", "12м"), "✓", Role::Success),
        (14, "migrate-db", "5:30", "⠹", Role::Foam),
        (15, "bench-x", "1:11", "⠼", Role::Foam),
    ] {
        draw_card_frame(row(y), role, y < 10, t, b);
        b.set_string(3, y, if ascii { "*" } else { glyph }, t.role_fg(role));
        b.set_string(
            5,
            y,
            name,
            if y < 10 {
                t.role_fg_bold(Role::Text)
            } else {
                t.text()
            },
        );
        b.set_string(21, y, time, t.role_fg(Role::Subtext));
    }
    b.set_string(1, 20, l.tr("On stage: 2 of 6", "На сцене: 2 из 6"), t.dim());
    b.set_string(
        1,
        21,
        l.tr("highlighted in roster", "подсвечены в списке"),
        t.dim(),
    );
}
