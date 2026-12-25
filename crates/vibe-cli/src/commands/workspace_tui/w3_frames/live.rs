#![deny(unsafe_code)]
use super::*;
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
use vibe_agents::{
    AttentionState::*,
    daemon::{Session, spawn::PaneContext, unix::Pty},
    delivery::{DeliveryEngine, Frame, Port, Receipt, Refusal, Request as DelivReq},
};

struct DaemonGuard(Child);
impl Drop for DaemonGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn resolve_vibe_bin() -> Result<PathBuf> {
    if let Some(p) = std::env::var_os("VIBE_W3_BIN").map(PathBuf::from)
        && p.is_file()
    {
        return Ok(p);
    }
    if let Some(t) = std::env::var_os("CARGO_TARGET_DIR").map(PathBuf::from) {
        let candidate = t.join("debug/vibe");
        if candidate.is_file() {
            return Ok(candidate);
        }
    }
    let current = std::env::current_exe()?;
    for parent in current.ancestors().skip(1).take(3) {
        let candidate = parent.join("vibe");
        if candidate.is_file() {
            return Ok(candidate);
        }
    }
    for parent in Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().take(4) {
        for sub in ["target/debug/vibe", "target/release/vibe"] {
            let candidate = parent.join(sub);
            if candidate.is_file() {
                return Ok(candidate);
            }
        }
    }
    anyhow::bail!("could not locate vibe binary via VIBE_W3_BIN or target directory")
}
fn deliv_req(id: &str, text: String, submit: bool) -> DelivReq {
    let mode = if submit {
        vibe_agents::delivery::DeliveryMode::SubmitNow
    } else {
        vibe_agents::delivery::DeliveryMode::Insert
    };
    DelivReq {
        id: id.into(),
        text,
        mode,
        human: true,
    }
}
fn draft_line(screen: &str) -> Option<String> {
    screen
        .lines()
        .rev()
        .find_map(|l| Some(l.trim_start().strip_prefix("> ")?.trim_end().into()))
}
fn name_card(a: &mut WorkspaceApp, idx: usize, name: &str, state: State) -> SetMember {
    let r = &mut a.roster.snapshot.rows[idx];
    r.attention_state = state;
    r.owner.id = format!("pane-{idx}").into();
    r.lead.details = Default::default();
    let m = SetMember::agent(r);
    let (repo, branch) = ("project".into(), "feature/search".into());
    let info = agents_pult::CardInfo {
        name: name.into(),
        repo,
        branch,
        ..Default::default()
    };
    a.roster.pult.info.insert(m.clone(), info);
    m
}

