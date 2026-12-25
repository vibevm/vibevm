#![deny(unsafe_code)]
use super::super::{
    Screen, WorkspaceApp,
    agents_stage::{
        layout::Preset,
        menu::{Dialog, Item},
    },
};
use super::*;
use crate::commands::tree::tui::theme::PaletteName;
use vibe_agents::{
    term::Terminal,
    transfer::{Fragment, Provenance},
};
use vibe_settings::agents::{Kind, Origin, Preset as Slot, PresetScope};

fn terminal(i: usize, grid: bool, l: UiLang, ascii: bool, theme: &Theme) -> Terminal {
    let fg = |role| vis1a_frames::color_sgr(38, theme.role_fg(role).fg.unwrap_or_default());
    let mut term = Terminal::new(if grid { 53 } else { 84 }, if grid { 12 } else { 24 }, 10);
    let mut lines = match i {
        1 => vec![
            "• Edited src/ui/ribbon.rs (+58 −12)",
            "• Ran just snapshots",
            "  └ 2 snapshots updated",
            "",
            "Variant 2 is 3 rows tall and keeps every",
            "group label. Variant 1 drops the labels.",
            "",
            "Which variant should stay: 1 or 2?",
            "",
            "▌ Ask Codex to do anything",
        ],
        3 => vec![
            "▣ Edit migrations/0031_feed.sql",
            "▣ Run cargo sqlx migrate run",
            "  applying 0029_tags … ok",
            "  applying 0030_users … ok",
            "  applying 0031_feed … ⠹",
            "",
            "▣ Edit src/db/schema.rs",
            "  +    pub feed_ttl: i64,",
            "  +    pub feed_cap: u32,",
            "",
            "",
            "⠹ Working… 5:21 · esc to interrupt",
        ],
        4 => vec![
            "• Running cargo bench -p wt",
            "  wt/status/1k    time: [1.21 ms 1.23 ms 1.26 ms]",
            "  wt/status/10k   time: [11.8 ms 12.0 ms 12.3 ms]",
            "                 change: [−4.1% −2.9% −1.6%]",
            "  wt/diff/large   time: [48.2 ms 49.0 ms 49.9 ms]",
            "                 change: [+7.9% +9.4% +10.8%]",
            "  Performance has regressed.",
            "",
            "◦ Working (1m 02s • esc to interrupt)",
        ],
        _ if grid => vec![
            "● Update src/auth/retry.rs",
            "  ⎿ Added 88 lines, removed 4 lines",
            "● Now I'll run the auth tests.",
            "",
        ],
        _ => vec![
            "",
            l.tr(
                "> Add retries with exponential backoff to the auth client",
                "> Добавь повторные попытки с экспоненциальной задержкой в клиент",
            ),
            l.tr("  and cover with tests", "  авторизации и покрой тестами"),
            "",
            "● Read src/auth/client.rs (212 lines)",
            "● Update src/auth/retry.rs",
            "  ⎿ Added 88 lines, removed 4 lines",
            "    86 + /// Backoff for attempt N, capped at 6.4 s.",
            "    87 + #[must_use]",
            "    88 + pub fn backoff(attempt: u32) -> Duration {",
            "    89 +     Duration::from_millis(100 * 2u64.pow(attempt.min(6)))",
            "    90 + }",
            "",
            "● Now I'll run the auth tests to confirm the retry path.",
            "",
        ],
    };
    let mut body = Vec::new();
    if i == 0 {
        let title = if grid { " Bash " } else { " Bash command " };
        let width = if grid { 44 } else { 62 };
        body.push(format!("╭{title}{}╮", "─".repeat(width - title.len() - 2)));
        let fields = if grid {
            vec![
                "cargo test -p auth retry",
                "Do you want to proceed?",
                "❯ 1. Yes   2. Always   3. No",
            ]
        } else {
            vec![
                "cargo test -p auth retry",
                "Run the retry tests in the auth crate",
                "",
                "Do you want to proceed?",
                "❯ 1. Yes",
                "  2. Yes, and don't ask again for cargo test",
                "  3. No, and tell the agent what to do",
            ]
        };
        for field in fields {
            body.push(format!("│ {field:<w$}│", w = width - 3));
        }
        body.push(format!("╰{}╯", "─".repeat(width - 2)));
        lines.extend(body.iter().map(String::as_str));
    }
    term.feed(b"\x1b[?25l");
    for (n, line) in lines.into_iter().enumerate() {
        if n > 0 {
            term.feed(b"\r\n");
        }
        let text = super::super::agents_bridge::display_text(line, ascii, l);
        if ascii || theme.tier() == Tier::T0 {
            term.feed(text.as_bytes());
            continue;
        }
        if !grid && i == 0 && (7..=11).contains(&n) {
            let bg = vis1a_frames::color_sgr(48, theme.diff_added_bg());
            term.feed(format!("    {bg}").as_bytes());
            let padded = format!("{:<70}", text.trim_start());
            let mut start = 0;
            for (end, separator) in padded
                .char_indices()
                .filter(|(_, c)| !c.is_alphanumeric() && *c != '_')
            {
                let word = &padded[start..end];
                let role = match word {
                    _ if n == 7 => Role::Muted,
                    "86" | "87" | "88" | "89" | "90" => Role::Muted,
                    _ if n == 8 => Role::Gold,
                    "pub" => Role::VibeOrange,
                    "fn" => Role::Iris,
                    "backoff" | "from_millis" | "pow" | "min" => Role::Foam,
                    "u32" | "Duration" => Role::Gold,
                    "100" | "2u64" | "6" => Role::Rose,
                    _ => Role::Text,
                };
                let rest = if n == 7 {
                    Role::Muted
                } else if n == 8 {
                    Role::Gold
                } else {
                    Role::Text
                };
                term.feed(format!("{}{word}{}{separator}", fg(role), fg(rest)).as_bytes());
                start = end + separator.len_utf8();
            }
            term.feed(b"\x1b[0m");
            continue;
        }
        if let Some(inner) = line.strip_prefix("│ ").and_then(|s| s.strip_suffix('│')) {
            let role = if inner.starts_with("Run ") {
                Role::Muted
            } else if inner.starts_with('❯') {
                Role::Foam
            } else if inner.trim_start().starts_with(['2', '3']) {
                Role::Subtext
            } else {
                Role::Text
            };
            let bold = if inner.starts_with("cargo ") {
                "\x1b[1m"
            } else {
                ""
            };
            let inner = inner.replace("   2.", &format!("{}   2.", fg(Role::Subtext)));
            term.feed(
                format!(
                    "{}│ {}{bold}{inner}\x1b[22m{}│\x1b[0m",
                    fg(Role::Gold),
                    fg(role),
                    fg(Role::Gold)
                )
                .as_bytes(),
            );
            continue;
        }
        let role = if line.starts_with(['╭', '╰']) {
            Role::Gold
        } else if i == 1 && line.starts_with("Which variant") {
            term.feed(b"\x1b[1m");
            Role::Gold
        } else if line.contains(" + ") || line.contains("change: [−") {
            Role::Success
        } else if line.contains("regressed") || line.contains("change: [+") {
            Role::Love
        } else {
            Role::Text
        };
        term.feed(format!("{}{text}\x1b[0m", fg(role)).as_bytes());
    }
    term
}
pub(super) fn populate(app: &mut WorkspaceApp, grid: bool, ascii: bool) {
    use AttentionState::*;
    let l = app.lang;
    app.roster.fixture = true;
    let mut rows = tests::rows(9);
    let names = [
        "auth-retry",
        "ui-polish",
        "docs-fix",
        "migrate-db",
        "bench-x",
    ];
    let notes = [
        l.tr("? Allow cargo test?", "? Разрешить cargo test?"),
        l.tr("? Variant 1 or 2?", "? Вариант 1 или 2?"),
        l.tr("PR ready · tests green", "PR готов · тесты зелёные"),
        l.tr("▁▂▃▅▇▆▃ editing schema.rs", "▁▂▃▅▇▆▃ правит schema.rs"),
        "▁▁▂▂▃▂▁ cargo bench",
    ];
    let p = &mut app.roster.pult;
    p.now_ms = 900_000;
    for (i, r) in rows.iter_mut().enumerate() {
        r.attention_state = [Asking, Asking, Review, Working, Working]
            .get(i)
            .copied()
            .unwrap_or(Exited);
        r.outcome = None;
        r.ended = i >= 5;
        r.unseen = i < 3;
        if i >= 5 {
            continue;
        }
        r.owner.provider = Some(match i {
            1 | 4 => Tier1Agent::Codex,
            3 => Tier1Agent::OpenCode,
            _ => Tier1Agent::Claude,
        });
        r.owner.workspace.worktree_id = format!("wt{}", i + 3);
        r.state_started_ms = p.now_ms - [42, 190, 720, 321, 62][i] * 1000;
        r.lead.details.interactive_prompt = Some(notes[i].into());
        if i == 0 {
            r.lead.details.tool_input = Some("cargo test -p auth retry".into());
        }
        let info = p.info.entry(SetMember::agent(r)).or_default();
        info.name = names[i].into();
        match i {
            0 => {
                info.branch = "feat/auth-retry".into();
                info.changes = "+142 -37".into();
                info.extra = l
                    .tr(
                        "9 files · context 38% · $0.84",
                        "9 файлов · контекст 38% · $0.84",
                    )
                    .into();
            }
            1 => info.status = l.tr("● 1 new", "● 1 новое").into(),
            4 => info.status = l.tr("↓ 3 new", "↓ 3 новых").into(),
            _ => {}
        }
    }
    let st = &mut p.stage;
    st.ru = l == UiLang::Ru;
    st.sync(&rows);
    st.layout.area = Rect::new(6, 4, 114, 29);
    if grid {
        assert!(st.layout.preset(Preset::Grid(2)));
    }
    for (i, r) in rows.iter().enumerate() {
        let id = SetMember::agent(r);
        let session = st.sessions.get_mut(&id).unwrap();
        session.hosted = i != 8;
        if i < 5 {
            session.title = names[i].into();
            session.terminal = Some(std::sync::Arc::new(std::sync::Mutex::new(terminal(
                i, grid, l, ascii, &app.theme,
            ))));
        }
    }
    for (slot, i) in [0, 1, 3, 4]
        .into_iter()
        .enumerate()
        .take(if grid { 4 } else { 1 })
    {
        st.place(SetMember::agent(&rows[i]), slot as u32 + 1, false);
    }
    st.layout.focus(1);
    st.layout.rail = false;
    for (n, text) in [
        "src/main.rs",
        "test",
        "auth",
        "bench",
        "CI",
        "«CI #4121 упал»",
        "retry.rs:88–90",
    ]
    .iter()
    .enumerate()
    {
        let source = if n == 5 { "bench-x" } else { "auth-retry" };
        st.pocket
            .capture(Fragment::output(
                text,
                None,
                Provenance {
                    agent_id: Some(source.into()),
                    captured_at_ms: n as u64,
                    ..Default::default()
                },
            ))
            .unwrap();
    }
    for (i, r) in rows.iter().take(3).enumerate() {
        use vibe_agents::attention::{ActivityItem, EventId};
        app.roster.marks.insert(ActivityItem::new(
            EventId(format!("event-{i}")),
            r,
            p.now_ms,
        ));
    }
    app.roster.snapshot.rows = rows;
}
fn presets(s: &mut Pult, l: UiLang) {
    let st = &mut s.stage;
    for (i, (key, label)) in "бвгдеж"
        .chars()
        .zip([
            l.tr("Review changes", "Проверь изменения"),
            l.tr("Write tests for selection", "Напиши тесты к выделенному"),
            l.tr("Analyze error", "Разбери ошибку"),
            l.tr("Summarize work", "Кратко: что сделано"),
            "cargo test -p auth",
            "git status -sb",
        ])
        .enumerate()
    {
        let text = if i == 2 {
            l.tr("Analyze the error: find the cause, suggest\na minimal fix and a regression test.\nStay within the auth module.\n\nError: <selection>\ntest retry::gives_up_after_6 ... FAILED\nexpected: 6400, got: 3200","Разбери ошибку ниже: найди причину, предложи\nминимальную правку и тест, который её ловит.\nНе трогай код вне модуля auth.\n\nОшибка: <выделенное>\ntest retry::gives_up_after_6 ... FAILED\nexpected: 6400, got: 3200")
        } else {
            label
        };
        st.slots.insert(
            key,
            Slot {
                slot: key,
                id: i.to_string(),
                label: label.into(),
                kind: if i < 4 {
                    Kind::AgentPrompt
                } else {
                    Kind::ShellCommand
                },
                text: text.into(),
                scope: PresetScope::Global,
                enter: Some(i >= 4),
                origin: if i < 2 { Origin::Project } else { Origin::User },
            },
        );
    }
    st.action("agents.presets.open", None);
    let d = st.dialog.as_mut().unwrap();
    for key in ['е', 'ж'] {
        d.add(st.slots[&key].label.clone(), Item::Slot(key));
    }
    d.index = 2;
}
pub(super) fn backdrop(app: &mut WorkspaceApp, b: &mut Buffer, paused: bool) {
    let st = &mut app.roster.pult.stage;
    st.paused = paused.then(|| "pressure".into());
    st.paused_since = paused.then(|| "14:20".into());
    st.paused_pending = if paused { 3 } else { 0 };
    b.set_style(b.area, app.theme.base());
    let top = app.chrome_height_for(b.area.width);
    let area = Rect::new(0, top, b.area.width, b.area.height - top);
    app.roster.draw(area, b, &app.theme, app.lang);
}

