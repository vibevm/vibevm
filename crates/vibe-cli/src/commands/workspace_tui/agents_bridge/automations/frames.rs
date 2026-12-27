#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::theme::PaletteName;
pub(in super::super) fn vis1c(l: UiLang) -> StateView {
    let mut state = fixture(l);
    state.rows[3].name.push_str(l.tr(" · user", " · личное"));
    state
}

fn fixture(l: UiLang) -> StateView {
    let mut rows = vec![];
    for (mark, name, agent, prompt, when, next, last) in [
        (
            "◷",
            "nightly-review",
            "claude",
            l.tr("Daily review", "«Ревью дня»"),
            l.tr("daily 02:00", "каждый день 02:00"),
            l.tr("in 9 h", "через 9 ч"),
            "✓ 02:00",
        ),
        (
            "◢",
            "pr-first-look",
            "codex",
            l.tr("First PR review", "«Первый взгляд на PR»"),
            l.tr("PR opened", "открыт PR"),
            l.tr("on event", "по событию"),
            "✓ 13:50",
        ),
        (
            "×",
            "ci-triage",
            "opencode",
            l.tr("Triage failure", "«Разбери ошибку»"),
            l.tr("CI failed on main", "CI упал в main"),
            l.tr("on event", "по событию"),
            "× 14:29",
        ),
        (
            "◷",
            "deps-scan",
            "codex",
            l.tr("check dependencies", "проверка зависимостей"),
            l.tr("hourly", "каждый час"),
            l.tr("at 16:00", "в 16:00"),
            "✓ 15:00",
        ),
        (
            "◆",
            "docs-lint",
            "claude",
            l.tr("check docs", "проверка документации"),
            l.tr("agent finished", "агент закончил"),
            l.tr("on event", "по событию"),
            l.tr("— none", "— не было"),
        ),
    ] {
        rows.push(Row {
            name: name.into(),
            agent: agent.into(),
            prompt: prompt.into(),
            when: when.into(),
            next: next.into(),
            last: last.into(),
            mark: mark.into(),
            ..Default::default()
        })
    }
    rows[0].details = [
        l.tr(
            "◷ daily at 02:00 · host time",
            "◷ каждый день в 02:00 · по часам хоста",
        ),
        l.tr("Daily review → claude", "промпт «Ревью дня» → claude"),
        l.tr(
            "vibevm · main · new worktree",
            "vibevm · ветка main · новое дерево",
        ),
        l.tr("report to Pocket and Inbox", "отчёт в Карман и во Входящие"),
        l.tr("up to 30 min · up to $1", "не дольше 30 мин · не больше $1"),
    ]
    .map(String::from)
    .to_vec();
    rows[0].runs = [
        (
            l.tr("✓ today 02:00", "✓ сегодня 02:00"),
            l.tr("18 min · $0.44", "18 мин · $0.44"),
        ),
        (
            l.tr("✓ yesterday 02:00", "✓ вчера 02:00"),
            l.tr("21 min · $0.52", "21 мин · $0.52"),
        ),
        (
            l.tr("⊘ Dec 23 02:00", "⊘ 23 дек 02:00"),
            l.tr("skipped: paused", "пропущен: пауза"),
        ),
        (
            l.tr("✓ Dec 22 02:00", "✓ 22 дек 02:00"),
            l.tr("16 min · $0.39", "16 мин · $0.39"),
        ),
    ]
    .map(|(a, b)| (a.into(), b.into()))
    .to_vec();
    rows[0].minutes = vec![13, 17, 14, 21, 17, 13, 14, 18, 26, 13, 16, 21, 17, 14];
    StateView {
        rows,
        total: 11,
        failures: 1,
        upcoming: l
            .tr("next: deps-scan at 16:00", "следующий: deps-scan в 16:00")
            .into(),
        waits: vec![(
            l.tr("when CI #4130 finishes", "когда CI #4130 закончится")
                .into(),
            l.tr("waiting 6m", "ждёт 6 мин").into(),
            l.tr(
                "→ tell auth-retry: CI ready, check result",
                "→ сказать auth-retry: «CI готов, проверь результат»",
            )
            .into(),
        )],
        log: [
            (
                "14:29",
                "× ci-triage",
                l.tr(
                    "agent not started: budget",
                    "агент не запустился: предел автоматики",
                ),
            ),
            (
                "13:50",
                "✓ pr-first-look",
                l.tr("PR #430 · comments posted", "PR #430 · заметки оставлены"),
            ),
            (
                "15:00",
                "✓ deps-scan",
                l.tr("0 vulnerabilities", "0 уязвимостей"),
            ),
            (
                "02:00",
                "✓ nightly-review",
                l.tr("report in Pocket", "отчёт в Карман (д)"),
            ),
        ]
        .map(|(a, b, c)| (a.into(), b.into(), c.into()))
        .to_vec(),
        ..Default::default()
    }
}
#[test]
fn frame_and_input() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    for l in [UiLang::Ru, UiLang::En] {
        for tier in [Tier::T3, Tier::T0] {
            let mut app = WorkspaceApp::new(Screen::Agents, None, dir.path().into(), None, true);
            app.lang = l;
            app.offline = false;
            app.theme = Theme::new(PaletteName::MisanthropicDark, tier);
            app.roster.fixture = true;
            app.agent_input(KeyEvent::new(K::Char('6'), M::SHIFT), false);
            assert!(app.roster.tab == Tab::Automation);
            app.roster.automation = fixture(l);
            let b = export(&mut app, "22-automation", tier)?;
            let text: String = b.content.iter().map(|c| c.symbol()).collect();
            assert!(text.contains("nightly-review") && text.contains("#4130"));
            if l == UiLang::Ru {
                assert!(
                    text.contains(if tier == Tier::T0 {
                        "Т - новое"
                    } else {
                        "Т — новое"
                    }),
                    "{text}"
                );
            }
            app.roster.pult.stage.paused = Some("manual".into());
            app.roster.pult.stage.paused_since = Some("15:42".into());
            app.roster.pult.stage.paused_pending = 17;
            let paused = export(&mut app, "22-automation-paused", tier)?;
            let banner: String = paused.content.iter().map(|c| c.symbol()).collect();
            assert!(banner.contains(l.tr("Automations paused:", "Автоматизации на паузе:")));
            assert!(
                banner.contains("15:42") && banner.contains(l.tr("skipped: 17", "пропущено: 17")),
                "{banner}"
            );
            if tier == Tier::T3 {
                assert!(banner.contains(l.tr("R — resume", "К — возобновить")));
            }
            app.roster.pult.stage.paused = None;
            for code in [K::Down, K::Char(' ')] {
                app.agent_input(KeyEvent::new(code, M::NONE), false);
            }
            assert!(app.roster.automation.rows[1].disabled);
        }
    }
    Ok(())
}
pub(in super::super::super) fn export(
    app: &mut WorkspaceApp,
    id: &str,
    tier: Tier,
) -> anyhow::Result<Buffer> {
    let mut b = Buffer::empty(Rect::new(0, 0, 120, 36));
    let h = app.chrome_height_for(120);
    app.draw_chrome(Rect::new(0, 0, 120, h), &mut b);
    app.roster
        .draw(Rect::new(0, h, 120, 36 - h), &mut b, &app.theme, app.lang);
    if let Some(root) = std::env::var_os("W10_VIS_DIR") {
        let name = format!("{id}-{}-{tier:?}-120x36", app.lang.tr("en", "ru"));
        let root = PathBuf::from(root);
        std::fs::create_dir_all(root.join("live"))?;
        std::fs::create_dir_all(root.join("side-by-side"))?;
        std::fs::write(
            root.join(format!("live/{name}.ansi")),
            agents_pult::export_ansi(&b),
        )?;
        let script = include_str!("../history/capture.py")
            .replace("21-history", id)
            .replace("⎇ⁿ", "⎇ⁿ✦↳✉◷◢⧗⠹⠇⠙⠋");
        anyhow::ensure!(
            std::process::Command::new("python3")
                .args(["-I", "-c", &script])
                .arg(root)
                .arg(name)
                .status()?
                .success()
        );
    }
    Ok(b)
}

