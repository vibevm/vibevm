#![deny(unsafe_code)]
use super::super::{Screen, WorkspaceApp};
use super::*;
use crate::commands::tree::tui::theme::{PaletteName, Tier};
use vibe_agents::AttentionState::*;
use vibe_agents::{
    sets::SetMember,
    transfer::{Fragment, Provenance},
    *,
};
pub(super) fn rows(n: usize) -> Vec<AgentStatusRecord> {
    let mut engine = StatusEngine::default();
    engine.register(
        PaneOwner {
            id: "test".into(),
            workspace: WorkspaceRef {
                host: "local".into(),
                worktree_id: "work".into(),
            },
            provider: Some(Tier1Agent::Qwen),
            pid: None,
            session_id: None,
            launch_token: "test".into(),
            structured: false,
            local: true,
        },
        1,
    );
    let template = engine.snapshot().rows.remove(0);
    (0..n)
        .map(|i| {
            let mut r = template.clone();
            r.owner.id = format!("item{i}").into();
            r.attention_state = [Failed, Asking, Review, Unknown, Exited]
                .get(i)
                .copied()
                .unwrap_or(Working);
            r.state_started_ms = i as u64;
            r.outcome = (i == 0).then_some(TurnOutcome::Interruption);
            r.unseen = false;
            r
        })
        .collect()
}
pub(super) fn populate(app: &mut WorkspaceApp) {
    use AttentionState::*;
    let l = app.lang;
    app.roster.fixture = true;
    let mut rows = rows(9);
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
    for (i, r) in rows.iter().enumerate() {
        let id = SetMember::agent(r);
        let session = st.sessions.get_mut(&id).unwrap();
        session.hosted = i != 8;
        if i < 5 {
            session.title = names[i].into();
            session.terminal = Some(std::sync::Arc::new(std::sync::Mutex::new(
                term::Terminal::new(84, 24, 10),
            )));
        }
    }
    st.place(SetMember::agent(&rows[0]), 1, false);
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
pub(super) fn ansi(buf: &Buffer) -> String {
    use std::fmt::Write;
    let mut text = String::new();
    for row in buf.content.chunks_exact(usize::from(buf.area.width)) {
        let mut previous = None;
        for cell in row {
            let style = (cell.fg, cell.bg, cell.modifier);
            if previous != Some(style) {
                text.push_str("\x1b[0m");
                for (prefix, color) in [(38, cell.fg), (48, cell.bg)] {
                    text.push_str(&color_sgr(prefix, color));
                }
                for (name, _) in cell.modifier.iter_names() {
                    let n = match name {
                        "BOLD" => 1,
                        "DIM" => 2,
                        "ITALIC" => 3,
                        "UNDERLINED" => 4,
                        "REVERSED" => 7,
                        _ => continue,
                    };
                    write!(text, "\x1b[{n}m").unwrap();
                }
                previous = Some(style);
            }
            text.push_str(cell.symbol());
        }
        text.push_str("\x1b[0m\n");
    }
    text
}

pub(super) fn color_sgr(prefix: u8, color: ratatui_core::style::Color) -> String {
    use ratatui_core::style::Color::*;
    let index = match color {
        Reset => return String::new(),
        Rgb(r, g, b) => return format!("\x1b[{prefix};2;{r};{g};{b}m"),
        Indexed(n) => n,
        Black => 0,
        Red => 1,
        Green => 2,
        Yellow => 3,
        Blue => 4,
        Magenta => 5,
        Cyan => 6,
        Gray => 7,
        DarkGray => 8,
        LightRed => 9,
        LightGreen => 10,
        LightYellow => 11,
        LightBlue => 12,
        LightMagenta => 13,
        LightCyan => 14,
        White => 15,
    };
    format!("\x1b[{prefix};5;{index}m")
}

#[test]
fn browser_frames() -> anyhow::Result<()> {
    let tmp = tempfile::tempdir()?;
    for l in [UiLang::Ru, UiLang::En] {
        for tier in [Tier::T3, Tier::T0] {
            let mut app =
                WorkspaceApp::new(Screen::Agents, None, tmp.path().to_owned(), None, true);
            app.lang = l;
            app.theme = Theme::new(PaletteName::MisanthropicDark, tier);
            populate(&mut app);
            let mut b = Buffer::empty(Rect::new(0, 0, 120, 36));
            let top = app.chrome_height_for(120);
            b.set_style(b.area, app.theme.base());
            app.roster
                .draw(Rect::new(0, top, 120, 36 - top), &mut b, &app.theme, l);
            app.draw_chrome(Rect::new(0, 0, 120, top), &mut b);
            let mut view = Preview {
                fixture: true,
                selected: true,
                inspector: true,
                ..Default::default()
            };
            view.draw(
                &mut b,
                &app.theme,
                l,
                Rect::new(32, 7, 88, 26),
                tier == Tier::T0,
            );
            view.click(0, 0);
            assert_eq!(view.key("P"), None);
            view.click(view.button.x, view.button.y);
            assert_eq!(view.key("Ц"), Some(Intent::Quote));
            let text = ansi(&b);
            assert!(text.contains("button.checkout"));
            assert!(text.contains(l.tr("Launch", "Запуск")));
            if let Some(dir) = std::env::var_os("VIS1_FRAMES_DIR").map(std::path::PathBuf::from) {
                std::fs::create_dir_all(&dir)?;
                let locale = l.tr("en", "ru");
                std::fs::write(
                    dir.join(format!("27-browser-window-{locale}-{tier:?}-120x36.ansi")),
                    text,
                )?;
            }
        }
    }
    Ok(())
}

#[test]
fn split_escape_and_custom_shortcut() -> anyhow::Result<()> {
    use super::super::agents_stage::hint_mode::Hit;
    use ratatui_crossterm::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
    use vibe_agents::browser::session;
    let dir = tempfile::tempdir()?;
    let tree = dir.path().to_str().unwrap();
    let mut app = WorkspaceApp::new(Screen::Agents, None, dir.path().into(), None, true);
    populate(&mut app);
    let p = &mut app.roster.pult;
    p.stage.link = Some(Hit {
        target: p.stage.target(p.stage.layout.current().unwrap()),
        raw: String::new(),
        slot: 1,
        x: 0,
        y: 0,
        label: "browser:split".into(),
        picked: false,
    });
    p.browser = Preview::for_session(dir.path().into(), tree);
    assert!(p.browser_active());
    session::transaction(dir.path(), tree, |_, s| {
        let id = s.tabs.open("localhost:8080", None, 0).unwrap().unwrap();
        s.tabs.page(id).unwrap().entered = true;
        s.gate.entered = true;
    })?;
    let press = |code| Event::Key(KeyEvent::new(code, KeyModifiers::NONE));
    p.browser_event(&press(KeyCode::Esc));
    assert!(p.browser_active());
    let mut km = vibe_actions::Keymap::new();
    km.bind(
        [vibe_actions::Key::char('x')],
        vibe_actions::ActionAddr::new("vibe.agents", "browser.find").unwrap(),
        Default::default(),
        10,
    );
    p.mapped_browser_event(&press(KeyCode::Char('x')), &km);
    let mut s = session::read(dir.path(), tree)?;
    assert!(!s.gate.entered);
    assert!(s.tabs.page(1).unwrap().find.is_some());
    p.browser_event(&press(KeyCode::Esc));
    assert!(p.browser_active());
    p.browser_event(&press(KeyCode::Esc));
    assert!(!p.browser_active());
    Ok(())
}
