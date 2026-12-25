#![deny(unsafe_code)]
use super::*;
use crate::commands::workspace_tui::agents_stage::{
    copy::Selection, layout::Preset, menu::Dialog, recovery::Recovery, settings::Page,
};
use std::sync::{Arc, Mutex};
use vibe_agents::{
    state_api::store::{Error, Profile},
    term::Terminal,
};

#[test]
fn pane_replay_frames() -> Result<()> {
    let Some(dir) = std::env::var_os("VIBE_PANE_CAPTURES").map(PathBuf::from) else {
        return Ok(());
    };
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().join("vibevm");
    std::fs::create_dir(&root)?;
    for (locale, lang) in [("ru", UiLang::Ru), ("en", UiLang::En)] {
        let ru = locale == "ru";
        for tier in [Tier::T0, Tier::T3] {
            for (w, h) in [(120, 36), (64, 24), (180, 36), (200, 36)] {
                let mut a = roster(root.as_path(), 4);
                a.lang = lang;
                a.theme = Theme::new(PaletteName::RosePine, tier);
                for (i, r) in a.roster.snapshot.rows.iter_mut().enumerate() {
                    r.attention_state = State::Working;
                    r.owner.session_id = Some(format!("session-{i:03}").into());
                    r.owner.workspace.worktree_id =
                        if i % 2 == 0 { "main" } else { "feature/search" }.into();
                    r.lead.details.interactive_prompt = None;
                }
                let save = |name: &str, a: &mut WorkspaceApp| -> Result<()> {
                    let b = frame(a, w, h);
                    let text = b.content.iter().map(|c| c.symbol()).collect::<String>();
                    if tier == Tier::T0 {
                        assert!(
                            !text
                                .replace("? Справка", "")
                                .replace("? Help", "")
                                .contains('?'),
                            "{name}"
                        );
                    }
                    if name == "zoomed-agent" {
                        assert!(text.contains("Ctrl+]") && !text.contains("Z — вернуть"));
                    }
                    if name == "exit-card" {
                        assert!(
                            text.contains("Refactor auth")
                                && !text.contains(lang.tr("Resume session", "Продолжить сессию"))
                        );
                    }
                    if name == "ceiling-256-refusal" {
                        assert!(text.contains(lang.tr(
                            "* Pin  s Sets  f Finished",
                            "* Закрепить s Подборки f Завершённые"
                        )));
                    }
                    std::fs::write(
                        dir.join(format!("w2-{name}-{locale}-{tier:?}-{w}x{h}.ansi")),
                        ansi(&b),
                    )?;
                    Ok(())
                };
                frame(&mut a, w, h);
                let st = &mut a.roster.pult.stage;
                let ids = st.order.clone();
                for (i, id) in ids.iter().enumerate() {
                    let s = st.sessions.get_mut(id).unwrap();
                    s.title = ["Refactor auth", "Search", "Docs", "Tests"][i].into();
                    s.hosted = true;
                    let mut term = Terminal::new(120, 24, 1000);
                    term.feed(format!("\x1b[38;2;120;200;255m{}\x1b[0m  {}\r\n\r\n  src/main.rs:88:5\r\n  cargo test --lib\r\n\x1b[38;2;122;220;148m  {}\x1b[0m\r\n",s.title,s.cwd.display(),lang.tr("21 passed, 0 failed","Пройдено: 21, ошибок: 0")).as_bytes());

                    s.terminal = Some(Arc::new(Mutex::new(term)));
                    s.resumable = false;
                    if i == 0 {
                        s.interrupt = vec![27];
                    }
                }
                st.place(ids[0].clone(), 1, false);
                if w < 180 {
                    st.used = 231;
                    save("ceiling-90pct-status", &mut a)?;
                    let st = &mut a.roster.pult.stage;
                    st.used = 256;
                    st.action("agents.shell.new", None);
                    save("ceiling-256-refusal", &mut a)?;
                }
                let st = &mut a.roster.pult.stage;
                st.status.clear();
                st.used = 4;
                if w == 120 {
                    save("presets-focus-pair-main-grid-focus", &mut a)?;
                    for (restart, name) in [(true, "daemon-restart"), (false, "stop-all")] {
                        a.roster.pult.stage.batch_prompt(restart);
                        save(name, &mut a)?;
                        a.roster.pult.stage.dialog = None;
                    }
                    a.roster.pult.stage.notices.push(lang.tr("Previous daemon version · sessions are safe · update after they finish",vibe_agents::daemon::service::DECLINED).into());
                    save("declined-handover", &mut a)?;
                    a.roster.pult.stage.notices.clear();
                    a.roster.snapshot.rows[0].ended = true;
                    a.roster.pult.stage.exit_card(&ids[0]);
                    save("exit-card", &mut a)?;
                    a.roster.snapshot.rows[0].ended = false;
                    a.roster.pult.stage.dialog = None;
                    let mut refusal = Buffer::empty(Rect::new(0, 0, w, h));
                    refusal.set_string(0, 0, "$ vibe agents attach unknown", a.theme.text());
                    refusal.set_string(
                        0,
                        1,
                        crate::commands::agents::runtime::refusal("pty_missing", lang),
                        a.theme.text(),
                    );
                    std::fs::write(
                        dir.join(format!("w2-attach-unknown-{locale}-{tier:?}-{w}x{h}.ansi")),
                        ansi(&refusal),
                    )?;
                }
                let st = &mut a.roster.pult.stage;
                st.layout.preset(Preset::Pair(None));
                st.place(ids[1].clone(), 2, false);
                save("presets-focus-pair-main-grid-pair", &mut a)?;
                if w != 120 {
                    continue;
                }
                for (action, name) in [
                    ("stage.layout.choose", "view-chooser"),
                    ("stage.pane.place", "slot-map"),
                    ("rename", "rename-dialog"),
                ] {
                    a.roster.pult.stage.action(action, None);
                    assert!(a.roster.pult.stage.dialog.is_some());
                    save(name, &mut a)?;
                    a.roster.pult.stage.dialog = None;
                }
                send_key(&mut a, KeyCode::F(10), M::NONE);
                assert!(a.roster.pult.stage.dialog.is_some());
                save("f10-menu", &mut a)?;
                a.roster.pult.stage.dialog = None;
                for (label, preset) in [("main", Preset::Main(3)), ("grid", Preset::Grid(2))] {
                    let st = &mut a.roster.pult.stage;
                    st.layout.preset(preset);
                    for (i, id) in ids.iter().enumerate() {
                        st.place(id.clone(), i as u32 + 1, false);
                    }
                    save(&format!("presets-focus-pair-main-grid-{label}"), &mut a)?;
                }
                let st = &mut a.roster.pult.stage;
                st.layout.resize(0.02);
                save("presets-focus-pair-main-grid-resized", &mut a)?;
                a.roster.pult.stage.layout.zoom(false);
                save("presets-focus-pair-main-grid-zoom", &mut a)?;
                a.roster.pult.stage.enter();
                assert!(a.roster.pult.stage.agent);
                save("zoomed-agent", &mut a)?;
                a.roster.pult.stage.agent = false;
                let st = &mut a.roster.pult.stage;
                st.layout.zoom(true);
                st.action("stage.pane.remove", None);
                save("remove-ctrl-w-undo-ctrl-z-removed", &mut a)?;
                a.roster.pult.stage.action("stage.undo", None);
                save("remove-ctrl-w-undo-ctrl-z-restored", &mut a)?;
                let st = &mut a.roster.pult.stage;
                st.layout.preset(Preset::Focus);
                st.place(ids[0].clone(), 1, false);
                st.recent(1);
                save("recent-ctrl-tab-and-f1-recent", &mut a)?;
                a.roster.pult.stage.dialog = None;
                search_agents(&mut a);
                save("recent-ctrl-tab-and-f1-search", &mut a)?;
                a.omni.search.close();
                let st = &mut a.roster.pult.stage;
                st.sessions.get_mut(&ids[0]).unwrap().display.cropped = true;
                save("two-windows-size-owner", &mut a)?;
                let st = &mut a.roster.pult.stage;
                let s = st.sessions.get_mut(&ids[0]).unwrap();
                s.display.cropped = false;
                s.display.images.push((0, 7, 640, 480));
                save("inline-image-placeholder", &mut a)?;
                let st = &mut a.roster.pult.stage;
                st.sessions.get_mut(&ids[0]).unwrap().display.images.clear();
                let shell = st.sessions.get_mut(&ids[0]).unwrap();
                shell.shell = true;
                shell.provider = None;
                let mut menu = Dialog::pane(shell, ru);
                menu.shortcuts(a.user_keymap.effective_keymap());
                st.dialog = Some(menu);
                shell.shell = false;
                save("pane-menu-and-paste-hints-menu", &mut a)?;
                let st = &mut a.roster.pult.stage;
                st.dialog = None;
                st.paste_hint();
                save("pane-menu-and-paste-hints-hint", &mut a)?;
                let st = &mut a.roster.pult.stage;
                st.status.clear();
                st.enter();
                st.sessions.get_mut(&ids[0]).unwrap().display.selection =
                    Some(Selection((2, 0), (3, 22)));
                save("agent-mode-ctrl-c-selection", &mut a)?;
                let st = &mut a.roster.pult.stage;
                st.action("pane.copy.clean", None);
                assert!(st.clipboard.take().is_some());
                send_key(&mut a, KeyCode::Char('c'), M::CONTROL);
                send_key(&mut a, KeyCode::Char(']'), M::CONTROL);
                send_key(&mut a, KeyCode::F(8), M::NONE);
                save("f8-interrupt-and-close-guard-interrupt", &mut a)?;
                let st = &mut a.roster.pult.stage;
                let s = st.sessions.get_mut(&ids[0]).unwrap();
                s.shell = true;
                s.hosted = true;
                st.status.clear();
                s.title = "zsh".into();
                s.running = Some("cargo test".into());
                st.confirm(&ids[0], false);
                save("f8-interrupt-and-close-guard", &mut a)?;
                let st = &mut a.roster.pult.stage;
                st.dialog = None;
                st.sessions.get_mut(&ids[1]).unwrap().new = true;
                save("external-launch-badge", &mut a)?;
                let st = &mut a.roster.pult.stage;
                st.confirm(&ids[1], false);
                save("stop-confirm", &mut a)?;
                let st = &mut a.roster.pult.stage;
                st.dialog = None;
                st.sessions.get_mut(&ids[1]).unwrap().new = false;
                st.sessions.get_mut(&ids[1]).unwrap().sleeping = true;
                st.place(ids[1].clone(), 1, false);
                save("hibernation-sleep-wake", &mut a)?;
                a.roster.pult.stage.dialog = None;
                for (tab, name) in [(0, "terminal"), (2, "sleep"), (3, "limits")] {
                    let mut page = Page::default();
                    page.tab = tab;
                    page.resume = Tier1Agent::ALL
                        .iter()
                        .map(|a| a.display_name().into())
                        .collect();
                    a.roster.pult.stage.page = Some(page);
                    save(&format!("settings-{name}"), &mut a)?;
                }
                a.roster.pult.stage.page = None;
                a.roster.pult.stage.status.clear();
                a.roster.inbox_active = true;
                a.roster.pult.stage.paused = Some("pressure".into());
                save("automation-paused-inbox", &mut a)?;
                a.roster.pult.stage.paused = None;
                save("automation-paused-inbox-resumed", &mut a)?;
                a.roster.inbox_active = false;
                let st = &mut a.roster.pult.stage;
                st.sessions.get_mut(&ids[1]).unwrap().sleeping = false;
                for session in st.sessions.values_mut() {
                    session.hosted = true;
                }
                st.quit_prompt();
                save("quit-and-stop-confirm", &mut a)?;
                a.roster.pult.stage.dialog = None;
                save("quit-reopen-3-agents", &mut a)?;
                let mut summary = Buffer::empty(Rect::new(0, 0, w, h));
                let line = vibe_agents::runtime::lifecycle::plain_exit(3, !ru).unwrap();
                summary.set_string(0, 0, line, a.theme.text());
                if tier == Tier::T0 {
                    crate::commands::workspace_tui::agents_bridge::ascii_chrome(&mut summary);
                }
                std::fs::write(
                    dir.join(format!(
                        "w2-quit-reopen-3-agents-summary-{locale}-{tier:?}-{w}x{h}.ansi"
                    )),
                    ansi(&summary),
                )?;
                let st = &mut a.roster.pult.stage;
                st.enter();
                // Renderer-only example: never contact a live terminal from a capture.
                st.paste(
                    &agents_stage::copy::quote("/tmp/screenshot.png", false)?,
                    false,
                );
                if let Some(agents_stage::Request::Write(_, chunks)) = st.requests.back() {
                    st.sessions[&ids[0]]
                        .terminal
                        .as_ref()
                        .unwrap()
                        .lock()
                        .unwrap()
                        .feed(&chunks.concat());
                }
                save("pane-menu-and-paste-hints-image", &mut a)?;
                a.roster.pult.stage.agent = false;
                let mut inbox = roster(root.as_path(), 4);
                inbox.lang = lang;
                inbox.theme = Theme::new(PaletteName::RosePine, tier);
                inbox.roster.inbox_active = true;
                inbox.roster.pult.stage.sync(&inbox.roster.snapshot.rows);
                for (i, id) in inbox.roster.pult.stage.order.iter().enumerate() {
                    inbox.roster.pult.stage.sessions.get_mut(id).unwrap().title =
                        ["Build", "Search", "Docs", "Tests"][i].into();
                }
                let terminal = a.roster.pult.stage.sessions[&ids[0]]
                    .terminal
                    .as_ref()
                    .unwrap()
                    .lock()
                    .unwrap();
                for row in &mut inbox.roster.snapshot.rows {
                    row.lead.details.interactive_prompt = Some(vibe_agents::runtime::panes::crop(
                        terminal.grid(),
                        vibe_agents::runtime::panes::Size(48, 6),
                    ));
                }
                save("preview-cropped-no-resize", &mut inbox)?;
                assert_eq!(terminal.grid().cols, 120);
                let sel = Selection((2, 0), (3, 22));
                let clean = sel.text(terminal.grid(), false, true).unwrap();
                let screen = sel.text(terminal.grid(), true, true).unwrap();
                drop(terminal);
                let source = root.as_path().join("src/main.rs");
                std::fs::create_dir_all(source.parent().unwrap())?;
                let mut editor = roster(root.as_path(), 1);
                editor.lang = lang;
                editor.theme = Theme::new(PaletteName::RosePine, tier);
                let copies = root.as_path().join("copies.txt");
                std::fs::write(&copies, format!("C\n{clean}\n\nShift+C\n{screen}"))?;
                editor.navigate(Screen::Files, NavIntent::SingleFiles(copies.clone()));
                let _ = editor.open_at(files_bridge::Origin::Files, copies, None);
                save("copy-clean-vs-screen", &mut editor)?;
                std::fs::write(
                    &source,
                    format!("{}    run_checks();\n", "// source line\n".repeat(87)),
                )?;
                let mut editor = roster(root.as_path(), 1);
                editor.lang = lang;
                editor.theme = Theme::new(PaletteName::RosePine, tier);
                editor.navigate(Screen::Files, NavIntent::SingleFiles(source.clone()));
                let _ = editor.open_at(
                    files_bridge::Origin::Files,
                    source,
                    Some(EditorPosition {
                        line: 87,
                        col: 4,
                        scroll_top: 78,
                        ..Default::default()
                    }),
                );
                save("ctrl-click-link-editor", &mut editor)?;
                let profile = tempfile::tempdir()?;
                let dir = profile.path().join("profile");
                let mut p = Profile::open(&dir, "local")?;
                p.commit(0, [("ui".into(), Some("1".into()))].into())?;
                p.rotate(1700000000)?;
                drop(p);
                std::fs::write(dir.join("agents-state.db"), b"broken")?;
                let Err(Error::Recovery(mut plan)) = Profile::open(&dir, "local") else {
                    panic!("expected recovery")
                };
                let Err(Error::Recovery(whole)) = Profile::open(&dir, "local") else {
                    panic!("expected recovery")
                };
                plan.damaged = vec!["ui".into()];
                plan.repairable_sections
                    .insert("ui".into(), Some(1700000000));
                a.roster.pult.stage.recovery = Some(Recovery::new(plan));
                save("section-recovery", &mut a)?;
                a.roster.pult.stage.recovery = Some(Recovery::new(whole));
                save("profile-recovery", &mut a)?;
            }
        }
    }
    Ok(())
}

#[cfg(target_os = "linux")]
#[path = "pane_frames/live.rs"]
mod live;
