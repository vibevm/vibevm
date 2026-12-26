#![deny(unsafe_code)]
use super::super::super::{Screen, WorkspaceApp, agents_bridge::automations::frames::export};
use super::*;
use crate::commands::tree::tui::theme::PaletteName;
#[test]
fn bot_home_frame() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    for l in [UiLang::Ru, UiLang::En] {
        for tier in [Tier::T3, Tier::T0] {
            let mut app = WorkspaceApp::new(Screen::Agents, None, dir.path().into(), None, true);
            app.lang = l;
            app.offline = false;
            app.theme = Theme::new(PaletteName::MisanthropicDark, tier);
            super::super::vis1b_pult_frames::populate(&mut app, false, tier == Tier::T0);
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
                    "#418 · author olegchir              replied · closed by you",
                    "#418 · автор olegchir               ответил · закрыт вами",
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
            home.sleep(Caller::Owner).unwrap();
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
