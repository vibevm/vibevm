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
    let settings = root.path().canonicalize()?.join("settings");
    let layout = tui_store::TuiStoreLayout::from_settings_dir(&settings);
    app.save_ui(&layout);
    let shell_path = layout.shell_file();
    if !shell_path.exists() {
        let probe = layout.write_toml(&shell_path, &toml::value::Table::new());
        anyhow::bail!(
            "save_ui did not create {}: probe={probe:?}",
            shell_path.display()
        );
    }
    assert!(std::fs::read_to_string(&shell_path)?.contains("last_screen = \"branches\""));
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
fn provenance(r: &mut vibe_agents::AgentStatusRecord) {
    use vibe_agents::{Confidence as C, SignalSource as S};
    (r.source, r.confidence) = match r.attention_state {
        State::Unknown => (None, C::Low),
        State::Exited => (Some(S::ProcessExit), C::High),
        _ if r.owner.provider == Some(Tier1Agent::Codex) => (Some(S::Osc7501), C::Medium),
        _ => (Some(S::ManagedHook), C::High),
    };
}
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
        provenance(r);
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
                repo: "vibevm".into(),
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

fn readonly_consent(
    a: &mut WorkspaceApp,
    root: &std::path::Path,
) -> Result<(PathBuf, std::fs::Permissions)> {
    let state = root.join("state");
    std::fs::create_dir_all(&state)?;
    let path = state.join("qwen-settings.json");
    std::fs::write(&path, "{}")?;
    let original = std::fs::metadata(&path)?.permissions();
    let mut perms = original.clone();
    perms.set_readonly(true);
    std::fs::set_permissions(&path, perms)?;
    a.roster.pult.consent = Some(agents_pult::consent_modal::ConsentModal::new(
        vibe_agents::hooks::installer::plan_install(root, &state, &[Tier1Agent::Qwen]),
    ));
    Ok((path, original))
}

#[test]
fn roster_detail_and_hook_results() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    for lang in [UiLang::Ru, UiLang::En] {
        for tier in [Tier::T0, Tier::T3] {
            let mut a = roster(tmp.path(), 7);
            a.lang = lang;
            a.theme = Theme::new(PaletteName::RosePine, tier);
            let render = |a: &mut WorkspaceApp| {
                frame(a, 160, 36)
                    .content
                    .iter()
                    .map(|c| c.symbol())
                    .collect::<String>()
            };
            let rich = tier == Tier::T3;
            let rail = render(&mut a);
            let prompt = lang.tr("permission: cargo test", "разрешение: cargo test");
            assert!(
                rail.contains(prompt)
                    && !rail.contains("local")
                    && !rail.contains("PermissionRequest")
            );
            assert!(rail.contains(&format!(
                "{} {}",
                if rich { "▾" } else { "-" },
                lang.tr("WAITING FOR YOU", "ЖДУТ ВАС")
            )));
            assert!(rail.contains(&format!(
                "{} {}",
                if rich { "▸" } else { "+" },
                lang.tr("FINISHED", "ЗАВЕРШЕНЫ")
            )));
            assert_eq!(rail.chars().step_by(160).filter(|c| *c == '>').count(), 1);
            a.roster.inbox_active = true;
            let inbox = render(&mut a);
            assert!(inbox.contains(prompt) && !inbox.contains("PermissionRequest"));
            a.roster.snapshot.rows.clear();
            assert!(!render(&mut a).contains("local"));
            a.roster.inbox_active = false;
            let (path, original) = readonly_consent(&mut a, tmp.path())?;
            send_key(&mut a, KeyCode::Enter, M::NONE);
            let result = render(&mut a);
            std::fs::set_permissions(&path, original)?;
            let reason = lang.tr("error: no write permission", "ошибка: нет прав на запись");
            assert!(
                result.contains(&format!("qwen  {reason} {}", if rich { "—" } else { "-" })),
                "{result}"
            );
            assert_eq!(result.matches("qwen-settings.json").count(), 1);
            assert!(!result.contains("Qwen Code"));
        }
    }
    Ok(())
}

