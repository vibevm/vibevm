#![deny(unsafe_code)]
use super::super::actions_catalog::WorkspaceActionBundle;
use super::*;
use vibe_agents::sets::HostQualifiedId;
fn stage() -> (Stage, Id, Id) {
    let mut s = Stage {
        ru: true,
        ..Default::default()
    };
    s.layout.area = Rect::new(0, 0, 120, 32);
    for name in ["one", "two"] {
        let id = Id::Agent(HostQualifiedId {
            host: "local".into(),
            id: name.into(),
        });
        let mut t = Terminal::new(40, 8, 1);
        t.feed(b"hello");
        s.sessions.insert(
            id.clone(),
            Session {
                generation: name.into(),
                terminal: Some(Arc::new(Mutex::new(t))),
                interrupt: vec![27],
                ..Default::default()
            },
        );
        s.order.push(id)
    }
    let a = s.order[0].clone();
    let b = s.order[1].clone();
    (s, a, b)
}
#[test]
fn agent_boundary() {
    let (mut s, a, _) = stage();
    let km = WorkspaceActionBundle::build().keymap;
    s.paste("test", false);
    assert!(s.requests.is_empty());
    assert!(s.status.contains("Enter"));
    assert!(s.key(KeyEvent::new(K::Enter, M::NONE), &km, Some(a.clone())));
    assert!(!s.agent);
    assert!(s.key(KeyEvent::new(K::Enter, M::NONE), &km, None));
    assert!(s.agent);
    s.requests.clear();
    s.sessions.get_mut(&a).unwrap().display.selection = Some(copy::Selection((0, 0), (0, 4)));
    let ctrl = KeyEvent::new(K::Char('c'), M::CONTROL);
    s.key(ctrl, &km, None);
    assert_eq!(s.clipboard.as_deref(), Some("hello"));
    assert!(s.requests.is_empty());
    s.key(ctrl, &km, None);
    assert!(matches!(s.requests.pop_front(),Some(Request::Write(_,v))if v.concat()==[3]));
    s.key(KeyEvent::new(K::Char(']'), M::CONTROL), &km, None);
    assert!(!s.agent);
    s.key(KeyEvent::new(K::F(8), M::NONE), &km, None);
    assert!(matches!(s.requests.pop_front(),Some(Request::Write(_,v))if v.concat()==[27]));
    assert!(s.live(&a))
}
#[test]
fn removal_is_view_only() {
    let (mut s, a, b) = stage();
    let km = WorkspaceActionBundle::build().keymap;
    let remove = KeyEvent::new(K::Char('w'), M::CONTROL);
    assert!(!s.key(remove, &km, None));
    s.place(a.clone(), 1, false);
    s.place(b.clone(), 1, false);
    s.requests.clear();
    s.key(remove, &km, None);
    assert_eq!(s.layout.current(), Some(&a));
    assert!(s.requests.is_empty());
    assert!(s.live(&b));
    s.sessions.get_mut(&b).unwrap().ended = true;
    s.key(KeyEvent::new(K::Char('z'), M::CONTROL), &km, None);
    assert_eq!(s.layout.current(), Some(&b));
    s.enter();
    assert!(!s.agent);
    assert!(matches!(
        s.dialog.unwrap().rows[0].1,
        Item::Restart(_, false)
    ))
}
#[test]
fn confirmation_rechecks_generation() {
    let (mut s, a, _) = stage();
    s.confirm(&a, false);
    let d = s.dialog.take().unwrap();
    assert_eq!(d.index, 0);
    assert!(matches!(d.rows[0].1, Item::Cancel));
    s.sessions.get_mut(&a).unwrap().generation = "changed".into();
    s.perform(d.rows[1].1.clone());
    assert!(s.requests.is_empty());
    assert!(s.status.ends_with('1'));
    s.confirm(&a, false);
    let d = s.dialog.take().unwrap();
    s.perform(d.rows[1].1.clone());
    assert!(matches!(s.requests.pop_front(), Some(Request::Stop(_))))
}
#[test]
fn recent_and_modal_keys() {
    let (mut s, a, b) = stage();
    let km = WorkspaceActionBundle::build().keymap;
    s.place(a.clone(), 1, false);
    s.place(b.clone(), 1, false);
    s.recent(1);
    assert_eq!(s.dialog.as_ref().unwrap().index, 1);
    s.key(KeyEvent::new(K::Enter, M::NONE), &km, None);
    assert_eq!(s.layout.current(), Some(&a));
    s.action("stage.layout.cycle", None);
    assert_eq!(s.layout.geometry().len(), 2);
    s.action("stage.pane.place", None);
    s.key(KeyEvent::new(K::Char('2'), M::NONE), &km, None);
    assert_eq!(s.layout.view.focus, 2);
    s.action("stage.focus.up", None);
    assert_eq!(s.layout.view.focus, 1);
    s.action("stage.focus.left", None);
    assert!(s.layout.rail)
}
#[test]
fn sleeping_and_quick_guard() {
    let (mut s, a, _) = stage();
    let p = s.sessions.get_mut(&a).unwrap();
    p.sleeping = true;
    let q = menu::Quick {
        id: "a".into(),
        label: "list".into(),
        project: None,
        text: "ls".into(),
        enter: true,
    };
    assert!(q.bytes(p).is_none());
    p.shell = true;
    assert_eq!(q.bytes(p).unwrap(), b"ls\r");
    s.place(a.clone(), 1, true);
    assert!(!s.agent && s.requests.is_empty());
    let d = s.dialog.take().unwrap();
    s.perform(d.rows[0].1.clone());
    assert!(matches!(s.requests.pop_front(), Some(Request::Wake(_))))
}
#[test]
fn preferences() {
    let mut s = settings::Settings::default();
    assert_eq!(s.sleep, 0);
    assert!(s.trim && s.guard && s.appearance.inactive_dim && !s.copy_on_select);
    s.launch = vec![("shell".into(), false), ("shell".into(), true)];
    s.normalize();
    assert_eq!(s.launch[0], ("shell".into(), true));
    assert_eq!(s.launch.len(), 8);
    let mut page = settings::Page::default();
    page.key(K::Tab, &mut s);
    page.key(K::Right, &mut s);
    assert_eq!(s.sleep, 0);
    assert_ne!(page.tab, 1);
    let mut stage = Stage::default();
    stage.used = 231;
    stage.paused = Some("pressure".into());
    assert!(
        stage
            .status_line()
            .contains("Automations paused: high load")
    );
    stage.ru = true;
    assert!(stage.status_line().contains("высокая нагрузка"));
}
#[test]
fn recent_release_and_rail_stop() {
    use ratatui_crossterm::crossterm::event::ModifierKeyCode;
    let (mut s, a, b) = stage();
    let km = WorkspaceActionBundle::build().keymap;
    s.place(a.clone(), 1, false);
    s.place(b, 1, false);
    s.recent(1);
    let mut key = KeyEvent::new(K::Modifier(ModifierKeyCode::LeftControl), M::NONE);
    key.kind = KeyEventKind::Release;
    assert!(s.key(key, &km, None));
    assert_eq!(s.layout.current(), Some(&a));
    s.layout.rail = true;
    assert!(s.key(KeyEvent::new(K::F(10), M::SHIFT), &km, Some(a)));
    let dialog = s.dialog.take().unwrap();
    assert_eq!(dialog.rows.len(), 2);
    s.perform(dialog.rows[1].1.clone());
    assert!(matches!(s.dialog.unwrap().rows[0].1, Item::Cancel))
}
#[test]
fn shell_guard_requires_explicit_stop() {
    let (mut s, id, _) = stage();
    s.sessions.get_mut(&id).unwrap().shell = true;
    s.confirm(&id, false);
    assert!(matches!(s.requests.pop_front(), Some(Request::Stop(_))));
    s.sessions.get_mut(&id).unwrap().running = Some("cargo test".into());
    for key in [K::Enter, K::Esc, K::Char('3')] {
        s.confirm(&id, false);
        assert_eq!(
            s.dialog.as_ref().unwrap().title,
            "В терминале идёт работа: cargo test · 1 Остановить · 3 Отмена"
        );
        s.modal(KeyEvent::new(key, M::NONE), false);
        assert!(s.requests.is_empty() && s.dialog.is_none());
    }
    s.ru = false;
    s.confirm(&id, false);
    assert_eq!(
        s.dialog.as_ref().unwrap().title,
        "Command running in terminal: cargo test · 1 Stop · 3 Cancel"
    );
    s.modal(KeyEvent::new(K::Char('1'), M::NONE), false);
    assert!(matches!(s.requests.pop_front(), Some(Request::Stop(_))));
}
#[test]
fn control_click_returns_to_pane() {
    use super::super::{Screen, WorkspaceApp, agents_host};
    use ratatui_crossterm::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("test.rs"), "fn main() {}\n").unwrap();
    let mut app = WorkspaceApp::new(Screen::Agents, None, d.path().into(), None, true);
    let (mut st, id, _) = stage();
    st.place(id.clone(), 1, false);
    let s = st.sessions.get_mut(&id).unwrap();
    s.cwd = d.path().into();
    s.terminal
        .as_ref()
        .unwrap()
        .lock()
        .unwrap()
        .feed(b"\rtest.rs:1:2");
    let (slot, r) = st.layout.geometry()[0];
    assert!(st.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: r.x + 2,
        row: r.y + 1,
        modifiers: M::CONTROL
    }));
    let Some(Request::Navigate(links::Target::Editor {
        path,
        line,
        column,
        return_slot,
    })) = st.requests.pop_back()
    else {
        panic!()
    };
    assert_eq!(slot, return_slot);
    app.roster.pult.stage = st;
    agents_host::open_link(&mut app, path, line, column, return_slot);
    assert!(app.file_edit_open());
    app.edit_event(&Event::Key(KeyEvent::new(K::Left, M::ALT)), false);
    assert_eq!(app.active, Screen::Agents);
    assert!(app.return_stack.peek().is_none());
    assert_eq!(app.roster.pult.stage.layout.current(), Some(&id));
}
#[test]
fn batch_and_restore() {
    let (mut st, a, b) = stage();
    for s in st.sessions.values_mut() {
        s.hosted = true;
        s.local = true;
    }
    st.sessions.get_mut(&b).unwrap().shell = true;
    for restart in [false, true] {
        st.batch_prompt(restart);
        let d = st.dialog.take().unwrap();
        assert!(matches!(d.rows[d.index].1, Item::Cancel));
        assert!(d.title.contains(if restart { "2" } else { "1" }));
    }
    st.place(a.clone(), 1, false);
    let bytes = serde_json::to_vec(&st.layout.view).unwrap();
    let mut layout = Layout::default();
    layout.restore(serde_json::from_slice(&bytes).unwrap(), &[a.clone()].into());
    assert_eq!(layout.current(), Some(&a));
    layout.restore(serde_json::from_slice(&bytes).unwrap(), &Default::default());
    assert!(layout.current().is_none());
}
#[cfg(unix)]
#[test]
fn legacy_exit_tracks_binding() {
    use crate::commands::tree::tui::keymap_bridge::event_to_key;
    let (mut s, a, _) = stage();
    s.place(a, s.layout.view.focus, true);
    let km = WorkspaceActionBundle::build().keymap;
    let ctrl = |ch| KeyEvent::new(K::Char(ch), M::CONTROL);
    for ch in [']', '5'] {
        s.agent = true;
        s.key(ctrl(ch), &km, None);
        assert!(!s.agent);
    }
    let b = km
        .bindings()
        .iter()
        .find(|b| b.addr.name() == "agents.mode.exit")
        .unwrap();
    let mut custom = vibe_actions::Keymap::new();
    custom.bind(
        [event_to_key(&Event::Key(ctrl('e'))).unwrap()],
        b.addr.clone(),
        b.params.clone(),
        b.weight,
    );
    s.agent = true;
    for ch in [']', '5', 'e'] {
        s.key(ctrl(ch), &custom, None);
        assert_eq!(s.agent, ch != 'e');
    }
}
#[test]
fn divider_drag_and_toggle() {
    use ratatui_crossterm::crossterm::event::{MouseButton::Left, MouseEvent, MouseEventKind::*};
    let (mut s, a, _) = stage();
    s.place(a, 1, false);
    let mouse = |kind, column, row| MouseEvent {
        kind,
        column,
        row,
        modifiers: M::NONE,
    };
    for axis in [layout::Axis::Across, layout::Axis::Down] {
        assert!(s.layout.preset(Preset::Pair(Some(axis))));
        let before = s.layout.render_cells();
        let hit = s.layout.dividers[0].rect;
        assert!(!s.layout.grab(0, 0));
        assert!(s.mouse(mouse(Down(Left), hit.x, hit.y)));
        for i in 1..4 {
            assert!(s.mouse(mouse(Drag(Left), hit.x + i, hit.y + i)));
        }
        assert_ne!(before, s.layout.render_cells());
        assert_eq!(s.layout.view.preset, Preset::Custom);
        assert!(s.mouse(mouse(Up(Left), hit.x + 3, hit.y + 3)));
        s.layout.history(false);
        assert_eq!(before, s.layout.render_cells());
    }
    s.layout.toggle = Rect::new(0, 33, 12, 1);
    for expected in [true, false] {
        assert!(s.mouse(mouse(Down(Left), 4, 33)));
        assert_eq!(s.agent, expected);
    }
}

