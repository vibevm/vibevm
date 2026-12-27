#![deny(unsafe_code)]
use super::super::super::{Screen, WorkspaceApp, agents_bridge::automations::frames::export};
use super::*;
use crate::commands::tree::tui::theme::PaletteName;
#[test]
fn only_local_switch_overrides_host() {
    crate::commands::workspace_tui::prefs_effects_tests::World::run(|w| {
        w.set("bots.enabled", false);
        let dir = w.0.join(".vibe");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("settings.toml"), "agents.bots_enabled=true").unwrap();
        assert!(settings(&w.0).enabled().is_err());
        std::fs::write(dir.join("settings.toml"), "agents.bots.enabled=true").unwrap();
        assert!(settings(&w.0).enabled().is_err());
        std::fs::write(dir.join("settings.local.toml"), "agents.bots.enabled=true").unwrap();
        assert!(settings(&w.0).enabled().is_ok());
        std::fs::write(dir.join("settings.local.toml"), "agents.bots.enabled=false").unwrap();
        assert!(settings(&w.0).enabled().is_err());
    });
}

#[test]
fn saved_prompt_and_completion_policy() {
    crate::commands::workspace_tui::prefs_effects_tests::World::run(|w| {
        let dir = w.0.join(".vibe/agents/bots");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("demo.md"),
            "+++\nname='demo'\nagent='codex'\n+++\nHelp",
        )
        .unwrap();
        w.set("bots.bot_permissions", "ask");
        w.set("bots.bot_proactive_scan_enabled", false);
        w.set("bots.bot_memory_upkeep_enabled", true);
        w.set("attention.notify.review", true);
        let mut chat = Chat::open(&w.0, &w.0).unwrap();
        assert_eq!(chat.mode, "ask");
        assert_eq!(chat.prompts.len(), 1);
        chat.key(KeyEvent::new(K::F(1), M::NONE));
        assert!(chat.home.thread.draft.starts_with("Review memory"));
        chat.key(KeyEvent::new(K::Enter, M::NONE));
        chat.home.reply("12:00", "done".into());
        chat.key(KeyEvent::new(K::Backspace, M::NONE));
        assert!(chat.completed);
        w.set("attention.notify.review", false);
        w.set("bots.bot_memory_upkeep_enabled", false);
        chat.key(KeyEvent::new(K::F(1), M::NONE));
        assert!(!chat.completed);
        assert!(chat.home.thread.draft.is_empty());
    });
}

// witness: SET-BOTS-ENABLED
#[test]
fn visible_disabled_gate() {
    crate::commands::workspace_tui::prefs_effects_tests::World::run(|w| {
        let dir = w.0.join(".vibe/agents/bots");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("demo.md"),
            "+++\nname='demo'\nagent='claude'\n+++\nHelp",
        )
        .unwrap();
        for lang in [UiLang::En, UiLang::Ru] {
            let mut app = WorkspaceApp::new(Screen::Agents, None, w.0.clone(), None, true);
            app.lang = lang;
            app.roster.fixture = true;
            app.offline = false;
            app.theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
            for enabled in [false, true] {
                w.set("bots.enabled", enabled);
                app.roster.pult.bot = Some(Chat::open(&w.0, &w.0).unwrap());
                let buf = export(&mut app, "bot-gate", Tier::T3).unwrap();
                let text: String = buf.content.iter().map(|c| c.symbol()).collect();
                assert_eq!(
                    text.contains(lang.tr("Bots disabled", "Боты отключены")),
                    !enabled,
                    "{text}"
                );
                assert_eq!(
                    text.contains(lang.tr("send to bot", "отправить боту")),
                    enabled,
                    "{text}"
                );
                let chat = app.roster.pult.bot.as_mut().unwrap();
                assert!(chat.key(KeyEvent::new(K::Char('N'), M::NONE)));
                assert_eq!(chat.pending, enabled);
                chat.pending = false;
                chat.home.thread.draft = "test".into();
                let before = chat.home.thread.messages.len();
                assert!(chat.key(KeyEvent::new(K::Enter, M::NONE)));
                assert_eq!(
                    chat.home.thread.messages.len(),
                    before + usize::from(enabled)
                );
                assert!(!chat.key(KeyEvent::new(K::Esc, M::NONE)));
            }
        }
    });
}
#[test]
fn bot_home_frame() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    for l in [UiLang::Ru, UiLang::En] {
        for tier in [Tier::T3, Tier::T0] {
            let mut app = WorkspaceApp::new(Screen::Agents, None, dir.path().into(), None, true);
            app.lang = l;
            app.offline = false;
            app.theme = Theme::new(PaletteName::MisanthropicDark, tier);
            seed(&mut app, tier, true)?;
            let b = export(&mut app, "25-bot-home-chat", tier)?;
            let text: String = b.content.iter().map(|c| c.symbol()).collect();
            assert!(
                text.contains("release-bot") && text.contains("#421"),
                "{text}"
            );
            for m in [M::SHIFT, M::NONE] {
                app.agent_input(KeyEvent::new(K::Enter, m), true);
            }
            let chat = app.roster.pult.bot.as_ref().unwrap();
            assert!(!chat.home.sleeping);
            assert_eq!(chat.home.thread.messages.len(), 4);
        }
    }
    Ok(())
}

