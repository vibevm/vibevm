#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::theme::{PaletteName, Tier};
use ratatui_core::style::{Color, Modifier};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyModifiers as M};

fn press(app: &mut WorkspaceApp, c: char, mods: M) -> Result<()> {
    shell::handle(&Event::Key(KeyEvent::new(KeyCode::Char(c), mods)), app).map(drop)
}

#[test]
fn scoped_navigation_and_persisted_branches() -> Result<()> {
    use Screen::*;
    let root = tempfile::tempdir()?;
    let mut app = WorkspaceApp::new(Files, None, root.path().into(), None, true);
    for screen in Screen::ORDER {
        for n in 0..=9 {
            let expected = match (screen, n) {
                (Worktrees | Branches, 1) => Some(Worktrees),
                (Worktrees | Branches, 2) => Some(Branches),
                (Projects | Bookmarks | Contribute, 1) => Some(Projects),
                (Projects | Bookmarks | Contribute, 2) => Some(Bookmarks),
                (Projects | Bookmarks | Contribute, 3) => Some(Contribute),
                _ => None,
            };
            assert_eq!(Screen::from_shift_digit(n, screen), expected);
        }
    }
    press(&mut app, '2', M::SHIFT)?;
    assert_eq!(app.active, Files);
    for expected in [
        Agents, Worktrees, Branches, Worktrees, Projects, Bookmarks, Contribute, Projects,
        Worktrees,
    ] {
        press(&mut app, expected.digit(), M::NONE)?;
        assert_eq!(app.active, expected);
    }
    press(&mut app, '2', M::SHIFT)?;
    assert_eq!(app.active, Branches);
    let layout = tui_store::TuiStoreLayout::from_settings_dir(root.path());
    app.save_ui(&layout);
    assert!(std::fs::read_to_string(layout.shell_file())?.contains("last_screen = \"branches\""));
    let mut restored = WorkspaceApp::new(Worktrees, None, root.path().into(), None, true);
    restored.restore_ui(&layout);
    assert_eq!(restored.last_screen, Some(Branches));
    assert_eq!(restored.active, Branches);
    assert_eq!(restored.active.digit(), Worktrees.digit());
    assert_eq!(restored.active.key_badge(&restored.layout_map), "⇧2");
    Ok(())
}

#[test]
fn return_labels_follow_every_screen() {
    let mut app = app(Some(tree()), UiLang::En);
    app.tree.as_mut().unwrap().theme = Theme::new(PaletteName::RosePine, Tier::T3);
    for lang in [UiLang::En, UiLang::Ru] {
        app.lang = lang;
        for screen in Screen::ORDER {
            let mut frame =
                app.capture_current_return_frame(return_stack::NavReturnReason::ScreenJump);
            frame.screen = screen;
            app.push_return_frame(frame);
            let area = Rect::new(0, 0, 240, 2);
            let mut buf = Buffer::empty(area);
            app.draw_chrome(area, &mut buf);
            let text: String = buf.content.iter().map(|c| c.symbol()).collect();
            assert!(
                text.contains(&format!(
                    "← [{}] {}",
                    screen.digit(),
                    screen.label(lang, false)
                )),
                "{text}"
            );
        }
    }
}

fn ansi(buf: &Buffer) -> String {
    use std::fmt::Write;
    let mut text = String::new();
    for row in buf.content.chunks_exact(usize::from(buf.area.width)) {
        let mut previous = None;
        for cell in row {
            let style = (cell.fg, cell.bg, cell.modifier);
            if previous != Some(style) {
                text.push_str("\x1b[0m");
                for (prefix, color) in [(38, cell.fg), (48, cell.bg)] {
                    if let Color::Rgb(r, g, b) = color {
                        write!(text, "\x1b[{prefix};2;{r};{g};{b}m").unwrap();
                    }
                }
                for (flag, n) in [
                    (Modifier::BOLD, 1),
                    (Modifier::DIM, 2),
                    (Modifier::ITALIC, 3),
                    (Modifier::UNDERLINED, 4),
                    (Modifier::REVERSED, 7),
                ] {
                    if cell.modifier.contains(flag) {
                        write!(text, "\x1b[{n}m").unwrap();
                    }
                }
                previous = Some(style);
            }
            text.push_str(cell.symbol());
        }
        text.push_str("\x1b[0m\n");
    }
    text
}