#[test]
fn rule_editor_trust_and_global_pause() -> anyhow::Result<()> {
    use crate::commands::workspace_tui::agents_stage::Request;
    let dir = tempfile::tempdir()?;
    let make = || WorkspaceApp::new(Screen::Agents, None, dir.path().into(), None, true);
    let press = |app: &mut WorkspaceApp, code| {
        input(app, KeyEvent::new(code, M::NONE));
    };
    let mut app = make();
    for code in [K::Char('N'), K::Char('a'), K::Enter] {
        press(&mut app, code);
    }
    assert!(app.active == Screen::Files);
    let file = dir.path().join(".vibe/agents/automations/a.md");
    let saved = std::fs::read_to_string(&file)?;
    assert!(saved.lines().any(|line| line.starts_with("trigger =")));
    assert!(!saved.lines().any(|line| line.starts_with("on =")));
    assert!(!file.with_extension("trust").exists());
    let expected = Defaults::load()
        .draft(
            Caller::Owner,
            "a",
            app.lang.tr("Describe the task", "Опишите задачу"),
        )
        .unwrap();
    assert_eq!(
        saved, expected,
        "draft must preserve configured rule defaults"
    );
    assert!(Rule::parse(&saved).is_ok());
    let mut app = make();
    app.lang = UiLang::En;
    app.roster.automation.load(dir.path(), app.lang);
    press(&mut app, K::Enter);
    assert_eq!(app.roster.automation.notice, "1 Trust this text · 3 Skip");
    press(&mut app, K::Esc);
    std::fs::write(&file, "changed")?;
    assert_eq!(
        manual(&mut app.roster.automation.rows[0], UiLang::Ru, dir.path()).unwrap_err(),
        "Текст изменился с последнего доверия"
    );
    press(&mut app, K::F(4));
    assert!(app.active == Screen::Files);
    let mut app = make();
    press(&mut app, K::Char('k'));
    assert!(
        matches!(app.roster.pult.stage.requests.pop_back(),Some(Request::PauseAutomation(reason)) if reason=="manual")
    );
    app.roster.pult.stage.paused = Some("manual".into());
    press(&mut app, K::Char('К'));
    assert!(app.roster.pult.stage.confirm_resume);
    assert!(app.roster.pult.stage.requests.is_empty());
    Ok(())
}
