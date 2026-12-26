#![deny(unsafe_code)]
use super::super::super::{Screen, WorkspaceApp};
use super::*;
use crate::commands::tree::tui::theme::PaletteName;
#[test]
fn review_conversation() -> anyhow::Result<()> {
    let tmp = tempfile::tempdir()?;
    for l in [UiLang::En, UiLang::Ru] {
        for tier in [Tier::T3, Tier::T0] {
            let mut app =
                WorkspaceApp::new(Screen::Agents, None, tmp.path().to_owned(), None, true);
            app.lang = l;
            app.theme = Theme::new(PaletteName::MisanthropicDark, tier);
            vis1b_pult_frames::populate(&mut app, false, tier == Tier::T0);
            let rows = &app.roster.snapshot.rows;
            let id = SetMember::agent(&rows[2]);
            let p = &mut app.roster.pult;
            p.stage.place(id.clone(), 1, false);
            p.stage.layout.focus(1);
            p.stage.layout.rail = false;
            let info = p.info.get_mut(&id).unwrap();
            info.branch = "docs/retry".into();
            info.extra = l.tr("3 files · $0.41", "3 файла · $0.41").into();
            let body = l.tr(
                "‘6.4 s’ — clarify that this is\n  the upper bound for one pause",
                "«6,4 с» — укажи, что это\n  верхняя граница одной паузы",
            );
            let notes = review::comments::parse(
                "wt5",
                &serde_json::to_vec(
                    &serde_json::json!([{"id":"a","worktreeId":"wt5","filePath":"docs/auth.md","lineNumber":41,"body":body,"createdAt":10,"side":"modified"}]),
                )?,
            )?;
            p.conversations.insert(id, ViewState {
turns:31,steps:["Read docs/auth.md","Edit docs/auth.md · +96 -8","Bash: mdbook build","Edit examples/retry.toml · +24"].map(String::from).into(),
summary:l.tr("Documented retries: 100 ms × 2ⁿ,\nup to 6.4 s, 7 attempts. Example\nconfig — examples/retry.toml.\nLinks verified, PR #430 open.","Описал политику повторов: 100 мс × 2ⁿ,\nне больше 6,4 с, 7 попыток. Пример\nнастройки — examples/retry.toml.\nСсылки проверены, PR #430 открыт.").into(),
children:vec![l.tr("links","ссылки").into(),
l.tr("spelling","орфография").into()],
files:vec![Change{path:"docs/auth.md".into(),
stats:"+96 -8".into(),line:41,annotation:l.tr("‘6.4 s’ — clarify","«6,4 с» — уточнить").into(),
diff:[
l.tr("@@ 38,6 +38,12 @@ ## Retries","@@ 38,6 +38,12 @@ ## Повторы"),
l.tr(" Client retries on 5xx."," Клиент повторяет запрос при 5xx."),
l.tr("+Delay doubles: 100, 200, 400 ms…","+Пауза растёт вдвое: 100, 200, 400 мс…"),
l.tr("+up to 6.4 s.","+и не превышает 6,4 с."),
l.tr("+At most 7 attempts.","+Попыток — не больше 7."),
l.tr("-Retry indefinitely.","-Повторы бесконечны.")].map(String::from).into()},Change{path:"examples/retry.toml".into(),
stats:"+24".into(),..Default::default()},Change{path:"SUMMARY.md".into(),
stats:"+2".into(),..Default::default()}],
notes,
tests:l.tr("✓ mdbook build · ✓ 0 broken links","✓ mdbook build · ✓ ссылки 0 битых").into(),
status:l.tr("#430 · CI green · 0 comments","#430 · CI зелёный · 0 замечаний").into(),
stats:"+212 -18".into(),..Default::default()});
            assert_eq!(
                p.key(KeyEvent::new(K::Char('t'), M::NONE), rows),
                PultAction::None
            );
            let top = app.chrome_height_for(120);
            let mut b = Buffer::empty(Rect::new(0, 0, 120, 36));
            vis1b_pult_frames::backdrop(&mut app, &mut b, false);
            app.draw_chrome(Rect::new(0, 0, 120, top), &mut b);
            let text: String = b.content.iter().map(|c| c.symbol()).collect();
            assert!(
                text.contains("docs/auth.md") && text.contains("#430"),
                "{text}"
            );
            if let Some(dir) = std::env::var_os("REVIEW_FRAMES_DIR").map(std::path::PathBuf::from) {
                std::fs::create_dir_all(&dir)?;
                std::fs::write(
                    dir.join(format!(
                        "26-review-conversation-{}-{tier:?}-120x36.ansi",
                        l.tr("en", "ru")
                    )),
                    vis1a_frames::ansi(&b),
                )?
            }
        }
    }
    Ok(())
}
