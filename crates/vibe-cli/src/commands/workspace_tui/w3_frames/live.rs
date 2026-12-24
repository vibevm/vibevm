#![deny(unsafe_code)]
use super::*;
use vibe_agents::daemon::{Session, spawn::PaneContext, unix::Pty};
#[test]
fn w3_live() -> Result<()> {
    let Some(dir) = std::env::var_os("VIBE_W3_LIVE").map(PathBuf::from) else {
        return Ok(());
    };
    std::fs::create_dir_all(&dir)?;
    let home = tempfile::tempdir()?;
    let mut cmd = std::process::Command::new(std::env::var_os("VIBE_W3_BIN").unwrap());
    cmd.env_clear()
        .envs(
            PaneContext {
                service: "outer",
                pane: "one",
            }
            .environment(),
        )
        .env("HOME", home.path())
        .env("LANG", "C.UTF-8")
        .env("PATH", "/usr/bin:/bin")
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(["tree", "--offline", "--path", "../.."]);
    let mut p = Pty::spawn(cmd, 80, 22, 100)?;
    let start = std::time::Instant::now();
    loop {
        let t = p.terminal.lock().unwrap();
        if t.alternate() && t.grid().clean_copy().len() > 80 {
            break;
        }
        drop(t);
        assert!(start.elapsed().as_secs() < 30 && !p.exited()?);
        std::thread::sleep(std::time::Duration::from_millis(30));
    }
    for (locale, lang) in [("ru", UiLang::Ru), ("en", UiLang::En)] {
        for tier in [Tier::T0, Tier::T3] {
            let mut a = roster(std::path::Path::new("project"), 1);
            a.lang = lang;
            a.theme = Theme::new(PaletteName::RosePine, tier);
            frame(&mut a, 120, 36);
            let st = &mut a.roster.pult.stage;
            let id = st.order[0].clone();
            let s = st.sessions.get_mut(&id).unwrap();
            s.title = "nested".into();
            s.terminal = Some(p.screen());
            s.hosted = true;
            st.place(id, 1, true);
            st.layout.rail = false;
            send_key(&mut a, KeyCode::F(12), M::NONE);
            assert!(a.roster.pult.stage.pass_all);
            std::fs::write(
                dir.join(format!("nested-{locale}-{tier:?}.ansi")),
                ansi(&frame(&mut a, 120, 36)),
            )?;
        }
    }
    p.write(b"q")?;
    while !p.exited()? {
        assert!(start.elapsed().as_secs() < 36);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(p.wait()?.success());
    Ok(())
}

#[test]
fn agents_wiring_live() -> Result<()> {
    use std::{
        fs,
        time::{Duration, Instant},
    };
    use vibe_agents::AttentionState::*;
    let Some(dir) = std::env::var_os("VIBE_WIRING_FRAMES").map(PathBuf::from) else {
        return Ok(());
    };
    let home = PathBuf::from(std::env::var_os("HOME").unwrap());
    assert_eq!(crate::commands::agents::state_dir()?, home.join("state"));
    let mut app = WorkspaceApp::new(Screen::Agents, None, home.join("project"), None, true);
    let launch = |app: &mut WorkspaceApp, modifier| {
        app.open_new_agent(0);
        app.roster.pult.new_dialog.as_mut().unwrap().task = "Review build".into();
        for (code, m) in [
            (KeyCode::Tab, M::NONE),
            (KeyCode::Left, M::NONE),
            (KeyCode::Enter, modifier),
        ] {
            app.agent_input(KeyEvent::new(code, m), true);
        }
    };
    launch(&mut app, M::CONTROL);
    assert!(app.roster.pult.consent.is_some());
    for key in [KeyCode::Enter, KeyCode::Esc] {
        app.agent_input(KeyEvent::new(key, M::NONE), true);
    }
    assert!(!app.roster.pult.stage.agent);
    assert!(app.roster.pult.stage.layout.current().is_some());
    let mut host = agents_host::Host::connect(&mut app, true)?;
    let mut captures = std::collections::BTreeMap::new();
    for (event, expected, ru, en) in [
        ("UserPromptSubmit", Working, "Работает", "Working"),
        ("PermissionRequest", Asking, "Ждёт тебя", "Needs you"),
        ("Stop", Review, "Готово", "Done"),
    ] {
        fs::write(home.join(event), [])?;
        let start = Instant::now();
        loop {
            app.roster.last = None;
            app.roster.refresh();
            assert_eq!(app.roster.snapshot.rows.len(), 1);
            if app.roster.snapshot.rows[0].attention_state == expected {
                break;
            }
            assert!(start.elapsed().as_secs() < 10, "{event}");
            std::thread::sleep(Duration::from_millis(40));
        }
        app.roster.inbox_active = false;
        host.refresh(&mut app);
        for (locale, lang, label) in [("ru", UiLang::Ru, ru), ("en", UiLang::En, en)] {
            for tier in [Tier::T0, Tier::T3] {
                app.lang = lang;
                app.theme = Theme::new(PaletteName::RosePine, tier);
                app.roster.inbox_active = false;
                let mut buf = Buffer::empty(Rect::new(0, 0, 110, 16));
                app.roster.draw(buf.area, &mut buf, &app.theme, lang);
                let text = captures
                    .entry(format!("w3-00-wiring-{locale}-{tier:?}.ansi"))
                    .or_insert_with(String::new);
                text.push_str(&format!("\x1b[0m{event}  |  {label}\n{}", ansi(&buf)));
                if expected == Review {
                    app.roster.inbox_active = true;
                    let mut inbox = Buffer::empty(Rect::new(0, 0, 110, 14));
                    app.roster.draw(inbox.area, &mut inbox, &app.theme, lang);
                    assert!(app.roster.inbox.selected().is_some());
                    text.push_str(&ansi(&inbox));
                }
            }
        }
    }
    for (name, text) in captures {
        fs::write(dir.join(name), text)?;
    }
    app.roster.inbox_active = false;
    launch(&mut app, M::ALT);
    assert!(app.roster.pult.consent.is_none());
    assert!(app.roster.pult.stage.agent);
    assert_eq!(app.roster.snapshot.rows.len(), 2);
    Ok(())
}
