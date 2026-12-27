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
    anyhow::ensure!(shell_path.exists(), "missing {}", shell_path.display());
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
    let draw_top = |a: &mut WorkspaceApp| -> String {
        let mut b = Buffer::empty(Rect::new(0, 0, 240, 2));
        a.draw_chrome(b.area, &mut b);
        b.content.iter().map(|c| c.symbol()).collect()
    };
    for lang in [UiLang::En, UiLang::Ru] {
        app.lang = lang;
        for screen in Screen::ORDER {
            let mut f = app.capture_current_return_frame(return_stack::NavReturnReason::ScreenJump);
            f.screen = screen;
            app.push_return_frame(f);
            app.active = screen;
            assert!(!draw_top(&mut app).contains("← ["));
            app.active = if screen == Screen::Agents {
                Screen::Files
            } else {
                Screen::Agents
            };
            let expected = format!("← [{}] {}", screen.digit(), screen.label(lang, false));
            assert!(draw_top(&mut app).contains(&expected));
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
                use Modifier as Mf;
                for (f, n) in [
                    (Mf::BOLD, 1),
                    (Mf::DIM, 2),
                    (Mf::ITALIC, 3),
                    (Mf::UNDERLINED, 4),
                    (Mf::REVERSED, 7),
                ] {
                    if cell.modifier.contains(f) {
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
                    let sep = if tier == Tier::T0 { '|' } else { '│' };
                    assert_eq!(tabs.matches(sep).count(), 4, "{tabs}");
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
                    let badge = if tier == Tier::T0 { "Shift+" } else { "⇧" };
                    if screen == Screen::Agents && w < 72 {
                        assert!(tabs.contains(&format!("{badge}2")));
                    } else if screen == Screen::Agents {
                        let desk = format!("{badge}1 {}", lang.tr("Desk", "Пульт"));
                        assert!(row(2).contains(&desk), "{}", row(2));
                    }
                    for (i, sub) in screen.subtabs().iter().enumerate() {
                        let sub_lbl = format!("{badge}{} {}", i + 1, sub.label(lang, false));
                        assert!(row(2).contains(&sub_lbl), "{}", row(2));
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
        use State::*;
        r.attention_state = [Working, Failed, Review, Asking, Unknown, Idle, Asking]
            .get(i)
            .copied()
            .unwrap_or(Working);
        r.unseen = true;
        r.fresh = true;
        provenance(r);
        r.state_started_ms = 1000 + i as u64 * 100;
        r.received_ms = r.state_started_ms;
        if r.attention_state == Failed {
            r.outcome = Some(TurnOutcome::Interruption)
        }
        if r.attention_state == Asking {
            r.ask_kind = Some(vibe_agents::AskKind::Permission);
            r.lead.details.interactive_prompt = Some("PermissionRequest: cargo test?".into());
        }
        let card = agents_pult::CardInfo {
            repo: "vibevm".into(),
            branch: "feature/search".into(),
            name: r.owner.id.0.clone(),
            ..Default::default()
        };
        roster.pult.info.insert(SetMember::agent(r), card);
        if matches!(r.attention_state, Asking | Review | Failed) {
            let id = EventId(format!("event-{i}"));
            roster.marks.insert(ActivityItem::new(id, r, r.received_ms));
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
    use Screen::*;
    let tmp = tempfile::tempdir()?;
    let mut a = roster(tmp.path(), 7);
    a.theme = Theme::new(PaletteName::RosePine, Tier::T0);
    let top_tabs = |app: &mut WorkspaceApp| {
        let b = frame(app, 120, 36);
        (0..120).map(|x| b[(x, 1)].symbol()).collect::<String>()
    };
    let n = a.roster.badges().waiting_count;
    assert!(n > 0);
    let r_agents = top_tabs(&mut a);
    assert!(r_agents.contains(&format!("[1 Агенты {n}]")) && r_agents.contains("0 Настройки"));
    a.active = Settings;
    let r_prefs = top_tabs(&mut a);
    assert!(r_prefs.contains(&format!("1 Агенты {n}")) && r_prefs.contains("[0 Настройки]"));
    for (screen, key) in [(Files, '`'), (Log, 'ё'), (Settings, '`')] {
        a.active = screen;
        press(&mut a, key, M::NONE)?;
        assert_eq!(a.active, Agents);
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
            let render = |a: &mut WorkspaceApp| -> String {
                frame(a, 160, 36)
                    .content
                    .iter()
                    .map(|c| c.symbol())
                    .collect()
            };
            let rich = tier == Tier::T3;
            let rail = render(&mut a);
            let prompt = lang.tr("permission: cargo test", "разрешение: cargo test");
            assert!(
                rail.contains(prompt)
                    && !rail.contains("local")
                    && !rail.contains("PermissionRequest")
            );
            let wait_hdr = format!(
                "{} {}",
                if rich { "▾" } else { "-" },
                lang.tr("WAITING FOR YOU", "ЖДУТ ВАС")
            );
            let done_hdr = format!(
                "{} {}",
                if rich { "▸" } else { "+" },
                lang.tr("FINISHED", "ЗАВЕРШЕНЫ")
            );
            assert!(rail.contains(&wait_hdr) && rail.contains(&done_hdr));
            assert_eq!(rail.chars().step_by(160).filter(|c| *c == '>').count(), 1);
            a.roster.inbox_active = true;
            let inbox = render(&mut a);
            assert!(inbox.contains(prompt) && !inbox.contains("PermissionRequest"));
            a.roster.snapshot.rows.clear();
            assert!(!render(&mut a).contains("local"));
            a.roster.inbox_active = false;
            let (path, original) = readonly_consent(&mut a, tmp.path())?;
            send_key(&mut a, KeyCode::Tab, M::NONE); // Explicitly approve; Cancel is the default.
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
                let ready = agents_pult::new_dialog::Preflight {
                    ready: true,
                    model_flag: false,
                    detail: "ready".into(),
                };
                d.preflight.insert(Tier1Agent::Hermes, ready);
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
                    use State::*;
                    let slug = r.owner.provider.unwrap().slug();
                    let sample = evidence
                        .as_ref()
                        .and_then(|v| v["snapshots"].as_array())
                        .and_then(|rows| rows.iter().find(|x| x["provider"] == slug));
                    r.attention_state = match sample.and_then(|v| v["attention_state"].as_str()) {
                        Some("Working") => Working,
                        Some("Exited") => Exited,
                        Some("Idle") => Idle,
                        Some("Failed") => Failed,
                        Some("Asking") => Asking,
                        _ if slug == "qwen" => Asking,
                        _ => Unknown,
                    };
                    r.outcome = (r.attention_state == Failed).then_some(TurnOutcome::Interruption);
                    r.ask_kind = (slug == "qwen").then_some(vibe_agents::AskKind::Permission);
                    provenance(r);
                    r.lead.details.interactive_prompt = (slug == "qwen").then(|| {
                        let p = sample
                            .and_then(|s| s["prompt"].as_str())
                            .unwrap_or("Allow execution of printf?");
                        if p == "Allow execution of printf?" {
                            lang.tr(p, "Разрешить выполнение printf?")
                        } else {
                            p
                        }
                        .into()
                    });
                    if slug == "qwen" {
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

#[test]
fn nested_ui_env() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    if std::env::var_os("VIBE_TEST_UI_ENV_CHILD").is_some() {
        let env = vibe_agents::daemon::spawn::PaneContext {
            service: "outer",
            pane: "one",
        }
        .environment();
        assert_eq!(env.get("VIBE_UI_LANG").map(String::as_str), Some("ru"));
        assert_eq!(env.get("VIBE_UI_TIER").map(String::as_str), Some("T0"));
        assert!(!env.contains_key("COLORTERM"));
        let ws = WorkspaceApp::new(Screen::Agents, Some(tree()), tmp.path().into(), None, true);
        assert_eq!((ws.lang, ws.theme.tier()), (UiLang::Ru, Tier::T0));
        let tr = ws.tree.as_ref().unwrap();
        assert_eq!((tr.lang, tr.theme.tier()), (UiLang::Ru, Tier::T0));
        return Ok(());
    }
    let out = std::process::Command::new(std::env::current_exe()?)
        .env("VIBE_TEST_UI_ENV_CHILD", "1")
        .env("VIBE_UI_LANG", "ru")
        .env("VIBE_UI_TIER", "T0")
        .env("COLORTERM", "truecolor")
        .env("HOME", tmp.path())
        .args([
            "--exact",
            "commands::workspace_tui::tests::tab_layout_tests::nested_ui_env",
        ])
        .output()?;
    assert!(out.status.success());
    Ok(())
}
#[path = "pane_frames.rs"]
mod pane_frames;
#[path = "w3_frames.rs"]
mod w3_frames;