#[test]
fn sentences() {
    for code in [
        "text-too-large",
        "source-host-mismatch",
        "image_unavailable",
        "launch_failed",
        "pty_missing",
        "Terminal unavailable",
        "Invalid URL",
        "Session changed",
        "command_running",
        "unrecognized",
    ] {
        for ru in [true, false] {
            let msg = sentence(code, ru);
            assert!(!msg.is_empty() && !msg.contains(code));
            assert_eq!(!msg.is_ascii(), ru);
            assert_eq!(msg == sentence("", ru), code == "unrecognized");
        }
    }
}
#[test]
fn recent_and_restart() {
    let (mut st, id, _) = stage();
    let s = st.sessions.get_mut(&id).unwrap();
    s.cwd = std::env::temp_dir().join("checkout");
    s.local = true;
    s.hosted = true;
    let d = Dialog::recent(vec![id], 0, &st);
    assert!(d.rows[0].0.ends_with(" · checkout"));
    for (ru, cancel, action) in [
        (true, "Отложить", "Перезапустить и остановить 1 агента"),
        (false, "Postpone", "Restart and stop 1 agent"),
    ] {
        st.ru = ru;
        st.batch_prompt(true);
        let d = st.dialog.take().unwrap();
        assert_eq!(d.index, 0);
        assert_eq!(d.rows[0].0, cancel);
        assert_eq!(d.rows[1].0, action);
    }
}