pub(in super::super::super) fn seed(
    app: &mut WorkspaceApp,
    tier: Tier,
    sleeping: bool,
) -> anyhow::Result<()> {
    let l = app.lang;
    super::super::vis1b_pult_frames::populate(app, false, tier == Tier::T0);
    let mut home = Home::default();
    home.thread.draft = l
        .tr(
            "Collect release notes for 0.9 from this week's merged PRs.",
            "Собери заметки к релизу 0.9 из слитых PR за неделю.",
        )
        .into();
    home.send("13:02").unwrap();
    home.reply("13:09",l.tr("Done: 23 PRs, 4 sections. Draft in Pocket. Two PRs lack descriptions —\nasked their authors in side chats.","Готово: 23 PR, 4 раздела. Черновик в Кармане (д). Два PR без описания —\nспросил авторов в побочных чатах.").into());
    home.reply(
        "14:20",
        l.tr(
            "Author of #418 replied: flaky test fix, adding to Fixes.",
            "Автор #418 ответил: это исправление флака, включаю в «Исправления».",
        )
        .into(),
    );
    home.thread.draft = l
        .tr(
            "Add a migration link to the notes and send for review",
            "Добавь в заметки ссылку на миграцию и отправь мне на проверку",
        )
        .into();
    home.sides = [
        l.tr(
            "#418 · author dev-demo              replied · closed by you",
            "#418 · автор dev-demo               ответил · закрыт вами",
        ),
        l.tr(
            "#421 · author m.kim                 waiting for author 40 min",
            "#421 · автор m.kim                  ждёт ответа автора 40 мин",
        ),
    ]
    .map(|s| bots::Thread {
        title: s.into(),
        ..Default::default()
    })
    .to_vec();
    home.receive(
        l.tr(
            "CI: release branch built, artifacts ready                       14:28",
            "CI: релизная ветка собрана, артефакты готовы                         14:28",
        )
        .into(),
    );
    if sleeping {
        home.sleep(Caller::Owner).unwrap();
    }
    app.roster.pult.bot = Some(Chat {
        name: "release-bot".into(),
        agent: "claude".into(),
        home,
        notes: l
            .tr("memory 14 · today $0.62", "память 14 · за сегодня $0.62")
            .into(),
        pocket: vec![
            "retry.rs:88–90   auth-retry".into(),
            l.tr("CI #4121 failed     bench-x", "«CI #4121 упал»     bench-x")
                .into(),
        ],
        ..Default::default()
    });
    Ok(())
}