#[test]
fn wave_one_frames() -> Result<()> {
    let Some(dir) = std::env::var_os("VIBE_W1_CAPTURES").map(PathBuf::from) else {
        return Ok(());
    };
    let stand = dir.join("../../impl/W1/stand-w1-states.json");
    let evidence: Option<serde_json::Value> = if stand.exists() {
        Some(serde_json::from_slice(&std::fs::read(stand)?)?)
    } else {
        None
    };
    let tmp = tempfile::tempdir()?;
    for (locale, lang) in [("ru", UiLang::Ru), ("en", UiLang::En)] {
        for tier in [Tier::T0, Tier::T3] {
            for (w, h) in [(120, 36), (64, 24)] {
                let make = |n| {
                    let mut a = roster(tmp.path(), n);
                    a.lang = lang;
                    a.theme = Theme::new(PaletteName::RosePine, tier);
                    for row in &mut a.roster.snapshot.rows {
                        row.owner.workspace.worktree_id = "vibevm".into();
                    }
                    a
                };
                let save = |name: &str, a: &mut WorkspaceApp| {
                    let text = ansi(&frame(a, w, h))
                        .replace(&tmp.path().display().to_string(), "/tmp/demo");
                    std::fs::write(
                        dir.join(format!("{name}-{locale}-{tier:?}-{w}x{h}.ansi")),
                        text,
                    )
                };
                let mut a = make(7);
                save("pult-rail", &mut a)?;
                let mut many = make(200);
                send_key(&mut many, KeyCode::End, M::NONE);
                save("pult-overflow-200", &mut many)?;
                press(&mut many, '/', M::NONE)?;
                many.roster.pult.query = "repo:vibevm".into();
                save("pult-overflow-200-search", &mut many)?;
                for from in [Screen::Files, Screen::Log, Screen::Settings] {
                    a.active = from;
                    press(&mut a, '`', M::NONE)?;
                    save(&format!("next-waiting-{}", from.digit()), &mut a)?;
                }
                let r = &mut a.roster;
                let set = r
                    .pult
                    .sets
                    .create(lang.tr("Architects", "Архитекторы"))
                    .unwrap();
                for (id, i) in [("pinned", 3), (set.as_str(), 0)] {
                    r.pult
                        .sets
                        .add(id, SetMember::agent(&r.snapshot.rows[i]))
                        .unwrap();
                }
                save("sets-podborki-all", &mut a)?;
                a.roster.pult.view = View::OnlySet(set);
                save("sets-podborki-scoped", &mut a)?;
                press(&mut a, 'ё', M::NONE)?;
                save("next-waiting-scoped", &mut a)?;
                let mut a = make(7);
                search_agents(&mut a);
                save("f1-agents", &mut a)?;
                for row in &mut a.roster.snapshot.rows {
                    row.ended = true;
                    row.resume_retired = Some(true);
                }
                send_key(&mut a, KeyCode::Enter, M::NONE);
                save("f1-agents-closed", &mut a)?;
                let mut a = make(7);
                press(&mut a, '2', M::SHIFT)?;
                save("inbox", &mut a)?;
                press(&mut a, 'u', M::NONE)?;
                save("inbox-read", &mut a)?;
                let mut a = make(7);
                let mut d = agents_pult::new_dialog::NewDialog::default();
                d.provider = Tier1Agent::ALL
                    .iter()
                    .position(|v| *v == Tier1Agent::Hermes)
                    .unwrap();
                d.task = "Review navigation".into();
                d.preflight.insert(
                    Tier1Agent::Hermes,
                    agents_pult::new_dialog::Preflight {
                        ready: true,
                        model_flag: false,
                        detail: "ready".into(),
                    },
                );
                a.roster.pult.new_dialog = Some(d);
                save("new-agent-m6", &mut a)?;
                let mut a = make(7);
                let (path, original) = readonly_consent(&mut a, tmp.path())?;
                save("hook-consent", &mut a)?;
                send_key(&mut a, KeyCode::Enter, M::NONE);
                save("hook-readonly-error", &mut a)?;
                std::fs::set_permissions(&path, original)?;
                let mut a = make(7);
                for r in &mut a.roster.snapshot.rows {
                    let slug = r.owner.provider.unwrap().slug();
                    let sample = evidence
                        .as_ref()
                        .and_then(|v| v["snapshots"].as_array())
                        .and_then(|rows| rows.iter().find(|x| x["provider"] == slug));
                    let state = sample.and_then(|v| v["attention_state"].as_str());
                    r.attention_state = match state {
                        Some("Working") => State::Working,
                        Some("Exited") => State::Exited,
                        Some("Idle") => State::Idle,
                        Some("Failed") => State::Failed,
                        Some("Asking") => State::Asking,
                        _ if slug == "qwen" => State::Asking,
                        _ => State::Unknown,
                    };
                    r.outcome =
                        (r.attention_state == State::Failed).then_some(TurnOutcome::Interruption);
                    r.ask_kind = (slug == "qwen").then_some(vibe_agents::AskKind::Permission);
                    provenance(r);
                    r.lead.details.interactive_prompt = None;
                    if slug == "qwen" {
                        let prompt = sample
                            .and_then(|s| s["prompt"].as_str())
                            .unwrap_or("Allow execution of printf?");
                        r.lead.details.interactive_prompt = Some(
                            if prompt == "Allow execution of printf?" {
                                lang.tr(prompt, "Разрешить выполнение printf?")
                            } else {
                                prompt
                            }
                            .into(),
                        );
                        a.roster.pult.select(SetMember::agent(r));
                    }
                }
                press(&mut a, 'f', M::NONE)?;
                save("tier1-seven-agents", &mut a)?;
            }
        }
    }
    Ok(())
}

#[path = "pane_frames.rs"]
mod pane_frames;

#[path = "w3_frames.rs"]
mod w3_frames;
