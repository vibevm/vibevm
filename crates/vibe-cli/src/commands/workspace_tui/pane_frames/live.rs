#![deny(unsafe_code)]
use super::*;
use crate::commands::agents::runtime::{request, root};
use agents_host::Host;
use ratatui_crossterm::crossterm::event::{MouseButton::Left, MouseEvent, MouseEventKind as Mouse};
use serde_json::json;
use std::{
    fs,
    path::Path,
    thread,
    time::{Duration, Instant},
};
use vibe_agents::{runtime::local, sets::SetMember as Id};

// Run in a child with private discovery, preferences, executable search and paste storage.
#[test]
#[ignore]
fn w2_live_pty_captures() -> Result<()> {
    let out = PathBuf::from(std::env::var_os("VIBE_LIVE_CAPTURES").expect("capture directory"));
    fs::create_dir_all(&out)?;
    if std::env::var_os("VIBE_PTY_CHILD").is_none() {
        let tmp = tempfile::tempdir()?;
        let home = tmp.path();
        // Exercise the non-shell lifecycle with a real interactive sh, not a network client.
        std::os::unix::fs::symlink("/bin/sh", home.join("codex"))?;
        fs::create_dir(home.join("uploads"))?;
        let status = std::process::Command::new(std::env::current_exe()?)
            .args(["w2_live_pty_captures", "--ignored", "--nocapture"])
            .env_clear()
            .env("VIBE_LIVE_CAPTURES", out.canonicalize()?)
            .env("HOME", home)
            .env("VIBE_PTY_CHILD", home)
            .env("TMPDIR", home.join("uploads"))
            .env("VIBE_AGENTS_STATE_DIR", home.join("state"))
            .env("PATH", format!("{}:/usr/bin:/bin", home.display()))
            .status()?;
        anyhow::ensure!(status.success(), "live client failed");
        return Ok(());
    }
    let home = PathBuf::from(std::env::var_os("VIBE_PTY_CHILD").unwrap());
    assert_eq!(root()?, home.join("state/runtime"));
    assert!(!root()?.exists());
    let cwd = home.join("main");
    fs::create_dir_all(cwd.join("src"))?;
    fs::write(
        cwd.join("src/main.rs"),
        format!("{}    run_checks();\n", "// line\n".repeat(87)),
    )?;
    let dir = root()?;

    let daemon = thread::spawn(move || local::serve(&dir, None));
    until(|| request("service.health", json!({})).is_ok());
    let result = std::panic::catch_unwind(|| scenarios(&cwd, &out));
    let rows = request("pty.roster", json!({}))?;
    let ids: Vec<_> = rows.as_array().unwrap().iter().map(|r| &r["id"]).collect();
    if !ids.is_empty() {
        request("pty.terminate", json!({"ids":ids,"confirmed":true}))?;
    }
    request("service.shutdown", json!({}))?;
    daemon.join().unwrap()?;
    result.unwrap()
}
fn until(mut ready: impl FnMut() -> bool) {
    let start = Instant::now();
    while !ready() {
        assert!(start.elapsed() < Duration::from_secs(8), "PTY timed out");
        thread::sleep(Duration::from_millis(40))
    }
}
struct Client {
    a: WorkspaceApp,
    h: Host,
    out: PathBuf,
}
impl Client {
    fn open(cwd: &Path, out: &Path) -> Result<Self> {
        Self::with_attach(cwd, out, None)
    }
    fn with_attach(cwd: &Path, out: &Path, attach: Option<String>) -> Result<Self> {
        let mut a = WorkspaceApp::new(Screen::Agents, None, cwd.into(), None, true);
        a.roster.pult.stage.attach_id = attach;
        a.lang = UiLang::Ru;
        a.theme = Theme::new(PaletteName::RosePine, Tier::T3);
        let mut h = Host::connect(&mut a, false)?;
        h.refresh(&mut a);
        let mut c = Self {
            a,
            h,
            out: out.into(),
        };
        c.tick();
        Ok(c)
    }
    fn tick(&mut self) -> Buffer {
        self.h.drain(&mut self.a);
        self.h.refresh(&mut self.a);
        let b = frame(&mut self.a, 120, 36);
        self.h.drain(&mut self.a);
        b
    }
    fn save(&mut self, name: &str) -> Result<()> {
        let b = self.tick();
        fs::write(
            self.out.join(format!("live-{name}-ru-T3-120x36.ansi")),
            ansi(&b),
        )?;
        Ok(())
    }
    fn find(&mut self, needle: &str) -> (u16, u16) {
        eprintln!("Waiting for {needle}");
        let mut hit = None;
        until(|| {
            let b = self.tick();
            for (y, row) in b.content.chunks(120).enumerate() {
                let line: String = row.iter().map(|c| c.symbol()).collect();
                if let Some((before, _)) = line.split_once(needle) {
                    hit = Some((before.chars().count() as u16, y as u16));
                    return true;
                }
            }
            false
        });
        hit.unwrap()
    }
    fn key(&mut self, k: KeyCode, m: M) {
        send_key(&mut self.a, k, m);
        self.tick();
    }
    fn write(&mut self, id: &Id, text: &str) {
        self.a
            .roster
            .pult
            .stage
            .write(id, vec![text.as_bytes().to_vec()]);
        self.tick();
    }
    fn create(&mut self, title: &str, slot: u32) -> Result<Id> {
        let row = request(
            "pty.open",
            json!({"provider":"codex","name":title,"cwd":self.a.root,"client":"capture"}),
        )?;
        self.h.refresh(&mut self.a);
        let st = &mut self.a.roster.pult.stage;
        let id = st
            .order
            .iter()
            .find(|i| row["id"] == i.key().id)
            .unwrap()
            .clone();
        st.place(id.clone(), slot, false);
        self.tick();
        Ok(id)
    }
}
fn scenarios(cwd: &Path, out: &Path) -> Result<()> {
    let mut c = Client::open(cwd, out)?;
    let id = c.create("Сборка", 1)?;
    c.key(KeyCode::Enter, M::NONE);
    assert!(c.a.roster.pult.stage.agent);
    c.write(
        &id,
        "stty -echo; printf '\\033[2J\\033[HREADY %s\\n' 42; sleep 30\r",
    );
    let (x, y) = c.find("READY 42");
    for (kind, column) in [
        (Mouse::Down(Left), x),
        (Mouse::Drag(Left), x + 7),
        (Mouse::Up(Left), x + 7),
    ] {
        assert!(c.a.roster.pult.stage.mouse(MouseEvent {
            kind,
            column,
            row: y,
            modifiers: M::NONE
        }));
    }
    c.save("01-agent-mode-select-copy-interrupt-ctrl-bracket-selection")?;
    let km = c.a.user_keymap.effective_keymap();
    let st = &mut c.a.roster.pult.stage;
    assert!(st.key(KeyEvent::new(KeyCode::Char('c'), M::CONTROL), km, None));
    assert_eq!(st.clipboard.take().as_deref(), Some("READY 42"));
    c.key(KeyCode::Char('c'), M::CONTROL);
    c.key(KeyCode::Char(']'), M::CONTROL);
    assert!(!c.a.roster.pult.stage.agent);
    c.write(&id, "printf 'returned\\n'\r");
    c.find("returned");
    c.save("01-agent-mode-select-copy-interrupt-ctrl-bracket")?;
    c.write(&id, "printf 'sleep 30\\n'; sleep 30\r");
    c.find("sleep 30");
    c.key(KeyCode::F(8), M::NONE);
    c.write(&id, "printf 'stopped\\n'\r");
    c.find("stopped");
    c.find("Прервано: Сборка");
    c.save("02-f8-interrupt-status")?;
    c.write(&id, "printf 'src/main.rs:88:5\\n'\r");
    let (column, row) = c.find("src/main.rs:88:5");
    assert!(c.a.roster.pult.stage.mouse(MouseEvent {
        kind: Mouse::Down(Left),
        column: column + 3,
        row,
        modifiers: M::CONTROL
    }));
    c.tick();
    assert!(c.a.file_edit_open());
    c.find("Строка 88, столбец 5");
    c.save("03-ctrl-click-link-and-alt-left-editor")?;
    c.a.edit_event(&Event::Key(KeyEvent::new(KeyCode::Left, M::ALT)), false);
    assert_eq!(c.a.active, Screen::Agents);
    assert_eq!(c.a.roster.pult.stage.layout.current(), Some(&id));
    c.save("03-ctrl-click-link-and-alt-left")?;
    c.key(KeyCode::Enter, M::NONE);
    c.write(&id, "printf 'PNG: %s\\n' ");
    use base64::{Engine, engine::general_purpose::STANDARD};
    let png=STANDARD.decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=")?;
    let st = &mut c.a.roster.pult.stage;
    st.image(&st.target(&id), &png, false)?;
    c.write(&id, "\r");
    let uploads = cwd.parent().unwrap().join("uploads");
    let path = fs::read_dir(&uploads)?
        .flatten()
        .filter(|e| e.path().is_dir())
        .flat_map(|e| fs::read_dir(e.path()).unwrap().flatten())
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|s| s == "png"))
        .unwrap();
    c.find(path.file_name().unwrap().to_str().unwrap());
    c.save("04-screenshot-paste-daemon-owned")?;
    c.h.detach();
    assert_eq!(fs::read(&path)?, png);
    request(
        "pty.terminate",
        json!({"ids":[id.key().id],"confirmed":true}),
    )?;
    until(|| !path.exists());
    drop(c);
    let mut c = Client::open(cwd, out)?;
    let first = c.create("Сборка", 1)?;
    assert!(c.a.roster.pult.stage.layout.preset(Preset::Main(3)));
    let second = c.create("Поиск", 2)?;
    let third = c.create("Тесты", 3)?;
    c.key(KeyCode::Up, M::NONE);
    assert_eq!(c.a.roster.pult.stage.layout.view.focus, 2);
    c.save("05-focus-zoom-resize-custom-shell-up")?;
    c.key(KeyCode::Left, M::ALT);
    assert_eq!(c.a.roster.pult.stage.layout.view.focus, 1);
    c.save("05-focus-zoom-resize-custom-shell-alt-left")?;
    c.key(KeyCode::Char('z'), M::NONE);
    assert!(c.a.roster.pult.stage.layout.zoomed());
    c.save("05-focus-zoom-resize-custom-shell-zoom")?;
    c.key(KeyCode::Char('z'), M::NONE);
    assert!(!c.a.roster.pult.stage.layout.zoomed());
    c.key(KeyCode::Char('['), M::NONE);
    assert_eq!(c.a.roster.pult.stage.layout.view.preset, Preset::Custom);
    c.key(KeyCode::F(2), M::SHIFT);
    let shell = c.a.roster.pult.stage.layout.current().unwrap().clone();
    assert!(c.a.roster.pult.stage.sessions[&shell].shell);
    c.write(&shell, "printf 'shell %s\\n' ready\r");
    c.find("shell ready");
    c.save("05-focus-zoom-resize-custom-shell")?;
    request(
        "pty.terminate",
        json!({"ids":[shell.key().id],"confirmed":true}),
    )?;
    let st = &mut c.a.roster.pult.stage;
    st.layout.focus(1);
    st.layout.preset(Preset::Main(2));
    c.tick();
    for (id, name) in [(&first, "build"), (&second, "search"), (&third, "tests")] {
        c.write(
            id,
            &format!(
                "stty -echo; seq 1 60; printf '\\033[2J\\033[H'; printf '{name} %s\\n' done\r"
            ),
        );
        c.find(&format!("{name} done"));
    }
    let view = c.a.roster.pult.stage.layout.view.clone();
    c.save("06-quit-reopen-three-agents-before")?;
    c.key(KeyCode::F(10), M::NONE);
    c.key(KeyCode::Enter, M::NONE);
    assert!(c.h.quit);
    c.h.detach();
    drop(c);
    let mut c = Client::open(cwd, out)?;
    assert_eq!(c.a.roster.pult.stage.layout.view, view);
    for name in ["build done", "search done", "tests done"] {
        c.find(name);
    }
    for id in [&first, &second, &third] {
        let s = &c.a.roster.pult.stage.sessions[id];
        assert!(
            !s.terminal
                .as_ref()
                .unwrap()
                .lock()
                .unwrap()
                .grid()
                .history
                .is_empty()
        );
    }
    c.save("06-quit-reopen-three-agents")?;
    c.h.detach();
    drop(c);
    request("vibe.pty.bind", json!({"id":first.key().id}))?;
    let mut c = Client::with_attach(cwd, out, Some(first.key().id.clone()))?;
    assert_eq!(c.a.roster.pult.stage.layout.view.preset, Preset::Focus);
    assert_eq!(c.a.roster.pult.stage.layout.current(), Some(&first));
    c.find("build done");
    c.save("07-attach-focus")?;
    c.a.roster.pult.stage.action("pane.menu", None);
    let menu = c.a.roster.pult.stage.dialog.as_mut().unwrap();
    menu.index = menu
        .rows
        .iter()
        .position(|(_, i)| matches!(i, agents_stage::menu::Item::Action("restart")))
        .unwrap();
    c.save("08-restart-menu")?;
    c.key(KeyCode::Enter, M::NONE);
    c.key(KeyCode::Down, M::NONE);
    c.key(KeyCode::Enter, M::NONE);
    let next = c.a.roster.pult.stage.layout.current().unwrap().clone();
    assert_ne!(first, next);
    c.write(&next, "printf 'restarted %s\\n' ready\r");
    c.find("restarted ready");
    c.save("08-restarted-pane")?;
    c.h.detach();
    Ok(())
}