struct LivePtyPort<'a> {
    pty: &'a mut Pty,
    started: Instant,
    writes: Vec<Vec<u8>>,
}
impl<'a> LivePtyPort<'a> {
    fn new(pty: &'a mut Pty) -> Self {
        Self {
            pty,
            started: Instant::now(),
            writes: Vec::new(),
        }
    }
    fn enter_bytes(&self) -> usize {
        self.writes.iter().filter(|w| w.as_slice() == b"\r").count()
    }
}
impl Port for LivePtyPort<'_> {
    fn now(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }
    fn wait(&mut self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }
    fn input(&mut self) -> Vec<Vec<u8>> {
        Vec::new()
    }
    fn structured(&mut self, _: &DelivReq) -> Result<bool, Refusal> {
        Ok(false)
    }
    fn save(&mut self, _: &Receipt) -> Result<(), Refusal> {
        Ok(())
    }
    fn frame(&mut self) -> Result<Frame, Refusal> {
        if self.pty.exited().map_err(|_| Refusal::NoProcess)? {
            return Err(Refusal::NoProcess);
        }
        let seq = self.pty.output_seq();
        let screen_arc = self.pty.screen();
        let screen = screen_arc
            .lock()
            .map_err(|_| Refusal::NoProcess)?
            .grid()
            .clean_copy();
        let draft = draft_line(&screen);
        Ok(Frame {
            state: State::Idle,
            incarnation: 1,
            generation: 1,
            working_sequence: 0,
            grid_sequence: seq,
            screen,
            draft,
            quiet_ack: false,
            unseen_approval: false,
        })
    }
    fn write(&mut self, mut bytes: &[u8]) -> Result<(), Refusal> {
        self.writes.push(bytes.to_vec());
        while !bytes.is_empty() {
            let n = self.pty.write(bytes).map_err(|_| Refusal::NotWritable)?;
            if n == 0 {
                return Err(Refusal::NotWritable);
            }
            bytes = &bytes[n..];
        }
        Ok(())
    }
}
fn capture_nested_one(
    dir: &Path,
    bin: &Path,
    locale: &str,
    lang: UiLang,
    tier: Tier,
) -> Result<()> {
    let home = tempfile::tempdir()?;
    let settings_dir = home.path().join(".vibe");
    fs::create_dir_all(&settings_dir)?;
    let tier_num = if tier == Tier::T0 { 0 } else { 3 };
    let cfg = format!("[vibe.ui]\nlanguage = \"{locale}\"\n\n[vibe.tree]\ntier = {tier_num}\n");
    fs::write(settings_dir.join("settings.toml"), cfg)?;
    let mut cmd = Command::new(bin);
    let ctx = PaneContext {
        service: "outer",
        pane: "one",
    }
    .environment();
    cmd.env_clear()
        .envs(ctx)
        .env("HOME", home.path())
        .env("VIBE_SETTINGS", &settings_dir)
        .env("LANG", "C.UTF-8")
        .env("PATH", "/usr/bin:/bin")
        .env("VIBE_UI_LANG", locale)
        .env("VIBE_UI_TIER", if tier == Tier::T0 { "T0" } else { "T3" })
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(["tree", "--offline", "--path", "../.."]);
    if tier == Tier::T0 {
        cmd.env("NO_COLOR", "1")
            .env("TERM", "dumb")
            .env_remove("COLORTERM");
    }
    let mut p = Pty::spawn(cmd, 80, 22, 100)?;
    let start = Instant::now();
    loop {
        let t = p.terminal.lock().unwrap();
        if t.alternate() && t.grid().clean_copy().len() > 80 {
            break;
        }
        drop(t);
        assert!(start.elapsed().as_secs() < 30 && !p.exited()?);
        std::thread::sleep(Duration::from_millis(30));
    }
    let mut a = roster(Path::new("project"), 1);
    a.lang = lang;
    a.theme = Theme::new(PaletteName::RosePine, tier);
    a.roster.pult.info.clear();
    a.roster.snapshot.rows[0].owner.provider = None;
    name_card(&mut a, 0, "vibe", State::Working);
    frame(&mut a, 120, 36);
    let st = &mut a.roster.pult.stage;
    let id = st.order[0].clone();
    let s = st.sessions.get_mut(&id).unwrap();
    s.title = "vibe".into();
    s.terminal = Some(p.screen());
    s.hosted = true;
    st.place(id, 1, true);
    send_key(&mut a, KeyCode::F(12), M::NONE);
    assert!(a.roster.pult.stage.pass_all);
    let rendered = ansi(&frame(&mut a, 120, 36));
    assert!(!rendered.contains("nested claude") && !rendered.contains("project-000"));
    assert!(rendered.contains("L2") && rendered.contains("vibe"));
    if tier == Tier::T0 {
        assert!(!rendered.contains("\x1b[38;2;") && !rendered.contains("\x1b[48;2;"));
    }
    fs::write(dir.join(format!("nested-{locale}-{tier:?}.ansi")), rendered)?;
    p.write(b"q")?;
    while !p.exited()? {
        assert!(start.elapsed().as_secs() < 40);
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(p.wait()?.success());
    Ok(())
}
fn wait_pty_contains(pty: &mut Pty, needle: &str, start: Instant, secs: u64) -> Result<()> {
    while !pty
        .screen()
        .lock()
        .unwrap()
        .grid()
        .clean_copy()
        .contains(needle)
    {
        assert!(start.elapsed().as_secs() < secs && !pty.exited()?);
        std::thread::sleep(Duration::from_millis(20));
    }
    Ok(())
}
fn capture_delivery(dir: &Path) -> Result<()> {
    let mut slow_cmd = Command::new("/bin/sh");
    slow_cmd.args([
        "-c",
        "stty -echo 2>/dev/null || true; printf 'Thinking...\\r\\n'; exec sleep 5",
    ]);
    let mut slow_pty = Pty::spawn(slow_cmd, 80, 22, 100)?;
    let start = Instant::now();
    wait_pty_contains(&mut slow_pty, "Thinking...", start, 5)?;
    let slow_tmp = tempfile::tempdir()?;
    let mut slow_engine = DeliveryEngine::new("auth-retry", slow_tmp.path().into(), "claude");
    slow_engine.settle_ms = 120;
    let mut slow_port = LivePtyPort::new(&mut slow_pty);
    let req = deliv_req("slow-1", "Check the retry path".into(), true);
    let slow_receipt = slow_engine
        .deliver(&mut slow_port, &Default::default(), req)
        .unwrap();
    assert!(
        slow_port.enter_bytes() == 0 && slow_receipt.withheld_for == Some(Refusal::Unconfirmed)
    );

    let git_tmp = tempfile::tempdir()?;
    assert!(
        Command::new("git")
            .current_dir(git_tmp.path())
            .args(["init", "-q"])
            .status()?
            .success()
    );
    let mut cat_cmd = Command::new("/bin/sh");
    cat_cmd
        .current_dir(git_tmp.path())
        .args(["-c", "stty raw -echo; printf '> '; exec cat"]);
    let mut cat_pty = Pty::spawn(cat_cmd, 80, 22, 100)?;
    wait_pty_contains(&mut cat_pty, ">", start, 8)?;
    let mut offload_engine = DeliveryEngine::new("auth-retry", git_tmp.path().into(), "claude");
    let mut cat_port = LivePtyPort::new(&mut cat_pty);
    let large_req = deliv_req("large-1", "x".repeat(40_960), false);
    assert!(
        offload_engine
            .deliver(&mut cat_port, &Default::default(), large_req)
            .unwrap()
            .input_accepted
    );
    let st_out = Command::new("git")
        .current_dir(git_tmp.path())
        .args(["status", "--porcelain"])
        .output()?;
    assert!(st_out.status.success() && st_out.stdout.is_empty());
    let cat_text = cat_pty.screen().lock().unwrap().grid().clean_copy();
    assert!(cat_text.contains("@.vibe/tmp/prompts/paste-") && cat_text.contains(".txt"));

    for (locale, lang) in [("ru", UiLang::Ru), ("en", UiLang::En)] {
        for tier in [Tier::T0, Tier::T3] {
            write_delivery_frame(dir, locale, lang, tier, &slow_pty, &slow_receipt, &cat_pty)?;
        }
    }
    let _ = slow_pty.stop();
    let _ = cat_pty.stop();
    Ok(())
}
fn write_delivery_frame(
    dir: &Path,
    locale: &str,
    lang: UiLang,
    tier: Tier,
    slow_pty: &Pty,
    slow_receipt: &Receipt,
    cat_pty: &Pty,
) -> Result<()> {
    let mut a = roster(Path::new("project"), 2);
    a.lang = lang;
    a.theme = Theme::new(PaletteName::RosePine, tier);
    a.roster.pult.info.clear();
    for (i, title) in [(0, "auth-retry"), (1, "search")] {
        name_card(&mut a, i, title, State::Idle);
    }
    frame(&mut a, 120, 36);
    let id = a.roster.pult.stage.order[0].clone();
    let st = &mut a.roster.pult.stage;
    for (i, sid) in st.order.clone().iter().enumerate() {
        let s = st.sessions.get_mut(sid).unwrap();
        s.title = ["auth-retry", "search"][i].into();
        s.hosted = true;
        s.cwd = "project".into();
        s.root = "project".into();
        s.terminal = Some(fixture_terminal());
    }
    st.place(id.clone(), 1, false);
    st.compose(None);
    let m = st.message.as_mut().unwrap();
    m.draft = lang
        .tr("Check the retry path", "Проверь повторную попытку")
        .into();
    m.mode = 1;
    let mut out = plain_caption(tier, lang.tr("1. Message composer", "1. Окно «Сообщение»"));
    out.push_str(&ansi(&frame(&mut a, 120, 36)));

    a.roster.pult.stage.message = None;
    let s = a.roster.pult.stage.sessions.get_mut(&id).unwrap();
    s.terminal = Some(slow_pty.screen());
    s.delivery_notice = slow_receipt
        .notice(matches!(lang, UiLang::Ru))
        .unwrap()
        .into();
    let c2 = lang.tr(
        "2. Send immediately to a slow agent",
        "2. Отправить сразу медленному агенту",
    );
    out.push_str(&plain_caption(tier, c2));
    out.push_str(&ansi(&frame(&mut a, 120, 36)));

    let s = a.roster.pult.stage.sessions.get_mut(&id).unwrap();
    s.delivery_notice.clear();
    s.terminal = Some(cat_pty.screen());
    let c3 = lang.tr(
        "3. 40 KB message — one-line file link",
        "3. Сообщение 40 КБ — ссылка на файл",
    );
    out.push_str(&plain_caption(tier, c3));
    out.push_str(&ansi(&frame(&mut a, 120, 36)));
    if tier == Tier::T0 {
        assert!(!out.contains("\x1b[38;2;") && !out.contains("\x1b[48;2;"));
    }
    fs::write(dir.join(format!("delivery-{locale}-{tier:?}.ansi")), out)?;
    Ok(())
}
#[test]
fn w3_live() -> Result<()> {
    let Some(dir) = std::env::var_os("VIBE_W3_LIVE").map(PathBuf::from) else {
        return Ok(());
    };
    fs::create_dir_all(&dir)?;
    let bin = resolve_vibe_bin()?;
    if std::env::var_os("VIBE_W3_NESTED_CHILD").is_some() {
        for (locale, lang) in [("ru", UiLang::Ru), ("en", UiLang::En)] {
            for tier in [Tier::T0, Tier::T3] {
                capture_nested_one(&dir, &bin, locale, lang, tier)?;
            }
        }
        return Ok(());
    }
    let status = Command::new(std::env::current_exe()?)
        .args(["w3_live", "--nocapture"])
        .env("VIBE_W3_LIVE", &dir)
        .env("VIBE_W3_BIN", &bin)
        .env("VIBE_W3_NESTED_CHILD", "1")
        .status()?;
    assert!(status.success(), "nested child capture failed");
    capture_delivery(&dir)
}
fn spawn_self_contained_wiring(dir: &Path) -> Result<()> {
    let bin = resolve_vibe_bin()?;
    let tmp = tempfile::tempdir()?;
    let home = tmp.path();
    let state = home.join("state");
    fs::create_dir_all(home.join("project"))?;
    let stand = home.join("claude");
    fs::write(
        &stand,
        r#"#!/bin/sh
set -eu
case "${1:-}" in --version) printf '2.1.1\n'; exit 0;; --help) printf '%s\n' --model; exit 0;; esac
[ -n "${VIBE_AGENT_HOOK_PORT:-}" ] && [ -n "${VIBE_AGENT_HOOK_TOKEN:-}" ] && [ -n "${VIBE_LAUNCH_TOKEN:-}" ] && [ -n "${VIBE_PANE_KEY:-}" ] || exit 9
while [ ! -f "$HOME/UserPromptSubmit" ]; do sleep .05; done
printf '> Review build\nRunning checks...\n'
printf '%s\n' '{"hook_event_name":"UserPromptSubmit","session_id":"live","prompt":"Review build"}' | vibe agents hook-emit claude >/dev/null
while [ ! -f "$HOME/PermissionRequest" ]; do sleep .05; done
printf 'Allow Read src/main.rs?\n'
printf '%s\n' '{"hook_event_name":"PermissionRequest","session_id":"live","tool_name":"Read","tool_input":{"file_path":"src/main.rs"}}' | vibe agents hook-emit claude >/dev/null
while [ ! -f "$HOME/Stop" ]; do sleep .05; done
printf 'Checks passed.\n'
printf '%s\n' '{"hook_event_name":"Stop","session_id":"live","last_assistant_message":"Checks passed"}' | vibe agents hook-emit claude >/dev/null
while [ ! -f "$HOME/exit" ]; do sleep .05; done
"#,
    )?;
    fs::set_permissions(&stand, fs::Permissions::from_mode(0o700))?;
    std::os::unix::fs::symlink(&bin, home.join("vibe"))?;
    let path = format!("{}:/usr/bin:/bin", home.display());
    let _daemon = DaemonGuard(
        Command::new(&bin)
            .env_clear()
            .env("HOME", home)
            .env("VIBE_SETTINGS", home.join(".vibe"))
            .env("VIBE_AGENTS_STATE_DIR", &state)
            .env("PATH", &path)
            .current_dir(home)
            .stdin(Stdio::null())
            .args(["agents", "daemon"])
            .spawn()?,
    );
    let start = Instant::now();
    while !state.join("runtime/runtime.json").exists() {
        assert!(start.elapsed() < Duration::from_secs(12));
        std::thread::sleep(Duration::from_millis(40));
    }
    let status = Command::new(std::env::current_exe()?)
        .env_clear()
        .env("HOME", home)
        .env("VIBE_SETTINGS", home.join(".vibe"))
        .env("VIBE_AGENTS_STATE_DIR", &state)
        .env("PATH", &path)
        .env("VIBE_WIRING_FRAMES", dir)
        .env("VIBE_W3_BIN", &bin)
        .env("VIBE_WIRING_SELF_CHILD", "1")
        .args(["agents_wiring_live", "--nocapture"])
        .status()?;
    let _ = fs::write(home.join("exit"), []);
    assert!(
        status.success(),
        "self-contained agents_wiring_live child failed"
    );
    Ok(())
}
#[test]
fn agents_wiring_live() -> Result<()> {
    let Some(dir) = std::env::var_os("VIBE_WIRING_FRAMES").map(PathBuf::from) else {
        return Ok(());
    };
    fs::create_dir_all(&dir)?;
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    if std::env::var_os("VIBE_WIRING_SELF_CHILD").is_none()
        && !home.join("state/runtime/runtime.json").exists()
    {
        return spawn_self_contained_wiring(&dir);
    }
    assert_eq!(crate::commands::agents::state_dir()?, home.join("state"));
    fs::create_dir_all(home.join("project"))?;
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
    assert!(!app.roster.pult.stage.agent && app.roster.pult.stage.layout.current().is_some());
    let mut host = agents_host::Host::connect(&mut app, true)?;
    let mut captures = std::collections::BTreeMap::new();
    for (event, expected, wait_ms, ru_cap, en_cap) in [
        (
            "UserPromptSubmit",
            Working,
            1150u64,
            "Отправка запроса  |  Работает",
            "Prompt submitted  |  Working",
        ),
        (
            "PermissionRequest",
            Asking,
            2150,
            "Запрос разрешения  |  Ждёт вас",
            "Permission request  |  Needs you",
        ),
        (
            "Stop",
            Review,
            3150,
            "Завершение хода  |  Готово",
            "Turn complete  |  Done",
        ),
    ] {
        fs::write(home.join(event), [])?;
        let start = Instant::now();
        loop {
            app.roster.last = None;
            app.roster.refresh();
            if app.roster.snapshot.rows.len() == 1
                && app.roster.snapshot.rows[0].attention_state == expected
            {
                break;
            }
            assert!(start.elapsed().as_secs() < 10, "{event}");
            std::thread::sleep(Duration::from_millis(40));
        }
        std::thread::sleep(Duration::from_millis(wait_ms));
        app.roster.last = None;
        app.roster.refresh();
        app.roster.inbox_active = false;
        host.refresh(&mut app);
        let member = SetMember::agent(&app.roster.snapshot.rows[0]);
        let card = agents_pult::CardInfo {
            name: "claude".into(),
            repo: "project".into(),
            ..Default::default()
        };
        app.roster.pult.info.insert(member.clone(), card);
        if let Some(session) = app.roster.pult.stage.sessions.get_mut(&member) {
            session.title = "claude".into();
        }
        for (locale, lang, cap) in [("ru", UiLang::Ru, ru_cap), ("en", UiLang::En, en_cap)] {
            for tier in [Tier::T0, Tier::T3] {
                app.lang = lang;
                app.theme = Theme::new(PaletteName::RosePine, tier);
                app.roster.inbox_active = false;
                let mut buf = Buffer::empty(Rect::new(0, 0, 110, 16));
                app.roster.draw(buf.area, &mut buf, &app.theme, lang);
                let text = captures
                    .entry(format!("w3-00-wiring-{locale}-{tier:?}.ansi"))
                    .or_insert_with(String::new);
                text.push_str(&plain_caption(tier, cap));
                text.push_str(&ansi(&buf));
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
    assert!(app.roster.pult.consent.is_none() && app.roster.pult.stage.agent);
    assert_eq!(app.roster.snapshot.rows.len(), 2);
    Ok(())
}
#[test]
fn real_inbox_frame() -> Result<()> {
    let Some(dir) = std::env::var_os("VIBE_W3_REAL").map(PathBuf::from) else {
        return Ok(());
    };
    for (locale, lang) in [("ru", UiLang::Ru), ("en", UiLang::En)] {
        let mut app = WorkspaceApp::new(Screen::Agents, None, std::env::current_dir()?, None, true);
        app.lang = lang;
        app.theme = Theme::new(PaletteName::RosePine, Tier::T0);
        app.roster.last = None;
        app.roster.refresh();
        app.roster.inbox_active = true;
        let rendered = ansi(&frame(&mut app, 120, 36));
        assert!(rendered.contains("Build checks passed."));
        fs::write(dir.join(format!("real-agent-{locale}-T0.ansi")), rendered)?;
    }
    Ok(())
}