#[test]
fn five_block_frames() -> Result<()> {
    let output = std::env::var_os("VIBE_TAB_CAPTURES").map(PathBuf::from);
    let root = tempfile::tempdir()?;
    for (locale, lang) in [("en", UiLang::En), ("ru", UiLang::Ru)] {
        for tier in [Tier::T0, Tier::T3] {
            let mut app =
                WorkspaceApp::new(Screen::Files, Some(tree()), root.path().into(), None, true);
            app.lang = lang;
            app.theme = Theme::new(PaletteName::RosePine, tier);
            app.tree.as_mut().unwrap().theme = Theme::new(PaletteName::RosePine, tier);
            for screen in Screen::ORDER {
                assert!(app.navigate(screen, NavIntent::Plain));
                for (w, h) in [(120, 36), (64, 24)] {
                    let area = Rect::new(0, 0, w, h);
                    let mut buf = Buffer::empty(area);
                    shell::draw(area, &mut buf, &mut app);
                    let row = |y| (0..w).map(|x| buf[(x, y)].symbol()).collect::<String>();
                    let tabs = row(1);
                    assert_eq!(
                        tabs.matches(if tier == Tier::T0 { '|' } else { '│' })
                            .count(),
                        4,
                        "{tabs}"
                    );
                    if w == 120 {
                        for target in Screen::ORDER {
                            if target.subtabs().first().is_some_and(|&s| s != target) {
                                continue;
                            }
                            let label =
                                target.label(lang, matches!(target, Screen::Tree | Screen::Repos));
                            assert!(
                                tabs.contains(&format!("{} {label}", target.digit())),
                                "{tabs}"
                            );
                        }
                    }
                    for (i, sub) in screen.subtabs().iter().enumerate() {
                        let badge = if tier == Tier::T0 { "Shift+" } else { "⇧" };
                        assert!(
                            row(2).contains(&format!(
                                "{badge}{} {}",
                                i + 1,
                                sub.label(lang, false)
                            )),
                            "{}",
                            row(2)
                        );
                    }
                    if let Some(dir) = &output {
                        let file = format!("{screen:?}-{locale}-{tier:?}-{w}x{h}.ansi");
                        std::fs::write(dir.join(file), ansi(&buf))?;
                    }
                }
            }
        }
    }
    Ok(())
}

