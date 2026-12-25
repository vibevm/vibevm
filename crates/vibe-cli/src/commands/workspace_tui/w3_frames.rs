#![deny(unsafe_code)]
use super::*;
use crate::commands::workspace_tui::agents_stage::{
    PresetOutcome::*, Request, Stage, hint_mode::Hints, layout::*, links, menu::Item,
    preset_dispatch_status, settings::Page,
};
use ratatui_crossterm::crossterm::event::{MouseButton::Left, MouseEvent, MouseEventKind::*};
use std::path::Path;
use std::sync::{Arc, Mutex};
use vibe_agents::{
    delivery as dlv,
    runtime::osc52::*,
    term::{Osc52Write, PaneSearch, Terminal},
    transfer::*,
};
use vibe_settings::agents::{Kind::*, Origin::*, Preset as SlotPreset, PresetScope::Global};
#[cfg(unix)]
#[path = "w3_frames/live.rs"]
mod live;
fn fixture_terminal() -> Arc<Mutex<Terminal>> {
    let mut t = Terminal::new(44, 24, 100);
    t.feed(b"src/main.rs:88:5\r\nhttps://example.org/guide\r\nsearch: 21 passed\r\nsrc/lib.rs:10:2\r\n");
    Arc::new(Mutex::new(t))
}
fn plain_caption(tier: Tier, text: &str) -> String {
    let mut s = text.to_owned();
    if tier == Tier::T0 {
        s = s.replace('—', "-").replace(['«', '»'], "\"");
    }
    format!("\x1b[0m{s}\n")
}

struct ReplayPort(State, u64, u64, Arc<Mutex<Terminal>>, Vec<u8>);
impl dlv::Port for ReplayPort {
    fn now(&self) -> u64 {
        self.1
    }
    fn wait(&mut self, ms: u64) {
        self.1 += ms;
    }
    fn input(&mut self) -> Vec<Vec<u8>> {
        Vec::new()
    }
    fn structured(&mut self, _: &dlv::Request) -> Result<bool, dlv::Refusal> {
        Ok(false)
    }
    fn save(&mut self, _: &dlv::Receipt) -> Result<(), dlv::Refusal> {
        Ok(())
    }
    fn frame(&mut self) -> Result<dlv::Frame, dlv::Refusal> {
        let screen = self.3.lock().unwrap().grid().clean_copy();
        let draft = screen
            .lines()
            .rev()
            .find_map(|l| Some(l.trim_start().strip_prefix("> ")?.trim_end().into()));
        Ok(dlv::Frame {
            state: self.0,
            incarnation: 1,
            generation: 1,
            working_sequence: 0,
            grid_sequence: self.2,
            screen,
            draft,
            quiet_ack: false,
            unseen_approval: false,
        })
    }
    fn write(&mut self, bytes: &[u8]) -> Result<(), dlv::Refusal> {
        self.4.extend_from_slice(bytes);
        self.2 += 1;
        let b = bytes
            .strip_prefix(b"\x1b[200~")
            .and_then(|s| s.strip_suffix(b"\x1b[201~"))
            .unwrap_or(bytes);
        self.3.lock().unwrap().feed(b);
        Ok(())
    }
}
fn capture_asking(a: &mut WorkspaceApp, id: &SetMember, l: UiLang, t: Tier) -> Result<String> {
    let draft = l.tr("Check the retry path", "Проверь повторную попытку");
    let ask_en = "Asks permission: Read src/main.rs";
    let ask_ru = "Просит разрешение: Read src/main.rs";
    let c1_en = "Permission prompt — message held";
    let c1_ru = "Запрос разрешения — сообщение удерживается";
    let c2_en = "Prompt resolved — message released";
    let c2_ru = "Разрешение закрыто — сообщение вставлено";
    let term = Arc::new(Mutex::new(Terminal::new(44, 24, 100)));
    term.lock().unwrap().feed(b"Allow Read src/main.rs? [y/n]");
    let row = &mut a.roster.snapshot.rows[0];
    (row.attention_state, row.ask_kind) = (State::Asking, Some(vibe_agents::AskKind::Permission));
    row.lead.details.interactive_prompt = Some(l.tr(ask_en, ask_ru).into());
    a.roster.pult.stage.sessions.get_mut(id).unwrap().terminal = Some(term.clone());
    let tmp = tempfile::tempdir()?;
    let mut engine = dlv::DeliveryEngine::new("auth-retry", tmp.path().into(), "claude");
    let mut port = ReplayPort(State::Asking, 0, 1, term.clone(), vec![]);
    let (id_s, text, mode, human) = ("1".into(), draft.into(), dlv::DeliveryMode::Insert, true);
    let req = dlv::Request {
        id: id_s,
        text,
        mode,
        human,
    };
    let stops = Default::default();
    let held = engine.deliver(&mut port, &stops, req).unwrap();
    assert!(held.held == Some(dlv::Hold::Asking) && port.4.is_empty());
    let q: Vec<_> = engine.queue.list().iter().map(|r| r.text.clone()).collect();
    a.roster.pult.stage.sessions.get_mut(id).unwrap().queue = q;
    let mut out = plain_caption(t, l.tr(c1_en, c1_ru)) + &ansi(&frame(a, 120, 36));
    term.lock().unwrap().feed(b"\r\nApproved.\r\n> ");
    (port.0, port.2) = (State::Idle, port.2 + 1);
    let rel = engine.on_idle(&mut port, &stops).unwrap().unwrap();
    assert!(rel.input_accepted && rel.submitted_at.is_none() && !port.4.contains(&b'\r'));
    let shown = term.lock().unwrap().grid().clean_copy().contains(draft);
    assert!(shown && engine.queue.list().is_empty());
    let r = &mut a.roster.snapshot.rows[0];
    (r.attention_state, r.ask_kind) = (State::Idle, None);
    r.lead.details.interactive_prompt = None;
    let st = &mut a.roster.pult.stage;
    st.sessions.get_mut(id).unwrap().queue.clear();
    out.push_str(&(plain_caption(t, l.tr(c2_en, c2_ru)) + &ansi(&frame(a, 120, 36))));
    a.roster.pult.stage.sessions.get_mut(id).unwrap().terminal = Some(fixture_terminal());
    Ok(out)
}

