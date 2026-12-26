#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::theme::{PaletteName, Tier};
use serde_json::json;
use vibe_agents::browser::session;

fn browser(dir: &std::path::Path, theme: &Theme, b: &mut Buffer) -> anyhow::Result<()> {
    let tree = "demo";
    session::transaction_at(dir, &dir.join("policy.json"), tree, |_, s| {
        s.tabs.open("https://docs.example.org", None, 1).unwrap();
        let id = s
            .tabs
            .open("https://demo.example.org/orders", None, 2)
            .unwrap()
            .unwrap();
        let tab = s.tabs.page(id).unwrap();
        tab.inspector = true;
        tab.inspector_on_stage = true;
        let page = s.pages.entry(id).or_default();
        for (role, name) in [
            ("heading", "Заказы"),
            ("link", "Заказ №418"),
            ("button", "Открыть детали"),
        ] {
            page.nodes
                .push(json!({"role":{"value":role},"name":{"value":name}}));
        }
        page.console
            .push(json!({"level":"info","text":"Orders loaded"}));
        page.network
            .push(json!({"method":"GET","status":200,"url":"https://demo.example.org/orders"}));
    })?;
    let mut preview = agents_browser::Preview::for_session(dir.into(), tree);
    preview.draw(b, theme, UiLang::Ru, b.area, false);
    assert!(preview.inspector);
    Ok(())
}

#[test]
fn russian_frames() -> anyhow::Result<()> {
    let output = std::env::var_os("VIS1C_FRAMES_DIR").map(PathBuf::from);
    if let Some(dir) = &output {
        std::fs::create_dir_all(dir)?;
    }
    let area = Rect::new(0, 0, 120, 36);
    for (mode, palette) in [
        ("dark", PaletteName::MisanthropicDark),
        ("light", PaletteName::MisanthropicLight),
    ] {
        for (name, markers) in [
            ("19-tasks", &["Поиск задач", "db::retry", "427", "405"][..]),
            ("21-history", &["docs-fix", "+212 -18", "docs/auth.md"]),
            ("22-automation", &["nightly-review", "02:00", "личное"]),
            ("25-bot-home-chat", &["release-bot", "#421", "Добавь"]),
            (
                "26-review-conversation",
                &[
                    "Беседа",
                    "docs/auth.md",
                    "6,4 с",
                    "Принять",
                    "Отправить",
                    "Сравнить",
                ],
            ),
            (
                "27-browser-window",
                &[
                    "Браузер",
                    "docs.example.org",
                    "demo.example.org/orders",
                    "Заказы",
                    "DevTools · Консоль 1 · Сеть 1",
                ],
            ),
        ] {
            let tmp = tempfile::tempdir()?;
            let mut app = WorkspaceApp::new(Screen::Agents, None, tmp.path().into(), None, true);
            app.lang = UiLang::Ru;
            app.offline = false;
            app.theme = Theme::new(palette, Tier::T3);
            app.roster.fixture = true;
            app.roster.fixture_counts = Some([0, 3, 12, 7, 0, 5]);
            let mut b = Buffer::empty(area);
            b.set_style(area, app.theme.base());
            match name {
                "19-tasks" => {
                    app.roster.tasks = tasks::frames::vis1c(app.lang);
                    app.agent_input(KeyEvent::new(K::Char('3'), M::SHIFT), false);
                    assert!(app.roster.tasks_active);
                }
                "21-history" => {
                    app.roster.history = history::frames::fixture(app.lang);
                    app.agent_input(KeyEvent::new(K::Char('5'), M::SHIFT), false);
                    assert!(app.roster.tab == Tab::History);
                }
                "22-automation" => {
                    app.agent_input(KeyEvent::new(K::Char('6'), M::SHIFT), false);
                    app.roster.automation = automations::frames::vis1c(app.lang);
                    assert!(app.roster.tab == Tab::Automation);
                }
                "25-bot-home-chat" => {
                    agents_pult::bot_chat::frames::seed(&mut app, Tier::T3, true)?
                }
                "26-review-conversation" => {
                    agents_pult::conversation::frames::seed(&mut app, Tier::T3)?
                }
                "27-browser-window" => browser(tmp.path(), &app.theme, &mut b)?,
                _ => unreachable!(),
            }
            if name != "27-browser-window" {
                let h = app.chrome_height_for(area.width);
                app.draw_chrome(Rect::new(0, 0, area.width, h), &mut b);
                app.roster.draw(
                    Rect::new(0, h, area.width, area.height - h),
                    &mut b,
                    &app.theme,
                    app.lang,
                );
            }
            assert_eq!(b.area, area);
            assert_eq!(b.content.len(), 120 * 36);
            let text = b
                .content
                .chunks_exact(120)
                .map(|row| row.iter().map(|c| c.symbol()).collect::<String>())
                .collect::<Vec<_>>()
                .join("\n");
            for marker in markers {
                assert!(text.contains(marker), "{name} missing {marker}:\n{text}");
            }
            for leak in [
                "task_",
                "worktreeId",
                "launch_token",
                "session_id",
                "\u{fffd}",
                "\u{1b}",
                tmp.path().to_str().unwrap(),
            ] {
                assert!(!text.contains(leak), "{name} leaked {leak}");
            }
            if let Some(dir) = &output {
                std::fs::write(
                    dir.join(format!("{name}-ru-{mode}-120x36.ansi")),
                    agents_pult::export_ansi(&b),
                )?;
            }
        }
    }
    Ok(())
}