use vibe_agents::{
    AgentId, AttentionState as State, PaneOwner, StatusEngine, Tier1Agent, TurnOutcome,
    WorkspaceRef,
    attention::{ActivityItem, EventId},
    sets::{SetMember, View},
};
fn roster(root: &std::path::Path, n: usize) -> WorkspaceApp {
    let mut app = WorkspaceApp::new(Screen::Agents, None, root.into(), None, true);
    app.lang = UiLang::Ru;
    let roster = &mut app.roster;
    roster.fixture = true;
    roster.pult.now_ms = 90000;
    let mut engine = StatusEngine::default();
    for i in 0..n {
        let provider = Tier1Agent::ALL[i % 7];
        let id: AgentId = if n == 7 {
            provider.slug().into()
        } else {
            format!("project-{i:03}").into()
        };
        engine.register(
            PaneOwner {
                id,
                workspace: WorkspaceRef {
                    host: "local".into(),
                    worktree_id: root.display().to_string(),
                },
                provider: Some(provider),
                pid: None,
                session_id: None,
                launch_token: "fixture".into(),
                local: true,
                structured: true,
            },
            100 + i as u64,
        );
    }
    roster.snapshot = engine.snapshot();
    for (i, r) in roster.snapshot.rows.iter_mut().enumerate() {
        r.attention_state = [
            State::Working,
            State::Failed,
            State::Review,
            State::Asking,
            State::Unknown,
            State::Idle,
            State::Asking,
        ]
        .get(i)
        .copied()
        .unwrap_or(State::Working);
        r.unseen = true;
        r.fresh = true;
        r.state_started_ms = 1000 + i as u64 * 100;
        r.received_ms = r.state_started_ms;
        if r.attention_state == State::Failed {
            r.outcome = Some(TurnOutcome::Interruption)
        }
        if r.attention_state == State::Asking {
            r.ask_kind = Some(vibe_agents::AskKind::Permission);
            r.lead.details.interactive_prompt = Some("PermissionRequest: cargo test?".into());
        }
        roster.pult.info.insert(
            SetMember::agent(r),
            agents_pult::CardInfo {
                repo: "engine".into(),
                branch: "feature/search".into(),
                name: r.owner.id.0.clone(),
                ..Default::default()
            },
        );
        if matches!(
            r.attention_state,
            State::Asking | State::Review | State::Failed
        ) {
            roster.marks.insert(ActivityItem::new(
                EventId(format!("event-{i}")),
                r,
                r.received_ms,
            ));
        }
    }
    app
}
fn frame(app: &mut WorkspaceApp, w: u16, h: u16) -> Buffer {
    let area = Rect::new(0, 0, w, h);
    let mut b = Buffer::empty(area);
    shell::draw(area, &mut b, app);
    b
}
fn send_key(app: &mut WorkspaceApp, k: KeyCode, m: M) {
    let _ = shell::handle(&Event::Key(KeyEvent::new(k, m)), app).unwrap();
}
fn search_agents(app: &mut WorkspaceApp) {
    send_key(app, KeyCode::F(1), M::NONE);
    let s = &mut app.omni.search;
    assert!(s.is_open());
    let tab = s
        .tabs
        .iter()
        .position(|v| *v == Some(search_everywhere::Category::Agents))
        .unwrap();
    s.mouse_tab(tab);
    assert!(!s.matches.is_empty());
}
#[test]
fn roster_navigation_and_localized_chrome() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut a = roster(tmp.path(), 7);
    a.theme = Theme::new(PaletteName::RosePine, Tier::T0);
    for (screen, key) in [
        (Screen::Files, '`'),
        (Screen::Log, 'ё'),
        (Screen::Settings, '`'),
    ] {
        a.active = screen;
        press(&mut a, key, M::NONE)?;
        assert_eq!(a.active, Screen::Agents);
        assert_eq!(
            a.roster.pult.selected(),
            Some(&SetMember::agent(&a.roster.snapshot.rows[3]))
        );
    }
    press(&mut a, '1', M::NONE)?;
    assert!(a.roster.inbox_active);
    press(&mut a, '1', M::NONE)?;
    assert!(!a.roster.inbox_active);
    for (key, title) in [('2', "Входящие"), ('1', "ЖДУТ ВАС")] {
        press(&mut a, key, M::SHIFT)?;
        assert_eq!(a.roster.inbox_active, key == '2');
        let b = frame(&mut a, 120, 36);
        let text = ansi(&b);
        assert!(text.contains(title), "{text}");
        assert!(
            text.chars()
                .all(|c| c.is_ascii() || matches!(c, 'А'..='я' | 'ё' | 'Ё')),
            "{text}"
        );
    }
    a.roster.pult.view = View::OnlySet("pinned".into());
    a.active = Screen::Files;
    press(&mut a, 'ё', M::NONE)?;
    assert_eq!(a.active, Screen::Files);
    assert!(ansi(&frame(&mut a, 120, 36)).contains("вне подборки"));
    Ok(())
}
#[test]
fn roster_identity_activation() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    for mode in [M::NONE, M::ALT, M::SHIFT] {
        let mut a = roster(tmp.path(), 7);
        a.active = Screen::Files;
        search_agents(&mut a);
        if mode == M::SHIFT {
            for r in &mut a.roster.snapshot.rows {
                r.ended = true;
                r.resume_retired = Some(true);
            }
            send_key(&mut a, KeyCode::Enter, M::NONE);
            assert!(a.omni.search.is_open());
            assert!(ansi(&frame(&mut a, 120, 36)).contains("Агент уже закрыт"));
        } else {
            send_key(&mut a, KeyCode::Enter, mode);
            assert_eq!(a.active, Screen::Agents);
            assert_eq!(
                matches!(a.foreground, Some(ForegroundRequest::Agent(_))),
                mode == M::ALT
            );
        }
    }
    Ok(())
}