#[test]
fn paused_cyrillic() {
    use super::super::{Screen, WorkspaceApp};
    let mut app = WorkspaceApp::new(Screen::Agents, None, std::env::temp_dir(), None, true);
    app.roster.inbox_active = true;
    app.roster.pult.stage.paused = Some("pressure".into());
    for c in ['к', 'К', 'r', 'R'] {
        assert!(
            app.stage_event(&Event::Key(KeyEvent::new(K::Char(c), M::NONE)))
                .is_some()
        );
        assert!(app.roster.pult.stage.requests.is_empty());
        app.stage_event(&Event::Key(KeyEvent::new(K::Enter, M::NONE)));
        assert!(matches!(
            app.roster.pult.stage.requests.pop_front(),
            Some(Request::ResumeAutomation)
        ));
    }
}
#[test]
fn invalid_limit() {
    let (mut s, _, _) = stage();
    s.settings.effective =
        Some(vibe_agents::daemon::admission::Limit::resolve(Some("bad")).unwrap());
    let page = settings::Page {
        tab: 3,
        ..Default::default()
    };
    for (ru, warning) in [
        (true, "Неверный предел"),
        (false, "Invalid environment limit"),
    ] {
        s.ru = ru;
        assert!(s.status_line().contains(warning));
        assert!(page.localized(&s.settings, ru).1[0].contains(warning));
    }
}

