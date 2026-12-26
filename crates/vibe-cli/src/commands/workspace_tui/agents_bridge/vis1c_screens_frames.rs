#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::theme::{PaletteName, Tier};
use serde_json::json;
use vibe_agents::browser::session;

fn browser(dir: &std::path::Path, app: &mut WorkspaceApp) -> anyhow::Result<()> {
    agents_pult::seed_browser(app);
    let tree = "wt3";
    let url = "http://localhost:5173/cart";
    session::transaction_at(dir, &dir.join("settings.toml"), tree, |_, s| {
        let docs = s
            .tabs
            .open("https://developer.mozilla.org", None, 1)
            .unwrap()
            .unwrap();
        s.pages
            .entry(docs)
            .or_default()
            .nodes
            .push(json!({"role":{"value":"RootWebArea"},"name":{"value":"flex-wrap"}}));
        let id = s.tabs.open(url, None, 2).unwrap().unwrap();
        let tab = s.tabs.page(id).unwrap();
        tab.inspector = true;
        tab.inspector_on_stage = true;
        s.gate.driver = Some("ui-polish".into());
        let page = s.pages.entry(id).or_default();
        for (role, name, trailing) in [
            ("RootWebArea", "Корзина", ""),
            ("heading", "Корзина", "3 товара"),
            ("link", "Кружка «vibe»", "590 ₽"),
            ("link", "Стикеры, набор", "250 ₽"),
            ("link", "Футболка, L", "1 490 ₽"),
            ("heading", "Итого", "2 330 ₽"),
            ("button", "Оформить заказ", ""),
        ] {
            let mut node = json!({"role":{"value":role},"name":{"value":name}});
            if !trailing.is_empty() {
                node["trailing"] = json!(trailing);
            }
            if role == "link" {
                node["thumbnail"] = json!(true);
            }
            if role == "button" {
                node["selector"] = json!("button.checkout");
                node["overlapPx"] = json!(6);
            }
            page.nodes.push(node);
            if role == "link" {
                page.nodes.push(
                    json!({"role":{"value":"StaticText"},"name":{"value":"- 1 +"},"caption":true}),
                );
            }
        }
        for error in [
            "GET /api/promo 404",
            "TypeError: price is undefined (cart.ts:88)",
        ] {
            page.console.push(json!({"level":"error","text":error}));
        }
        page.network
            .push(json!({"method":"GET","status":200,"url":url}));
        page.network
            .push(json!({"method":"GET","status":404,"url":"http://localhost:5173/api/promo"}));
    })?;
    let p = &mut app.roster.pult;
    p.browser = agents_browser::Preview::for_session(dir.into(), tree);
    p.stage.link = Some(agents_stage::hint_mode::Hit {
        target: p.stage.target(p.stage.layout.current().unwrap()),
        raw: url.into(),
        slot: 1,
        x: 0,
        y: 0,
        label: "browser:tab".into(),
        picked: false,
    });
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
            (
                "19-tasks",
                &[
                    "Поиск задач",
                    "db::retry",
                    "427",
                    "405",
                    "нет связи",
                    "Разбери ошибку",
                    "новое · wt5",
                    "claude",
                    "Задачи: ↑↓",
                ][..],
            ),
            ("21-history", &["docs-fix", "+212 -18", "docs/auth.md"]),
            (
                "22-automation",
                &[
                    "nightly-review",
                    "02:00",
                    "личное каждый час",
                    "▶ Автоматика работает",
                ],
            ),
            (
                "25-bot-home-chat",
                &[
                    "release-bot",
                    "#421",
                    "Добавь",
                    "спит · проснётся на письмо",
                ],
            ),
            (
                "26-review-conversation",
                &[
                    "Беседа",
                    "docs/auth.md",
                    "6,4 с",
                    "Принять",
                    "Отправить",
                    "Сравнить",
                    "беседа/изменения",
                ],
            ),
            (
                "27-browser-window",
                &[
                    "Браузер",
                    "Состав",
                    "Запуск",
                    "профиль wt3",
                    "управляет ui-polish",
                    "DevTools ●",
                    "flex-wrap",
                    "Ctrl+L адрес",
                    "localhost:5173/cart",
                    "Корзина",
                    "▒▒░░▒▒   Кружка «vibe»",
                    "░░▒▒░░   - 1 +",
                    "▒▒░░▒▒   Стикеры, набор",
                    "▒▒░░▒▒   Футболка, L",
                    "┌┄┄┄",
                    "└┄┄┄",
                    "button.checkout  «Оформить заказ» · 24×1 · перекрыт на 6 px",
                    "Ц — цитировать ui-polish",
                    "Консоль 2 ошибки",
                    "Сеть 2",
                    "Загрузки 0",
                    "TypeError",
                    "щелчок",
                    "ui-polish управляет",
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
                "27-browser-window" => browser(tmp.path(), &mut app)?,
                _ => unreachable!(),
            }
            {
                let h = app.chrome_height_for(area.width);
                app.draw_chrome(Rect::new(0, 0, area.width, h), &mut b);
                if name == "27-browser-window" {
                    use ratatui_crossterm::crossterm::event::{
                        Event, MouseButton, MouseEvent, MouseEventKind,
                    };
                    app.roster.draw(
                        Rect::new(0, h, area.width, area.height - h),
                        &mut b,
                        &app.theme,
                        app.lang,
                    );
                    let i = b
                        .content
                        .chunks_exact(120)
                        .enumerate()
                        .find_map(|(y, row)| {
                            let line = row.iter().map(|c| c.symbol()).collect::<String>();
                            line.find("Оформить заказ")
                                .map(|x| (line[..x].chars().count() as u16, y as u16))
                        })
                        .expect("live checkout button");
                    assert!(
                        app.stage_event(&Event::Mouse(MouseEvent {
                            kind: MouseEventKind::Down(MouseButton::Left),
                            column: i.0,
                            row: i.1,
                            modifiers: M::NONE
                        }))
                        .is_some()
                    );
                }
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
            if name == "25-bot-home-chat" {
                for title in ["БОТЫ", "ЖДУТ ВАС", "ГОТОВ К ПРОВЕРКЕ", "РАБОТАЮТ"]
                {
                    let y = text.lines().position(|line| line.contains(title)).unwrap() as u16;
                    assert_ne!(
                        b[(1, y)].bg,
                        b[(30, y)].bg,
                        "{title} badge must contrast with its band"
                    );
                }
            }
            for marker in markers.iter().chain(
                [
                    "⇧2 Входящие 3",
                    "⇧3 Задачи 12",
                    "⇧4 Карман 7",
                    "⇧6 Автоматика 5",
                ]
                .iter(),
            ) {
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