fn architects(app: &mut WorkspaceApp) {
    let l = app.lang;
    let rows = &mut app.roster.snapshot.rows;
    let p = &mut app.roster.pult;
    p.sets
        .rename(PINNED, l.tr("Architects", "Архитекторы"))
        .unwrap();
    for name in ["UI", "DB", "CI"] {
        p.sets.create(name).unwrap();
    }
    for i in [0, 3] {
        p.sets.add(PINNED, SetMember::agent(&rows[i])).unwrap();
    }
    for i in [2, 4] {
        rows[i].attention_state = AttentionState::Asking;
    }
    p.view = View::OnlySet(PINNED.into());
}

fn launch(l: UiLang) -> new_dialog::NewDialog {
    let mut d = new_dialog::NewDialog::default();
    d.task = l
        .tr(
            "Check @auth-retry and add an edge case test",
            "Проверь @auth-retry и добавь граничный тест",
        )
        .into();
    d.from = "main".into();
    d.branch = "agent/feed-retry-cap".into();
    d.tree = "~/wt/vibevm/feed-retry-cap".into();
    d.provider = Tier1Agent::ALL
        .iter()
        .position(|a| *a == Tier1Agent::Claude)
        .unwrap();
    d.model = "opus".into();
    d.effort = "high".into();
    d.preflight.insert(
        d.agent(),
        new_dialog::Preflight {
            ready: true,
            model_flag: true,
            detail: String::new(),
        },
    );
    d
}