#[test]
fn missing_reply() {
    let err =
        crate::commands::agents::runtime::raw_reply(Err(std::io::Error::other("pty_missing")))
            .unwrap_err();
    assert_eq!(
        sentence(&err.to_string(), true),
        "Терминал больше не доступен."
    );
    assert_eq!(
        sentence(&err.to_string(), false),
        "The terminal is no longer available."
    );
}

#[test]
fn nested_passthrough_and_one_shot() {
    let (mut s, id, _) = stage();
    let km = WorkspaceActionBundle::build().keymap;
    s.place(id.clone(), 1, true);
    s.requests.clear();
    for (key, mods) in [
        (K::F(12), M::NONE),
        (K::Char(']'), M::CONTROL),
        (K::F(1), M::NONE),
        (K::F(10), M::SHIFT),
        (K::Char('1'), M::ALT),
    ] {
        assert!(s.key(KeyEvent::new(key, mods), &km, None));
    }
    assert!(s.pass_all && s.agent);
    assert_eq!(s.requests.len(), 4);
    assert!(matches!(s.requests.front(),Some(Request::Write(_,bytes)) if bytes.concat()==[29]));
    s.key(KeyEvent::new(K::F(12), M::NONE), &km, None);
    assert!(!s.pass_all);
    s.agent = false;
    s.action("send-exit", None);
    assert!(matches!(s.requests.back(),Some(Request::Write(_,bytes)) if bytes.concat()==[29]));
}
#[test]
fn unknown_message_needs_confirmation() {
    let (mut s, id, _) = stage();
    s.place(id, 1, false);
    s.requests.clear();
    s.compose(None);
    s.message.as_mut().unwrap().draft = "hello".into();
    let send = KeyEvent::new(K::F(2), M::NONE);
    s.compose_key(send);
    assert!(s.message.as_ref().unwrap().confirm);
    assert!(s.requests.is_empty());
    s.compose_key(send);
    assert!(
        matches!(s.requests.front(),Some(Request::Delivery(_,"delivery.send",p)) if p["confirm"]==true && p["submit"]==false)
    );
}
#[test]
fn pane_find_keeps_row_zero_and_steps() {
    let (mut s, id, _) = stage();
    s.place(id.clone(), 1, false);
    s.layout.rail = false;
    let km = WorkspaceActionBundle::build().keymap;
    for code in [K::F(7), K::Char('l'), K::F(3)] {
        assert!(s.key(KeyEvent::new(code, M::NONE), &km, None));
    }
    let find = s.sessions[&id].display.find.as_ref().unwrap();
    assert_eq!(find.matches, [(0, 2, 3), (0, 3, 4)]);
    assert_eq!(find.active, Some(1));
    s.key(KeyEvent::new(K::Esc, M::NONE), &km, None);
    assert!(s.sessions[&id].display.find.is_none());
}

