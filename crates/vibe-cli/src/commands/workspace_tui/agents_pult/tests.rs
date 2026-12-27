#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A08-pult-and-sets#rail");
use super::*;
use crate::commands::tree::tui::theme::PaletteName;
use AttentionState::*;
use PultAction as A;
pub(super) fn rows(n: usize) -> Vec<AgentStatusRecord> {
    let mut engine = StatusEngine::default();
    engine.register(
        PaneOwner {
            id: "test".into(),
            workspace: WorkspaceRef {
                host: "local".into(),
                worktree_id: "work".into(),
            },
            provider: Some(Tier1Agent::Qwen),
            pid: None,
            session_id: None,
            launch_token: "test".into(),
            structured: false,
            local: true,
        },
        1,
    );
    let template = engine.snapshot().rows.remove(0);
    (0..n)
        .map(|i| {
            let mut r = template.clone();
            r.owner.id = format!("item{i}").into();
            r.attention_state = [Failed, Asking, Review, Unknown, Exited]
                .get(i)
                .copied()
                .unwrap_or(Working);
            r.state_started_ms = i as u64;
            r.outcome = (i == 0).then_some(TurnOutcome::Interruption);
            r.unseen = false;
            r
        })
        .collect()
}
fn frame(s: &mut Pult, r: &[AgentStatusRecord], w: u16, t: Tier, l: UiLang) -> String {
    let a = Rect::new(0, 0, w, if w == 120 { 36 } else { 24 });
    let mut buf = Buffer::empty(a);
    s.render(&mut buf, a, &Theme::new(PaletteName::RosePine, t), l, r);
    let text = buf
        .content
        .chunks(w as usize)
        .map(|line| line.iter().map(|c| c.symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n");
    if t == Tier::T0 && l == UiLang::En {
        assert!(text.is_ascii())
    }
    text
}
fn key(s: &mut Pult, r: &[AgentStatusRecord], k: K) -> A {
    s.key(KeyEvent::new(k, M::NONE), r)
}
#[test]
fn stage_shows_provider_without_worktree() {
    let mut r = rows(1);
    r[0].owner.provider = Some(Tier1Agent::Hermes);
    r[0].owner.workspace.worktree_id = "vibevm".into();
    let f = frame(&mut Pult::default(), &r, 120, Tier::T3, UiLang::En);
    assert!(
        f.lines().any(|line| line.trim_end().ends_with("│ Hermes")),
        "{f}"
    );
    assert!(!f.contains("· vibevm"), "{f}");
}
#[test]
fn group_order_interrupt_and_density() {
    let r = rows(6);
    for w in [64, 120] {
        for t in [Tier::T0, Tier::T3] {
            for l in [UiLang::En, UiLang::Ru] {
                let mut s = Pult::default();
                let f = frame(&mut s, &r, w, t, l);
                let ru = l == UiLang::Ru;
                let labels = if ru {
                    [
                        "ЖДУТ ВАС",
                        "item1",
                        "прерван",
                        "ГОТОВ К ПРОВЕРКЕ",
                        "РАБОТАЮТ",
                        "НЕИЗВЕСТНО 1",
                        "? item3",
                        if t == Tier::T0 {
                            "+ ЗАВЕРШЕНЫ 1"
                        } else {
                            "▸ ЗАВЕРШЕНЫ 1"
                        },
                    ]
                } else {
                    [
                        "WAITING FOR YOU",
                        "item1",
                        "interrupted",
                        "READY FOR REVIEW",
                        "WORKING",
                        "UNKNOWN 1",
                        "? item3",
                        if t == Tier::T0 {
                            "+ FINISHED 1"
                        } else {
                            "▸ FINISHED 1"
                        },
                    ]
                };
                let mut text = f.as_str();
                for label in labels {
                    text = text
                        .split_once(label)
                        .unwrap_or_else(|| panic!("missing {label} in {f}"))
                        .1
                }
                assert!(!f.contains("item4"));
                assert!(!f.contains('●'));
                assert_eq!(
                    key(&mut s, &r, K::Enter),
                    A::EnterForeground("item1".into())
                );
                assert_eq!(key(&mut s, &r, K::Char('p')), A::Checked("item1".into()));
            }
        }
    }
}
#[test]
fn russian_overflow_plural() {
    for (n, verb) in [
        (1, "ждёт"),
        (2, "ждут"),
        (5, "ждут"),
        (11, "ждут"),
        (21, "ждёт"),
    ] {
        let mut r = rows(100);
        for (idx, row) in r.iter_mut().enumerate() {
            row.attention_state = if idx < n { Asking } else { Working };
        }
        let mut s = Pult::default();
        frame(&mut s, &r, 120, Tier::T3, UiLang::Ru);
        key(&mut s, &r, K::End);
        let text = frame(&mut s, &r, 120, Tier::T3, UiLang::Ru);
        assert!(text.contains(&format!("▲ выше: {n} {verb}")), "{text}");
    }
}
#[test]
fn overflow_warns_and_sticks() {
    let r = rows(200);
    for w in [64, 120] {
        let mut s = Pult::default();
        let f = frame(&mut s, &r, w, Tier::T3, UiLang::Ru);
        assert!(f.contains("/ найти агента") && f.contains('▬'));
        key(&mut s, &r, K::End);
        let f = frame(&mut s, &r, w, Tier::T3, UiLang::Ru);
        assert!(
            f.contains("▲ выше: 2 ждут") && f.contains("РАБОТАЮТ") && f.contains("item3"),
            "{f}"
        );
        key(&mut s, &r, K::Home);
        assert!(!frame(&mut s, &r, w, Tier::T0, UiLang::En).contains("above:"))
    }
}
#[test]
fn folded_search_and_intersecting_chips() {
    let r = rows(4);
    let mut s = Pult::default();
    let m = SetMember::agent(&r[1]);
    s.info.insert(
        m.clone(),
        CardInfo {
            name: "Cafe\u{301}-한글".into(),
            repo: "core".into(),
            status: "active".into(),
            pr: "merged".into(),
            ..Default::default()
        },
    );
    s.sets.add(PINNED, m).unwrap();
    key(&mut s, &r, K::Char('/'));
    for c in "pr:mer".chars() {
        key(&mut s, &r, K::Char(c));
    }
    key(&mut s, &r, K::Tab);
    assert!(frame(&mut s, &r, 120, Tier::T3, UiLang::En).contains("[pr:merged]"));
    s.query.push_str("CAFÉ-한글 repo:core статус:active");
    assert_eq!(s.project(&r).total, 1);
    s.query.push_str(" status:open");
    assert_eq!(s.project(&r).total, 1);
    s.query.push_str(" missing");
    assert_eq!(s.project(&r).total, 0);
    key(&mut s, &r, K::Esc);
    assert_eq!(s.project(&r).total, 4)
}
#[test]
fn selector_and_inner_escape() {
    let r = rows(5);
    let mut s = Pult::default();
    key(&mut s, &r, K::Char('*'));
    let id = s.sets.create("Team").unwrap();
    s.sets.add(&id, SetMember::agent(&r[0])).unwrap();
    let f = frame(&mut s, &r, 120, Tier::T3, UiLang::Ru);
    assert!(f.contains("★ Закреплённые") && f.contains("★ TEAM") && !f.contains("ЖДУТ ВАС 0"));
    key(&mut s, &r, K::Char(']'));
    assert!(frame(&mut s, &r, 120, Tier::T3, UiLang::Ru).contains("Вне подборки: 1 ждёт"));
    key(&mut s, &r, K::Tab);
    assert_eq!(s.view, View::OnlySet(id));
    for k in [K::Char('s'), K::Char('n'), K::Esc] {
        key(&mut s, &r, k);
    }
    assert!(s.captures());
    key(&mut s, &r, K::Esc);
    assert!(!s.captures());
    assert_eq!(s.sets.sets().len(), 2)
}
#[test]
fn launch_copy_and_focus() {
    let mut s = Pult::default();
    for k in [K::Char('/'), K::F(2), K::Char('x')] {
        key(&mut s, &[], k);
    }
    for _ in 0..5 {
        key(&mut s, &[], K::Tab);
    }
    for _ in 0..4 {
        key(&mut s, &[], K::Right);
    }
    let f = frame(&mut s, &[], 120, Tier::T3, UiLang::Ru);
    assert!(f.contains("Модель: в настройках Hermes") && f.contains("F7 Команда"));
    assert!(frame(&mut s, &[], 64, Tier::T0, UiLang::Ru).contains("F7 Команда"));
    let A::CopyCommand(cmd) = key(&mut s, &[], K::F(7)) else {
        panic!()
    };
    assert!(cmd.starts_with("vibe agents new --agent hermes") && !cmd.contains("--model"));
    assert_eq!(
        s.key(KeyEvent::new(K::Char('k'), M::CONTROL), &[]),
        A::Unhandled
    );
    key(&mut s, &[], K::Esc);
    assert!(s.search);
    key(&mut s, &[], K::Esc);
    assert!(!s.captures());
    for modifier in [M::CONTROL, M::ALT] {
        key(&mut s, &[], K::F(2));
        key(&mut s, &[], K::Char('x'));
        s.new_dialog.as_mut().unwrap().preflight.insert(
            Tier1Agent::Claude,
            new_dialog::Preflight {
                ready: true,
                model_flag: true,
                detail: "ready".into(),
            },
        );
        let A::Launch { enter, .. } = s.key(KeyEvent::new(K::Enter, modifier), &[]) else {
            panic!()
        };
        assert_eq!(enter, modifier == M::ALT)
    }
}
#[test]
fn consent_cancel_and_readonly_batch() {
    use std::fs;
    let tmp = tempfile::TempDir::new().unwrap();
    let home = tmp.path();
    let state = home.join("state");
    let modal = || {
        consent_modal::ConsentModal::new(hooks::installer::plan_install(
            home,
            &state,
            &[Tier1Agent::Qwen],
        ))
    };
    let mut s = Pult::default();
    s.consent = Some(modal());
    let f = frame(&mut s, &[], 120, Tier::T3, UiLang::Ru);
    assert!(
        f.contains("QWEN_CODE_SYSTEM_SETTINGS_PATH")
            && f.contains("[x] qwen")
            && f.contains("hooks")
    );
    key(&mut s, &[], K::Char(' '));
    assert!(frame(&mut s, &[], 64, Tier::T0, UiLang::En).contains("[ ] qwen"));
    key(&mut s, &[], K::Esc);
    assert_eq!(fs::read_dir(home).unwrap().count(), 0);
    fs::create_dir(&state).unwrap();
    let path = state.join("qwen-settings.json");
    fs::write(&path, "{}").unwrap();
    let original = fs::metadata(&path).unwrap().permissions();
    let mut perms = original.clone();
    perms.set_readonly(true);
    fs::set_permissions(&path, perms).unwrap();
    s.consent = Some(modal());
    key(&mut s, &[], K::Tab);
    key(&mut s, &[], K::Enter);
    let f = frame(&mut s, &[], 120, Tier::T3, UiLang::En);
    let joined: String = f.lines().map(str::trim_end).collect();
    assert!(joined.contains("qwen-settings.json"), "{f}");
    assert!(
        f.contains("Retry") && f.contains("Dismiss") && f.contains("error"),
        "{f}"
    );
    fs::set_permissions(&path, original).unwrap();
    key(&mut s, &[], K::Char('r'));
    assert!(!frame(&mut s, &[], 120, Tier::T3, UiLang::En).contains("Retry"));
    assert!(fs::read_to_string(path).unwrap().contains("hooks"))
}

#[test]
fn mode_and_footer() {
    let mut p = Pult::default();
    let mut r = rows(8);
    r[3].attention_state = Working;
    p.stage.sync(&r);
    let id = SetMember::agent(&r[5]);
    p.stage.place(id, 1, false);
    p.stage.status = "Notice".into();
    let text = frame(&mut p, &r, 120, Tier::T0, UiLang::Ru);
    assert!(
        text.contains("[Пульт] | Агент - Notice")
            && text.contains("* Закрепить s Подборки f Завершённые")
            && !text.contains('?'),
        "{text}"
    );
    p.stage.layout.zoom(false);
    p.stage.agent = true;
    let text = frame(&mut p, &r, 120, Tier::T3, UiLang::Ru);
    assert!(
        text.contains("Развёрнуто · Агент · Ctrl+] — к пульту") && !text.contains("Z — вернуть"),
        "{text}"
    );
    p.stage.batch_prompt(true);
    let text = frame(&mut p, &r, 120, Tier::T0, UiLang::Ru);
    assert!(text.contains("Перезапустить демон? (остановит") && text.contains(">[Отмена]"));
}

#[test]
fn selection_and_placement_clear_new() {
    use super::super::{
        Screen, WorkspaceApp,
        agents_stage::{Request, menu::Item},
    };
    let mut app = WorkspaceApp::new(Screen::Agents, None, std::env::temp_dir(), None, true);
    let mut r = rows(1);
    r[0].owner.workspace.worktree_id = std::env::temp_dir().display().to_string();
    r[0].attention_state = Working;
    let id = SetMember::agent(&r[0]);
    let key = r[0].owner.id.clone();
    app.roster.fixture = true;
    app.roster.snapshot.rows = r.clone();
    app.roster.pult.stage.sync(&r);
    for route in ["rail", "search", "inbox", "recent", "slot"] {
        let p = &mut app.roster.pult;
        let st = &mut p.stage;
        st.requests.clear();
        let s = st.sessions.get_mut(&id).unwrap();
        s.new = true;
        s.hosted = true;
        match route {
            "rail" => {
                p.key(KeyEvent::new(K::Home, M::NONE), &r);
            }
            "recent" => st.perform(Item::Pick(id.clone())),
            "slot" => st.perform(Item::Place(id.clone(), 1)),
            _ => {
                app.roster.inbox_active = route == "inbox";
                let _ = app.focus_agent(key.clone(), route == "inbox");
            }
        }
        let st = &app.roster.pult.stage;
        assert!(!st.sessions[&id].new, "{route}");
        assert_eq!(
            st.requests
                .iter()
                .filter(|r| matches!(r,Request::Acknowledge(t) if t.0==id))
                .count(),
            1,
            "{route}"
        );
    }
}

#[test]
fn rail_deduplicates_name_and_launched_vibe_or_shell() {
    let mut r = rows(3);
    for (i, id) in ["local:0195uuid", "local:0195vibe", "local:0195nested"]
        .into_iter()
        .enumerate()
    {
        r[i].owner.id = id.into();
        r[i].owner.provider = Some(Tier1Agent::Claude);
        r[i].attention_state = Working;
    }
    let mut s = Pult::default();
    s.stage.sync(&r);
    let m0 = SetMember::agent(&r[0]);
    let m1 = SetMember::agent(&r[1]);
    let m2 = SetMember::agent(&r[2]);
    s.stage.sessions.get_mut(&m0).unwrap().hosted = true;
    s.stage.sessions.get_mut(&m0).unwrap().title = "claude".into();
    s.stage.sessions.get_mut(&m1).unwrap().hosted = true;
    s.stage.sessions.get_mut(&m1).unwrap().title = "vibe".into();
    let mut inner = vibe_agents::term::Terminal::new(80, 22, 10);
    inner.feed(
        b"\x1b[?1049h project   OFFLINE o - F1 Search - ? Help\r\n1 |2 3 4 5 |6 Tree 7 8 |9 |0",
    );
    let s2 = s.stage.sessions.get_mut(&m2).unwrap();
    s2.hosted = true;
    s2.title = "nested".into();
    s2.terminal = Some(std::sync::Arc::new(std::sync::Mutex::new(inner)));
    let f = frame(&mut s, &r, 120, Tier::T3, UiLang::En);
    assert!(
        f.contains("claude 0:00") && !f.contains("claude claude"),
        "{f}"
    );
    assert!(f.contains("vibe 0:00") && !f.contains("vibe claude"), "{f}");
    assert!(
        f.contains("nested 0:00") && !f.contains("nested claude"),
        "{f}"
    );
}

#[test]
fn narrow_rail_preserves_timers_and_shortens_kind_then_name() {
    let mut r = rows(2);
    for (i, (provider, started)) in [(Tier1Agent::OpenCode, 2000), (Tier1Agent::OpenCode, 0)]
        .into_iter()
        .enumerate()
    {
        r[i].owner.provider = Some(provider);
        r[i].attention_state = Working;
        r[i].unseen = true;
        r[i].state_started_ms = started;
    }
    let mut s = Pult::default();
    s.now_ms = 724_000;
    s.stage.sync(&r);
    let m0 = SetMember::agent(&r[0]);
    let m1 = SetMember::agent(&r[1]);
    s.stage.sessions.get_mut(&m0).unwrap().hosted = true;
    s.stage.sessions.get_mut(&m0).unwrap().title = "Search".into();
    s.stage.sessions.get_mut(&m1).unwrap().hosted = true;
    s.stage.sessions.get_mut(&m1).unwrap().title = "authentication-flow-worker".into();
    // 724s - 2s = 722s -> 12:02; 724s -> 12:04; also check 1:28 (88s).
    for (now, t0, t1) in [(90_000, "1:28", "1:30"), (724_000, "12:02", "12:04")] {
        s.now_ms = now;
        for tier in [Tier::T0, Tier::T3] {
            let f = frame(&mut s, &r, 64, tier, UiLang::En);
            assert!(f.contains(t0) && f.contains(t1), "cut timer in:\n{f}");
            // Search keeps full name while opencode is shortened/dropped before timer.
            assert!(f.contains("Search"), "{f}");
            assert!(!f.contains("opencode"), "kind must shorten first:\n{f}");
        }
    }
}

#[test]
fn unknown_group_visibility_navigation_and_collapse() {
    let mut r = rows(3);
    r[0].attention_state = Working;
    r[1].attention_state = Unknown;
    r[2].attention_state = Exited;
    for (lang, work, unk, fin, toggle) in [
        (UiLang::Ru, "РАБОТАЮТ 1", "НЕИЗВЕСТНО 1", "ЗАВЕРШЕНЫ 1", 'г'),
        (UiLang::En, "WORKING 1", "UNKNOWN 1", "FINISHED 1", 'u'),
    ] {
        let mut s = Pult::default();
        assert!(!s.unknown_collapsed);
        let f = frame(&mut s, &r, 120, Tier::T3, lang);
        let (_, rest) = f.split_once(work).unwrap();
        let (_, rest) = rest.split_once(unk).unwrap();
        assert!(rest.split_once("? item1").unwrap().1.contains(fin), "{f}");
        assert_eq!(s.selected(), Some(&SetMember::agent(&r[0])));
        key(&mut s, &r, K::Char('j'));
        assert_eq!(s.selected(), Some(&SetMember::agent(&r[1])));
        key(&mut s, &r, K::Char(toggle));
        let f = frame(&mut s, &r, 120, Tier::T3, lang);
        assert!(
            f.contains(&format!("▸ {unk}")) && !f.contains("? item1"),
            "{f}"
        );
        assert_eq!(s.selected(), Some(&SetMember::agent(&r[0])));
        key(&mut s, &r, K::Char(toggle));
        assert!(frame(&mut s, &r, 120, Tier::T3, lang).contains("? item1"));
        assert_eq!(s.selected(), Some(&SetMember::agent(&r[0])));
        key(&mut s, &r, K::Char('j'));
        assert_eq!(s.selected(), Some(&SetMember::agent(&r[1])));
        key(&mut s, &r, K::Char('k'));
        assert_eq!(s.selected(), Some(&SetMember::agent(&r[0])));
    }
    let mut s = Pult::default();
    // When count of Unknown is 0, group header is completely hidden.
    r[1].attention_state = Working;
    for lang in [UiLang::Ru, UiLang::En] {
        let f = frame(&mut s, &r, 120, Tier::T3, lang);
        assert!(
            !f.contains("НЕИЗВЕСТНО") && !f.contains("UNKNOWN"),
            "empty unknown group must stay hidden:\n{f}"
        );
    }
}

#[test]
fn t0_spinner_cycles_without_double_star() {
    let mut r = rows(1);
    r[0].attention_state = Working;
    r[0].unseen = true;
    let mut s = Pult::default();
    for (step, expected) in [(0, "-* "), (250, "\\* "), (500, "|* "), (750, "/* ")] {
        s.now_ms = step;
        let f = frame(&mut s, &r, 120, Tier::T0, UiLang::En);
        assert!(f.contains(expected), "missing {expected:?} at {step}:\n{f}");
        assert!(!f.contains("**"), "double star at {step}:\n{f}");
    }
}

#[test]
fn width_sweep() {
    use super::super::{Screen, WorkspaceApp};
    let r = rows(1);
    for w in [80, 100, 120] {
        for (l, desk, inbox, restart) in [
            (UiLang::Ru, "Пульт", "Входящие", "Перезапустить демон"),
            (UiLang::En, "Desk", "Inbox", "Restart daemon"),
        ] {
            for t in [Tier::T0, Tier::T3] {
                let ascii = t == Tier::T0;
                let mut app =
                    WorkspaceApp::new(Screen::Agents, None, std::env::temp_dir(), None, true);
                app.theme = Theme::new(PaletteName::RosePine, t);
                app.lang = l;
                app.roster.fixture = true;
                app.roster.snapshot.rows = r.clone();
                app.roster.pult.stage.sync(&r);
                app.roster
                    .pult
                    .stage
                    .place(SetMember::agent(&r[0]), 1, false);
                for agent in [false, true] {
                    app.roster.pult.stage.agent = agent;
                    let mut buf = Buffer::empty(Rect::new(0, 0, w, 3));
                    app.draw_chrome(buf.area, &mut buf);
                    let strip = buf
                        .content
                        .iter()
                        .skip(2 * w as usize)
                        .map(|c| c.symbol())
                        .collect::<String>();
                    let shift = if ascii { "Shift+" } else { "⇧" };
                    assert!(
                        strip.contains(&format!("{shift}1 {desk}"))
                            && strip.contains(&format!("{shift}2 {inbox}")),
                        "{strip}"
                    );
                    let dots = if ascii { "..." } else { "…" };
                    assert!(
                        !strip.contains(&restart[..4])
                            || strip.trim_end().ends_with(&format!("{restart}{dots}")),
                        "{strip}"
                    );
                    let p = &mut app.roster.pult;
                    p.stage.status = "Notice · ".repeat(40);
                    let text = frame(p, &r, w, t, l);
                    let last = text.lines().last().unwrap();
                    assert_eq!(
                        p.stage.rail_height as usize + 1,
                        text.lines().count(),
                        "{text}"
                    );
                    assert_eq!(last.matches("Ctrl+]").count(), usize::from(agent), "{text}");
                    assert!(last.trim_end().ends_with("Notice"), "{last}");
                    let clipped = panels::clip_status(&"界".repeat(150), w.into(), ascii);
                    assert!(
                        clipped.ends_with(dots)
                            && unicode_width::UnicodeWidthStr::width(clipped.as_str())
                                <= w as usize
                    );
                }
            }
        }
    }
}