#[test]
fn w3_replay() -> Result<()> {
    let Some(dir) = std::env::var_os("VIBE_W3_CAPTURES").map(PathBuf::from) else {
        return Ok(());
    };
    std::fs::create_dir_all(&dir)?;
    for (locale, lang) in [("ru", UiLang::Ru), ("en", UiLang::En)] {
        for tier in [Tier::T0, Tier::T3] {
            replay_variant(&dir, locale, lang, tier)?;
        }
    }
    Ok(())
}
fn replay_variant(dir: &Path, loc: &str, lang: UiLang, tier: Tier) -> Result<()> {
    use State::*;
    let mut a = roster(Path::new("project"), 4);
    a.lang = lang;
    a.theme = Theme::new(PaletteName::RosePine, tier);
    let widths = std::env::var_os("VIBE_W3_WIDTHS").map(PathBuf::from);
    let save = |n: &str, a: &mut WorkspaceApp| {
        let p = dir.join(format!("{n}-{loc}-{tier:?}.ansi"));
        std::fs::write(p, ansi(&frame(a, 120, 36)))
    };
    frame(&mut a, 120, 36);
    let st = &mut a.roster.pult.stage;
    let ids = st.order.clone();
    for (i, id) in ids.iter().enumerate() {
        let s = st.sessions.get_mut(id).unwrap();
        let title = ["auth-retry", "search", "docs", "checks"][i].into();
        (s.title, s.hosted, s.cwd, s.root) = (title, true, "project".into(), "project".into());
        s.terminal = Some(fixture_terminal());
    }
    st.place(ids[0].clone(), 1, false);
    st.layout.rail = false;
    if let Some(root) = widths.filter(|_| loc == "ru" && tier == Tier::T3) {
        for w in [80, 100, 120] {
            let path = root.join(format!("width-{w}-ru-T3.ansi"));
            std::fs::write(path, ansi(&frame(&mut a, w, 36)))?;
        }
    }
    let draft_txt = lang.tr("Check the retry path", "Проверь повторную попытку");
    for (s_st, name) in [
        (Idle, "idle"),
        (Asking, "asking"),
        (Working, "working"),
        (Unknown, "unknown"),
    ] {
        a.roster.snapshot.rows[0].attention_state = s_st;
        let st = &mut a.roster.pult.stage;
        st.message = None;
        let s = st.sessions.get_mut(&ids[0]).unwrap();
        (s.queue.clear(), s.delivery_notice.clear());
        if s_st == Asking {
            let stacked = capture_asking(&mut a, &ids[0], lang, tier)?;
            std::fs::write(dir.join(format!("{name}-{loc}-{tier:?}.ansi")), stacked)?;
            continue;
        }
        st.compose(Some(("src/main.rs:88".into(), "run_checks();".into())));
        let m = st.message.as_mut().unwrap();
        m.confirm = s_st == Unknown;
        m.draft = draft_txt.into();
        if s_st == Working {
            let q = vec!["src/main.rs".into(), "src/lib.rs".into()];
            st.sessions.get_mut(&ids[0]).unwrap().queue = q;
        }
        save(name, &mut a)?;
    }
    a.roster.snapshot.rows[0].attention_state = Idle;
    let st = &mut a.roster.pult.stage;
    st.message = None;
    let s = st.sessions.get_mut(&ids[0]).unwrap();
    s.queue.clear();
    s.delivery_notice = lang
        .tr("inserted, not sent", "вставлено, не отправлено")
        .into();
    save("withheld", &mut a)?;
    let st = &mut a.roster.pult.stage;
    let s = st.sessions.get_mut(&ids[0]).unwrap();
    (s.queue.clear(), s.delivery_notice.clear());
    st.compose(None);
    (
        st.message.as_mut().unwrap().draft,
        st.message.as_mut().unwrap().mode,
    ) = ("x".repeat(40960), 1);
    save("large", &mut a)?;
    a.roster.pult.stage.message = None;
    let mut gate = Osc52Gate::new("a", "main", "shell", false);
    let mut settings = Default::default();
    let (selections, text) = ("c".into(), "x".repeat(1229));
    gate.tick(0, Some(&mut settings), [Osc52Write { selections, text }]);
    for (cols, name) in [(90, "consent"), (46, "pair-consent")] {
        let st = &mut a.roster.pult.stage;
        if cols == 46 {
            st.layout.preset(Preset::Pair(Some(Axis::Across)));
            st.place(ids[1].clone(), 2, false);
            st.layout.focus(1);
        }
        let (short, full) = gate.strip(100, "auth-retry", cols, loc == "ru").unwrap();
        st.sessions.get_mut(&ids[0]).unwrap().consent = Some((1, short, full));
        save(name, &mut a)?;
    }
    let st = &mut a.roster.pult.stage;
    st.sessions.get_mut(&ids[0]).unwrap().consent = None;
    a.roster.snapshot.rows[0].attention_state = Idle;
    frame(&mut a, 120, 36);
    direct_open(&mut a, lang, tier == Tier::T0);
    save("direct-open", &mut a)?;
    let st = &mut a.roster.pult.stage;
    (st.agent, st.status) = (false, String::new());
    let t0 = st.sessions[&ids[0]].terminal.clone().unwrap();
    t0.lock().unwrap().feed(b"\x1b[?1000l\x1b[?1006l");
    let hits = st.hits(true);
    assert!(!hits.is_empty());
    let mut h = Hints::default();
    h.hits = hits;
    st.hints = Some(h);
    save("hints", &mut a)?;
    let st = &mut a.roster.pult.stage;
    st.hints = None;
    st.link = st.hits(false).into_iter().next();
    st.link_popup = true;
    save("file-menu", &mut a)?;
    let st = &mut a.roster.pult.stage;
    st.link = st.hits(false).into_iter().find(|h| h.web());
    let prev = "Guide · example.org · Search".to_owned();
    st.preview = Some(Arc::new(Mutex::new(Some(prev))));
    save("web-menu", &mut a)?;
    a.roster.pult.stage.preview = None;
    let st = &mut a.roster.pult.stage;
    st.link.as_mut().unwrap().raw = r"\\invalid.example\share\main.rs".into();
    st.unc = true;
    save("network-confirm", &mut a)?;
    let st = &mut a.roster.pult.stage;
    (st.unc, st.link_popup, st.link) = (false, false, None);
    for id in &ids[..2] {
        let term = st.sessions[id].terminal.clone().unwrap();
        let mut t = term.lock().unwrap();
        t.feed(b"\x1b[2J\x1b[H");
        for i in 0..18 {
            t.feed(format!("https://a.org/search/{i} https://b.org/{i}\r\n").as_bytes());
        }
    }
    let hits = st.hits(true);
    assert!(hits.len() > 29);
    let mut h = Hints::default();
    h.hits = hits;
    st.hints = Some(h);
    save("hints-overflow", &mut a)?;
    let st = &mut a.roster.pult.stage;
    (st.hints, st.layout.rail) = (None, false);
    send_key(&mut a, KeyCode::F(7), M::NONE);
    "search"
        .chars()
        .for_each(|c| send_key(&mut a, KeyCode::Char(c), M::NONE));
    save("find", &mut a)?;
    let mut page = Page::default();
    page.tab = 5;
    a.roster.pult.stage.page = Some(page);
    save("delivery-settings", &mut a)?;
    let st = &mut a.roster.pult.stage;
    (st.page, st.sessions.get_mut(&ids[0]).unwrap().display.find) = (None, None);
    for id in &ids[..2] {
        let session = st.sessions.get_mut(id).unwrap();
        let mut found = PaneSearch::default();
        let t = session.terminal.as_ref().unwrap().lock().unwrap();
        found.update(t.grid(), "search", false, false).unwrap();
        session.display.global = Some(found);
    }
    save("log-highlights", &mut a)?;
    let st = &mut a.roster.pult.stage;
    for src in ["auth-retry", "search"] {
        let mut p = Provenance::default();
        p.terminal_title = Some(src.into());
        assert!(
            st.pocket
                .capture(Fragment::output("src/main.rs:88", None, p))
                .unwrap()
        );
    }
    st.action("pocket", None);
    save("pocket", &mut a)?;
    let rev = lang.tr("Review changes", "Проверь изменения");
    let exp = lang.tr("Explain failure", "Разбери ошибку");
    for (shell, name) in [(true, "shell-presets"), (false, "prompt-presets")] {
        let st = &mut a.roster.pult.stage;
        st.slots.clear();
        st.sessions.get_mut(&ids[0]).unwrap().shell = shell;
        for (slot, kind, lbl, origin) in [
            ('а', ShellCommand, "cargo test", Project),
            ('в', ShellCommand, "cargo check", User),
            ('б', AgentPrompt, rev, Project),
            ('г', AgentPrompt, exp, User),
        ] {
            let (label, text, id) = (lbl.into(), lbl.into(), lbl.into());
            let (scope, enter) = (Global, Some(false));
            st.slots.insert(
                slot,
                SlotPreset {
                    slot,
                    kind,
                    label,
                    text,
                    id,
                    scope,
                    enter,
                    origin,
                },
            );
        }
        st.action("quick", None);
        save(name, &mut a)?;
    }
    a.roster.pult.stage.dialog = None;
    preset_dispatch(&mut a, lang);
    save("preset-dispatch", &mut a)?;
    let st = &mut a.roster.pult.stage;
    st.status.clear();
    st.layout.focus(1);
    provenance(st, lang);
    save("osc52-provenance", &mut a)?;
    a.roster.pult.stage.dialog = None;
    let clips = &mut a.omni.search.content.clips;
    clips.push(search_clip::clip(None, None, "search results".into()));
    send_key(&mut a, KeyCode::F(1), M::NONE);
    "search"
        .chars()
        .for_each(|c| send_key(&mut a, KeyCode::Char(c), M::NONE));
    use search_everywhere::Category::*;
    for (cat, name) in [(Log, "log-search"), (Clip, "clip-search")] {
        if let Some(i) = a.omni.search.tabs.iter().position(|v| *v == Some(cat)) {
            a.omni.search.mouse_tab(i);
        }
        save(name, &mut a)?;
    }
    a.omni.search.close();
    let home = tempfile::tempdir()?;
    let source = home.path().join("main.rs");
    std::fs::write(&source, "fn main() {\n    run_checks();\n}\n")?;
    agents_host::open_link(&mut a, source, 2, 5, 1);
    assert!(a.file_edit_open());
    save("origin-editor", &mut a)?;
    let col = if tier == Tier::T0 { 8 } else { 4 };
    let modifiers = M::NONE;
    let m_ev = |kind, column, row| {
        Event::Mouse(MouseEvent {
            kind,
            column,
            row,
            modifiers,
        })
    };
    for row in 6..10 {
        a.edit_event(&m_ev(Down(Left), col, row), false);
        let b = frame(&mut a, 120, 36);
        let text: String = b.content.iter().map(|c| c.symbol()).collect();
        if text.contains(lang.tr("Absolute path", "Полный путь")) {
            save("gutter", &mut a)?;
            a.edit_event(&Event::Key(KeyEvent::new(KeyCode::Esc, M::NONE)), false);
            break;
        }
    }
    a.edit_event(&Event::Key(KeyEvent::new(KeyCode::Left, M::ALT)), false);
    save("return", &mut a)?;
    context_copy(&mut a, lang)?;
    save("context-copy", &mut a)?;
    let doc = home.path().join("guide.md");
    std::fs::write(
        &doc,
        "# Search\n\nCheck the retry path.\n\n```rust\nrun_checks();\n```\n",
    )?;
    let mut md = roster(Path::new("project"), 1);
    (md.lang, md.theme) = (lang, Theme::new(PaletteName::RosePine, tier));
    md.roster.snapshot.rows[0].lead.details = Default::default();
    if let Some(card) = md.roster.pult.info.values_mut().next() {
        (card.name, card.repo) = ("auth-retry".into(), "project".into());
    }
    let st = &mut md.roster.pult.stage;
    st.sync(&md.roster.snapshot.rows);
    let id = st.order[0].clone();
    let s = st.sessions.get_mut(&id).unwrap();
    (s.title, s.hosted, s.terminal) = ("auth-retry".into(), true, Some(fixture_terminal()));
    (s.cwd, s.root, s.project) = ("project".into(), "project".into(), "project".into());
    st.place(id, 1, false);
    md.navigate(Screen::Files, NavIntent::SingleFiles(doc.clone()));
    let _ = md.open_at(files_bridge::Origin::Files, doc, None);
    frame(&mut md, 120, 36);
    let key = |c, m| Event::Key(KeyEvent::new(c, m));
    md.edit_event(&key(KeyCode::F(3), M::NONE), false);
    md.edit_event(&key(KeyCode::Char('e'), M::CONTROL), false);
    let b = frame(&mut md, 120, 36);
    let (mut start_pos, mut code_pos) = (None, None);
    for (row, line) in b.content.chunks_exact(120).enumerate() {
        let line: String = line.iter().map(|c| c.symbol()).collect();
        if start_pos.is_none()
            && let Some(at) = line.find("Check the retry path")
        {
            start_pos = Some((line[..at].chars().count() as u16, row as u16));
        }
        if let Some(at) = line.find("run_checks();") {
            code_pos = Some((line[..at].chars().count() as u16 + 12, row as u16));
        }
    }
    let ((sx, sy), (cx, cy)) = (start_pos.unwrap(), code_pos.unwrap());
    let (d, g, u) = (Down(Left), Drag(Left), Up(Left));
    for (k, x, y) in [(d, sx, sy), (g, cx, cy), (g, cx, cy + 1), (u, cx, cy + 1)] {
        md.edit_event(&m_ev(k, x, y), false);
    }
    md.edit_event(&key(KeyCode::Down, M::SHIFT), false);
    save("reading", &mut md)?;
    md.edit_event(&key(KeyCode::Char('w'), M::NONE), false);
    let q = &md.omni.search.content.message.as_ref().unwrap().title;
    assert!(q.contains("```rust") && q.contains("run_checks();\n```"));
    md.edit_event(&key(KeyCode::F(10), M::NONE), false);
    md.navigate(Screen::Agents, NavIntent::Plain);
    save("reading-quote", &mut md)?;
    Ok(())
}
fn direct_open(a: &mut WorkspaceApp, lang: UiLang, ascii: bool) {
    let st = &mut a.roster.pult.stage;
    st.agent = true;
    let hit = st.hits(false).into_iter().find(|h| h.web()).unwrap();
    let t = st.sessions[&hit.target.0].terminal.clone().unwrap();
    t.lock().unwrap().feed(b"\x1b[?1000h\x1b[?1006h");
    let (kind, column, row) = (Down(Left), hit.x, hit.y);
    let click = |modifiers| MouseEvent {
        kind,
        column,
        row,
        modifiers,
    };
    st.requests.clear();
    assert!(st.mouse(click(M::NONE)));
    assert!(
        matches!(st.requests.pop_front(), Some(Request::Write(t, b)) if t == hit.target && b.concat().starts_with(b"\x1b[<"))
    );
    assert!(st.mouse(click(M::CONTROL)));
    let Some(Request::Navigate(links::Target::Browser(url))) = st.requests.pop_front() else {
        panic!()
    };
    assert!(url == hit.raw && !st.link_popup);
    let caption = if ascii {
        (
            "Mouse capture: click -> app | Ctrl+click -> open in browser:",
            "Захват мыши: клик -> приложение | Ctrl+клик -> открыть в браузере:",
        )
    } else {
        (
            "Mouse capture: click → app · Ctrl+click → open in browser:",
            "Захват мыши: клик → приложение · Ctrl+клик → открыть в браузере:",
        )
    };
    st.status = lang.tr(caption.0, caption.1).into();
}
fn preset_dispatch(a: &mut WorkspaceApp, lang: UiLang) {
    let st = &mut a.roster.pult.stage;
    st.ru = matches!(lang, UiLang::Ru);
    let mut prompt = st.slots.remove(&'б').unwrap();
    prompt.slot = 'а';
    let text = prompt.text.clone();
    st.slots.insert(prompt.slot, prompt);
    let key = if st.ru { 'а' } else { 'f' };
    let km = crate::commands::workspace_tui::actions_catalog::WorkspaceActionBundle::build().keymap;
    st.layout.focus(1);
    let en = "Presets · letter · Esc cancel";
    let ru = "Заготовки · буква · Esc отмена";
    let armed = lang.tr(en, ru);
    let esc = KeyEvent::new(KeyCode::Esc, M::NONE);
    let ch = |c, m| KeyEvent::new(KeyCode::Char(c), m);
    for arm in [ch('Э', M::NONE), ch('\'', M::SHIFT)] {
        assert!(st.key(arm, &km, None) && st.prefix && st.status == armed);
        assert!(st.key(esc, &km, None) && !st.prefix && st.status.is_empty());
    }
    for slot in [1, 2] {
        st.layout.focus(slot);
        let id = st.layout.current().unwrap().clone();
        st.sessions.get_mut(&id).unwrap().shell = slot == 2;
        st.requests.clear();
        for c in ['"', key] {
            assert!(st.key(ch(c, M::NONE), &km, None));
        }
        if slot == 1 {
            assert!(
                matches!(st.requests.pop_front(), Some(Request::Delivery(t, "delivery.send", p)) if t.0 == id && p["text"] == text && p["submit"] == false)
            );
        } else {
            assert!(st.requests.is_empty() && st.message.is_none());
        }
    }
    let res = [("auth-retry", Inserted), ("search", SkippedShell)];
    st.status = preset_dispatch_status(st.ru, &text, &res);
}
fn provenance(st: &mut Stage, lang: UiLang) {
    let mut gate = Osc52Gate::new("auth-retry", "main", "shell", false);
    let mut settings = Default::default();
    let w = |t: &str| {
        let (selections, text) = ("c".into(), t.into());
        [Osc52Write { selections, text }]
    };
    gate.human_send(100);
    let t1 = gate.tick(600, Some(&mut settings), w("cargo test"));
    let t2 = gate.tick(2000, Some(&mut settings), w("checks passed"));
    let t3 = gate.choose(2400, true, &mut settings, Choice::Enter);
    let (Action::Capture(personal), Action::Prompt, Action::Capture(remote)) = (t1, t2, t3) else {
        panic!()
    };
    let e1 = "Personal copy · without request (500 ms)";
    let r1 = "Личная копия · без запроса (500 мс)";
    let e2 = "Clipboard write without request (OSC 52) · allowed";
    let r2 = "Запись в буфер без запроса (OSC 52) · разрешено";
    for (label, clip) in [(lang.tr(e1, r1), personal), (lang.tr(e2, r2), remote)] {
        let mut p = Provenance::default();
        p.terminal_title = Some(format!("{label} · {}", clip.pty));
        let f = Fragment::output(&clip.text, None, p);
        assert!(st.pocket.capture(f).unwrap());
    }
    st.action("pocket", None);
}

