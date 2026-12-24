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