#[test]
fn dimmed_section_counts_keep_inverse_ink() {
    use crate::commands::tree::tui::ui::editor_chrome::draw_section_header;
    let theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let a = Rect::new(0, 0, 32, 1);
    for (role, n) in [
        (Role::Love, 2),
        (Role::Success, 1),
        (Role::Foam, 2),
        (Role::Muted, 4),
    ] {
        let mut buf = Buffer::empty(a);
        draw_section_header(a, "Title", n, role, true, &theme, &mut buf);
        Paint {
            buf: &mut buf,
            theme: &theme,
            lang: UiLang::Ru,
            ascii: false,
        }
        .dim_backdrop(a);
        let digit = &buf[(29, 0)];
        assert_eq!(digit.symbol(), n.to_string());
        assert_ne!(digit.fg, digit.bg);
        assert_eq!(Some(digit.fg), theme.section_badge(role).fg);
    }
}

#[test]
fn export_pult() -> anyhow::Result<()> {
    let Some(dir) = std::env::var_os("VIS1_FRAMES_DIR").map(std::path::PathBuf::from) else {
        return Ok(());
    };
    std::fs::create_dir_all(&dir)?;
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().join("vibevm");
    std::fs::create_dir_all(&root)?;
    for (w, h, l, tier) in [
        (120, 36, UiLang::Ru, Tier::T3),
        (120, 36, UiLang::En, Tier::T3),
        (120, 36, UiLang::Ru, Tier::T0),
        (64, 24, UiLang::Ru, Tier::T3),
    ] {
        for target in [
            "01-pult",
            "02-grid",
            "09-pane-menu",
            "10-view-chooser",
            "11-presets",
            "m6-new",
            "m11-sets",
        ] {
            let mut app = WorkspaceApp::new(Screen::Agents, None, root.clone(), None, true);
            app.lang = l;
            app.theme = Theme::new(PaletteName::MisanthropicDark, tier);
            populate(&mut app, target == "02-grid", tier == Tier::T0);
            let top = app.chrome_height_for(w);
            let mut b = Buffer::empty(Rect::new(0, 0, w, h));

            let p = &mut app.roster.pult;
            let st = &mut p.stage;
            match target {
                "09-pane-menu" => {
                    let id = st.layout.current().unwrap();
                    st.dialog = Some(Dialog::pane(&st.sessions[id], st.ru));
                }
                "10-view-chooser" => {
                    st.action("stage.layout.choose", None);
                    st.dialog.as_mut().unwrap().index = 4;
                }
                "11-presets" => presets(p, l),
                "m6-new" => p.new_dialog = Some(launch(l)),
                "m11-sets" => architects(&mut app),
                _ => {}
            }
            backdrop(&mut app, &mut b, false);
            app.draw_chrome(Rect::new(0, 0, w, top), &mut b);
            let text: String = b.content.iter().map(|cell| cell.symbol()).collect();
            assert!(text.contains("vibevm") && text.contains("auth-retry"));
            if tier == Tier::T0 {
                assert!(!text.contains(['⎇', '◆', '▌', '╭', '╰']));
            }
            if w == 120 && tier == Tier::T3 {
                assert!(
                    text.contains(if target == "m11-sets" {
                        l.tr("Inbox", "Входящие")
                    } else {
                        l.tr("Inbox 3", "Входящие 3")
                    }) && text.contains(l.tr("Pocket 7", "Карман 7"))
                );
                if target == "m11-sets" {
                    assert!(
                        text.contains(l.tr("Outside set: 3 waiting", "Вне подборки: 3 ждут")),
                        "{text}"
                    );
                }
                assert!(
                    text.contains(match target {
                        "01-pult" => "feat/auth-retry",
                        "02-grid" => "migrate-db",
                        "09-pane-menu" => l.tr("Copy selection", "Копировать выделенное"),
                        "10-view-chooser" => l.tr("Equalize panes", "Выровнять окна поровну"),
                        "m6-new" => l.tr("New agent", "Новый агент"),
                        "m11-sets" => l.tr("★ Architects · 1 of 4", "★ Архитекторы · 1 из 4"),
                        _ => l.tr("SHELL COMMANDS", "КОМАНДЫ ОБОЛОЧКИ"),
                    }),
                    "{target}: {text}"
                );
            }
            let locale = l.tr("en", "ru");
            std::fs::write(
                dir.join(format!("{target}-{locale}-{tier:?}-{w}x{h}.ansi")),
                vis1a_frames::ansi(&b),
            )?;
        }
    }
    Ok(())
}