#[cfg(target_os = "linux")]
#[test]
fn editor_clipboard_fixture() -> Result<()> {
    if std::env::var_os("VIBE_W3_COPY_CHILD").is_none() {
        return Ok(());
    }
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("main.rs");
    std::fs::write(&path, "fn main() {\n    run_checks();\n}\n")?;
    let mut a = roster(Path::new("project"), 1);
    agents_host::open_link(&mut a, path, 1, 1, 1);
    frame(&mut a, 120, 36);
    let ev = Event::Key(KeyEvent::new(KeyCode::Char('a'), M::CONTROL));
    a.edit_event(&ev, false);
    let addr = vibe_actions::ActionAddr::new("vibe.editor.shell", "copy.with.context").unwrap();
    a.invoke_editor_command(addr);
    Ok(())
}
fn context_copy(a: &mut WorkspaceApp, lang: UiLang) -> Result<()> {
    let body = clipboard::fenced("fn main() {\n    run_checks();\n}", "rust");
    let snippet = format!("File: main.rs\nLines: 1-3\n\n{body}");
    #[cfg(target_os = "linux")]
    let snippet = {
        use base64::{Engine, engine::general_purpose::STANDARD};
        let cmd = r#"exec "$VIBE_W3_COPY_CHILD" editor_clipboard_fixture --nocapture"#;
        let output = std::process::Command::new("script")
            .args(["-qec", cmd, "/dev/null"])
            .env("VIBE_W3_COPY_CHILD", std::env::current_exe()?)
            .env("SSH_TTY", "replay")
            .env("TERM", "xterm")
            .output()?;
        let out = String::from_utf8_lossy(&output.stdout);
        assert!(output.status.success(), "{out}");
        let (_, tail) = out.split_once("\x1b]52;c;").unwrap();
        let copied = String::from_utf8(STANDARD.decode(tail.split_once('\x07').unwrap().0)?)?;
        assert_eq!(copied, snippet);
        copied
    };
    let st = &mut a.roster.pult.stage;
    let mut p = Provenance::default();
    p.terminal_title = Some("main.rs".into());
    let f = Fragment::output(&snippet, None, p);
    assert!(st.pocket.capture(f).unwrap());
    st.action("pocket", None);
    let d = st.dialog.as_mut().unwrap();
    let en = "2 Code > Clipboard > Copy with context | Pocket";
    let ru = "2 Код > Буфер обмена > Копировать с контекстом | Карман";
    d.title = lang.tr(en, ru).into();
    d.rows.clear();
    snippet.lines().for_each(|line| d.add(line, Item::Cancel));
    Ok(())
}