#[test]
fn presets_catalog_top_strip_and_cyrillic_slot_prefix() {
    use ratatui_crossterm::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    use unicode_width::UnicodeWidthStr;
    use vibe_settings::agents::{Kind, Origin, Preset as Slot, PresetScope};
    let (mut s, a, b) = stage();
    s.layout.area = Rect::new(35, 1, 85, 32);
    s.sessions.get_mut(&a).unwrap().title = "auth-retry".into();
    s.sessions.get_mut(&a).unwrap().attention = Some(vibe_agents::AttentionState::Idle);
    s.sessions.get_mut(&b).unwrap().title = "search".into();
    s.sessions.get_mut(&b).unwrap().shell = true;
    s.slots.insert(
        'а',
        Slot {
            slot: 'а',
            id: "review".into(),
            label: "Проверь изменения".into(),
            kind: Kind::AgentPrompt,
            text: "Проверь изменения".into(),
            scope: PresetScope::Global,
            enter: Some(false),
            origin: Origin::Project,
        },
    );
    s.place(a.clone(), 1, false);
    s.layout.rail = false;
    let km = WorkspaceActionBundle::build().keymap;

    s.action("agents.composer.open", None);
    assert!(s.message.take().is_some());
    s.action("agents.karman.open", None);
    assert_eq!(s.dialog.take().unwrap().title, "Карман · Недавние");
    s.action("agents.presets.open", None);
    assert_eq!(s.dialog.take().unwrap().title, "Заготовки");

    let hit = s.presets_hit_rect().unwrap();
    assert_eq!(hit.y, 0);
    assert!(!s.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: s.layout.area.x + 2,
        row: 0,
        modifiers: M::NONE,
    }));
    assert!(s.dialog.is_none());
    assert!(s.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: hit.x + 1,
        row: hit.y,
        modifiers: M::NONE,
    }));
    assert_eq!(s.dialog.take().unwrap().title, "Заготовки");

    assert!(s.key(KeyEvent::new(K::Char('Э'), M::SHIFT), &km, None));
    assert!(s.prefix);
    assert_eq!(s.status, "Заготовки · буква · Esc отмена");
    assert!(s.key(KeyEvent::new(K::Esc, M::NONE), &km, None));
    assert!(!s.prefix && s.status.is_empty());

    assert!(s.key(KeyEvent::new(K::Char('Э'), M::NONE), &km, None));
    assert!(s.key(KeyEvent::new(K::Char('а'), M::NONE), &km, None));
    assert_eq!(
        s.status,
        "Заготовка «Проверь изменения»: auth-retry — вставлено"
    );
    assert!(!s.status.contains("->") && !s.status.starts_with('"'));

    s.place(b, 1, false);
    s.layout.rail = false;
    assert!(s.key(KeyEvent::new(K::Char('"'), M::NONE), &km, None));
    assert!(s.key(KeyEvent::new(K::Char('f'), M::NONE), &km, None));
    assert_eq!(
        s.status,
        "Заготовка «Проверь изменения»: search — пропущено (оболочка)"
    );

    let combined_ru = preset_dispatch_status(
        true,
        "Проверь изменения",
        &[
            ("auth-retry", PresetOutcome::Inserted),
            ("search", PresetOutcome::SkippedShell),
        ],
    );
    assert_eq!(
        combined_ru,
        "Заготовка «Проверь изменения»: auth-retry — вставлено · search — пропущено (оболочка)"
    );
    assert!("[Пульт] | Агент - ".width() + combined_ru.width() <= 120);

    s.ru = false;
    let en_hit = s.presets_hit_rect().unwrap();
    assert!(s.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: en_hit.x + 3,
        row: en_hit.y,
        modifiers: M::NONE,
    }));
    assert_eq!(s.dialog.take().unwrap().title, "Presets");
    let combined_en = preset_dispatch_status(
        false,
        "Review changes",
        &[
            ("auth-retry", PresetOutcome::Inserted),
            ("search", PresetOutcome::SkippedShell),
        ],
    );
    assert_eq!(
        combined_en,
        "Preset \"Review changes\": auth-retry — inserted · search — skipped (shell)"
    );
    assert!("[Desk] | Agent - ".width() + combined_en.width() <= 120);
}
