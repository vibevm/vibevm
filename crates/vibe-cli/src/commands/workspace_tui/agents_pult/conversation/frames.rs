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

#[test]
fn review_actions_are_consumed() -> anyhow::Result<()> {
    use crate::commands::workspace_tui::agents_stage::{Request, links};
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let run = |args: &[&str]| {
        assert!(
            std::process::Command::new("git")
                .current_dir(root)
                .args([
                    "-c",
                    "user.name=Test",
                    "-c",
                    "user.email=test@example.org",
                    "-c",
                    "commit.gpgsign=false",
                    "-c",
                    "core.hooksPath=/dev/null"
                ])
                .args(args)
                .output()
                .unwrap()
                .status
                .success()
        )
    };
    run(&["init"]);
    std::fs::write(root.join("a.rs"), "old")?;
    run(&["add", "a.rs"]);
    run(&["commit", "-m", "test"]);
    std::fs::write(root.join("a.rs"), "new")?;
    let mut app = WorkspaceApp::new(Screen::Agents, None, root.into(), None, true);
    vis1b_pult_frames::populate(&mut app, false, false);
    let row = &mut app.roster.snapshot.rows[2];
    row.attention_state = AttentionState::Review;
    let id = SetMember::agent(row);
    let p = &mut app.roster.pult;
    p.stage.place(id.clone(), 1, false);
    p.stage.layout.focus(1);
    p.stage.layout.rail = false;
    let session = p.stage.sessions.get_mut(&id).unwrap();
    session.local = true;
    session.root = root.into();
    p.conversations.insert(id.clone(), ViewState::default());
    let press = |app: &mut WorkspaceApp, k| {
        let captures = app.roster.pult.captures();
        app.agent_input(KeyEvent::new(k, M::NONE), captures);
    };
    p.key(
        KeyEvent::new(K::Char('t'), M::NONE),
        &app.roster.snapshot.rows,
    );
    assert_eq!(p.conversations[&id].files[0].path, "a.rs");
    for k in [K::Char('1'), K::Char('3')] {
        press(&mut app, k);
        let v = &app.roster.pult.conversations[&id];
        assert!(v.request.is_none() && !v.interaction.hint(UiLang::En).is_empty());
    }
    press(&mut app, K::Enter);
    assert!(matches!(
        app.roster.pult.stage.requests.pop_back(),
        Some(Request::Navigate(links::Target::Editor { line: 1, .. }))
    ));
    for k in [K::Char('N'), K::Char('x'), K::Enter, K::Char('2')] {
        press(&mut app, k);
    }
    let p = &app.roster.pult;
    assert_eq!(p.conversations[&id].notes.len(), 1);
    let text = &p.stage.message.as_ref().unwrap().draft;
    assert!(
        text.contains("new") && text.contains("a.rs") && text.contains('x'),
        "{text:?}"
    );
    app.roster.pult.stage.message = None;
    std::fs::write(root.join("a.rs"), "new\nsecond")?;
    for key in ['R', 'F'] {
        for k in [K::Char(key), K::Char('y'), K::Enter] {
            press(&mut app, k);
        }
    }
    let p = &mut app.roster.pult;
    let v = p.conversations.get_mut(&id).unwrap();
    assert!(
        v.notes
            .values()
            .any(|n| n.selected_text.as_deref() == Some("new\nsecond"))
    );
    assert!(
        v.notes
            .values()
            .any(|n| n.line_number == 0 && n.selected_text.is_none())
    );
    std::fs::write(root.join("a.rs"), "shift\nnew\nsecond")?;
    v.refresh(&p.stage, &id);
    assert!(v.notes.values().any(|n| n.anchor(false) == "2-3"));
    std::fs::write(root.join("a.rs"), "new")?;
    v.refresh(&p.stage, &id);
    let drift = v.notes.values().find(|n| n.outdated).unwrap();
    assert!(drift.anchor(false).contains("outdated") && drift.anchor(true).contains("устарело"));
    let target = tempfile::tempdir()?;
    let dest = target.path().join("review");
    run(&[
        "worktree",
        "add",
        "-b",
        "review",
        dest.to_str().unwrap(),
        "HEAD",
    ]);
    run(&["commit", "-am", "advance"]);
    let p = &mut app.roster.pult;
    let v = p.conversations.get_mut(&id).unwrap();
    let row = &app.roster.snapshot.rows[2];
    for (ru, file, merged) in [
        (false, "File unavailable", "Merged"),
        (true, "Файл недоступен", "Слияние выполнено"),
    ] {
        p.stage.ru = ru;
        v.request = Some(Action::Open("missing".into()));
        v.consume(&mut p.stage, &id);
        assert_eq!(v.interaction.hint(UiLang::En), file);
        v.request = Some(Action::Compare);
        v.consume(&mut p.stage, &id);
        assert!(v.interact(&p.stage, &id, row, K::Enter, 0));
        if !ru {
            assert_eq!(v.files[0].path, "a.rs");
        }
        v.request = Some(Action::MergeReview);
        v.consume(&mut p.stage, &id);
        assert!(v.interact(&p.stage, &id, row, K::Enter, 0));
        assert_eq!(v.interaction.hint(UiLang::En), merged);
        assert_eq!(std::fs::read_to_string(dest.join("a.rs"))?, "new");
    }
    Ok(())
}
