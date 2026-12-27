#![deny(unsafe_code)]
use super::super::agents_stage::layout::{Axis, Preset};
use super::*;
use crate::commands::tree::tui::theme::PaletteName;
use AttentionState::*;
use ratatui_crossterm::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};

#[test]
fn grid_review_ink_and_paused_desktop_match_semantic_roles() {
    use super::super::{Screen, WorkspaceApp};
    let tmp = tempfile::tempdir().unwrap();
    for grid in [true, false] {
        let mut app = WorkspaceApp::new(Screen::Agents, None, tmp.path().into(), None, true);
        app.lang = UiLang::Ru;
        app.theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
        vis1b_pult_frames::populate(&mut app, grid, false);
        let mut b = Buffer::empty(Rect::new(0, 0, 120, 36));
        vis1b_pult_frames::backdrop(&mut app, &mut b, !grid);
        app.draw_chrome(Rect::new(0, 0, 120, app.chrome_height_for(120)), &mut b);
        if grid {
            let y = (0..36).find(|y| b[(2, *y)].symbol() == "✓").unwrap();
            for x in [0, 2] {
                assert_eq!(b[(x, y)].symbol(), if x == 0 { "▌" } else { "✓" });
                assert_eq!(Some(b[(x, y)].fg), app.theme.role_fg(Role::Success).fg);
                assert_ne!(Some(b[(x, y)].fg), app.theme.role_fg(Role::Love).fg);
            }
        } else {
            let text: String = b.content.iter().map(|c| c.symbol()).collect();
            assert!(text.contains("с 14:20"));
            assert!(text.contains("‖ автоматизации на паузе"));
            assert!(text.contains("контекст 38%"));
            assert!(text.contains("АВТОНОМНО"));
        }
    }
}

fn test_rows(n: usize) -> Vec<AgentStatusRecord> {
    let mut engine = StatusEngine::default();
    engine.register(
        PaneOwner {
            id: "test".into(),
            workspace: WorkspaceRef {
                host: "local".into(),
                worktree_id: "work".into(),
            },
            provider: Some(Tier1Agent::OpenCode),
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
            r.owner.id = format!("agent{i}").into();
            r.attention_state = Working;
            r.state_started_ms = 0;
            r.unseen = true;
            r
        })
        .collect()
}

fn render_text(s: &mut Pult, r: &[AgentStatusRecord], w: u16, t: Tier, l: UiLang) -> String {
    let a = Rect::new(0, 0, w, if w >= 120 { 36 } else { 24 });
    let mut buf = Buffer::empty(a);
    s.render(&mut buf, a, &Theme::new(PaletteName::RosePine, t), l, r);
    let text = buf
        .content
        .chunks(w as usize)
        .map(|line| line.iter().map(|c| c.symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n");
    if t == Tier::T0 && l == UiLang::En {
        assert!(text.is_ascii(), "{text}");
    }
    text
}

#[test]
fn english_desk_labels_and_toggle_hit_width() {
    let r = test_rows(1);
    let mut p = Pult::default();
    p.stage.sync(&r);
    let id = SetMember::agent(&r[0]);
    p.stage.sessions.get_mut(&id).unwrap().hosted = true;
    p.stage.sessions.get_mut(&id).unwrap().title = "auth-retry".into();
    let mut term = vibe_agents::term::Terminal::new(40, 10, 10);
    term.feed(b"ready");
    p.stage.sessions.get_mut(&id).unwrap().terminal =
        Some(std::sync::Arc::new(std::sync::Mutex::new(term)));
    p.stage.place(id, 1, false);

    let t3_desk = render_text(&mut p, &r, 120, Tier::T3, UiLang::En);
    assert!(
        t3_desk.contains("Desk | Agent") && t3_desk.contains("auth-retry · opencode"),
        "{t3_desk}"
    );
    assert!(
        t3_desk.contains("Enter — enter agent · 1 2 3 — answer from Desk · Ctrl+] — to Desk"),
        "{t3_desk}"
    );
    assert!(
        !t3_desk.contains("Pult") && !t3_desk.contains("Console"),
        "{t3_desk}"
    );
    assert_eq!(
        p.stage.layout.toggle.width,
        "Desk · Agent".chars().count() as u16
    );

    let t0_desk = render_text(&mut p, &r, 120, Tier::T0, UiLang::En);
    assert!(
        t0_desk.contains("[Desk] | Agent") && t0_desk.contains("auth-retry - opencode"),
        "{t0_desk}"
    );
    assert!(
        t0_desk.contains("Enter - enter agent - 1 2 3 - answer from Desk - Ctrl+] - to Desk"),
        "{t0_desk}"
    );
    assert!(
        !t0_desk.contains("Pult") && !t0_desk.contains("Console"),
        "{t0_desk}"
    );
    assert_eq!(p.stage.layout.toggle.width, "[Desk] | Agent".len() as u16);

    // Clicking Desk · Agent toggles into Agent mode using the Desk hit-box width.
    let toggle = p.stage.layout.toggle;
    assert!(p.stage.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: toggle.x + 2,
        row: toggle.y,
        modifiers: M::NONE,
    }));
    assert!(p.stage.agent);

    p.stage.layout.zoom(false);
    let t3_agent = render_text(&mut p, &r, 120, Tier::T3, UiLang::En);
    assert!(
        t3_agent.contains("Zoomed · Agent · Ctrl+] to Desk")
            && t3_agent.contains("Ctrl+] — to Desk")
            && !t3_agent.contains("Pult")
            && !t3_agent.contains("Console"),
        "{t3_agent}"
    );
    let t0_agent = render_text(&mut p, &r, 120, Tier::T0, UiLang::En);
    assert!(
        t0_agent.contains("Zoomed - Agent - Ctrl+] to Desk")
            && t0_agent.contains("Desk | [Agent]")
            && !t0_agent.contains("Pult")
            && !t0_agent.contains("Console"),
        "{t0_agent}"
    );
}

#[test]
fn pass_all_single_line_header_and_footer_without_ctrl_bracket() {
    let r = test_rows(1);
    let mut p = Pult::default();
    p.stage.sync(&r);
    let id = SetMember::agent(&r[0]);
    let mut term = vibe_agents::term::Terminal::new(80, 22, 10);
    term.feed(
        b"\x1b[?1049h project   OFFLINE o - F1 Search - ? Help\r\n1 |2 3 4 5 |6 Tree 7 8 |9 |0",
    );
    let sess = p.stage.sessions.get_mut(&id).unwrap();
    sess.hosted = true;
    sess.title = "nested".into();
    sess.terminal = Some(std::sync::Arc::new(std::sync::Mutex::new(term)));
    p.stage.place(id, 1, true);
    p.stage.pass_all = true;

    for (lang, tier, hdr, foot) in [
        (
            UiLang::Ru,
            Tier::T3,
            "Агент · Проброс · F12 — вернуть внешний",
            "Пульт · Агент · Проброс · F12 — вернуть внешний",
        ),
        (
            UiLang::Ru,
            Tier::T0,
            "Агент - Проброс - F12 - вернуть внешний",
            "Пульт | [Агент] - Проброс - F12 - вернуть внешний",
        ),
        (
            UiLang::En,
            Tier::T3,
            "Agent · Pass-through · F12 to unlock",
            "Desk · Agent · Pass-through · F12 to unlock",
        ),
        (
            UiLang::En,
            Tier::T0,
            "Agent - Pass-through - F12 to unlock",
            "Desk | [Agent] - Pass-through - F12 to unlock",
        ),
    ] {
        let f = render_text(&mut p, &r, 120, tier, lang);
        assert!(f.contains(hdr), "missing {hdr} in:\n{f}");
        assert!(
            f.lines().last().unwrap().trim_end() == foot,
            "status wrapped or mismatched:\n{f}"
        );
        assert!(
            !f.contains("Ctrl+]"),
            "Pass-All must never display Ctrl+] exit hint:\n{f}"
        );
        assert_eq!(
            p.stage.rail_height, 35,
            "Pass-All status must stay single-line"
        );
    }
}

#[test]
fn stage_pane_header_renders_l2_in_focus_and_split_layouts() {
    let r = test_rows(2);
    let mut p = Pult::default();
    p.stage.sync(&r);
    let id0 = SetMember::agent(&r[0]);
    let id1 = SetMember::agent(&r[1]);
    let mut inner = vibe_agents::term::Terminal::new(80, 22, 10);
    inner.feed(
        b"\x1b[?1049h project   OFFLINE o - F1 Search - ? Help\r\n1 |2 3 4 5 |6 Tree 7 8 |9 |0",
    );
    let s0 = p.stage.sessions.get_mut(&id0).unwrap();
    s0.hosted = true;
    s0.title = "nested".into();
    s0.terminal = Some(std::sync::Arc::new(std::sync::Mutex::new(inner)));
    let s1 = p.stage.sessions.get_mut(&id1).unwrap();
    s1.hosted = true;
    s1.title = "search".into();

    p.stage.place(id0.clone(), 1, false);
    p.stage.layout.rail = false;
    let focus_frame = render_text(&mut p, &r, 120, Tier::T3, UiLang::En);
    assert!(focus_frame.contains(">1 L2 · nested"), "{focus_frame}");

    p.stage.layout.preset(Preset::Pair(Some(Axis::Across)));
    p.stage.place(id1, 2, false);
    p.stage.layout.focus(1);
    p.stage.layout.rail = false;
    let split_frame = render_text(&mut p, &r, 120, Tier::T3, UiLang::En);
    assert!(
        split_frame.contains(">1 L2 · nested") && split_frame.contains(" 2 · search"),
        "{split_frame}"
    );

    // Explicit host depth >= 2 tags all Stage pane headers in that nested instance.
    p.depth = 2;
    let host_l2 = render_text(&mut p, &r, 120, Tier::T3, UiLang::En);
    assert!(
        host_l2.contains(">1 L2 · nested") && host_l2.contains(" 2 L2 · search"),
        "{host_l2}"
    );
}

#[test]
fn composer_keeps_rail_footer_non_overlapping_stage_modal_and_localized_copy() {
    let mut r = test_rows(2);
    r[0].attention_state = Working;
    r[1].attention_state = Review;
    r[1].state_started_ms = 2_000;
    let mut p = Pult::default();
    p.now_ms = 90_000;
    p.stage.sync(&r);
    let id0 = SetMember::agent(&r[0]);
    let id1 = SetMember::agent(&r[1]);
    p.stage.sessions.get_mut(&id0).unwrap().hosted = true;
    p.stage.sessions.get_mut(&id0).unwrap().title = "auth-retry".into();
    p.stage.sessions.get_mut(&id0).unwrap().delivery_notice = "вставлено, не отправлено".into();
    p.stage.sessions.get_mut(&id0).unwrap().queue = vec!["src/main.rs".into()];
    p.stage.sessions.get_mut(&id1).unwrap().hosted = true;
    p.stage.sessions.get_mut(&id1).unwrap().title = "docs".into();
    p.stage.place(id0.clone(), 1, false);
    p.stage.layout.rail = false;

    // Verify withheld pane header keeps >1 · prefix before and during composer.
    let withheld = render_text(&mut p, &r, 120, Tier::T3, UiLang::Ru);
    assert!(
        withheld.contains(">1 · вставлено, не отправлено · auth-retry"),
        "{withheld}"
    );

    p.stage.compose(Some((
        String::new(),
        "guide.md:3\n```md\nCheck the retry path.\n```".into(),
    )));
    // 60-byte total message body -> "60 Б из 32 КБ".
    let quote_overhead = p.stage.message.as_ref().unwrap().body().len();
    assert!(quote_overhead < 60, "{quote_overhead}");
    p.stage.message.as_mut().unwrap().draft = "x".repeat(60 - quote_overhead);
    assert_eq!(p.stage.message.as_ref().unwrap().body().len(), 60);

    let ru_t3 = render_text(&mut p, &r, 120, Tier::T3, UiLang::Ru);
    // A7.1: rail footer stays visible while composer is open.
    assert!(
        ru_t3.contains("* Закрепить s Подборки f Завершённые"),
        "{ru_t3}"
    );
    // A7.2: bottom line has delivery-consistent composer keys only, never Enter — войти в агента / 1 2 3.
    let last_ru = ru_t3.lines().last().unwrap();
    assert!(
        last_ru.contains("F2 / Ctrl+Enter Вставить в ввод · F5 кому · F6 Карман · Esc закрыть")
            && !ru_t3.contains("Enter — войти в агента"),
        "{ru_t3}"
    );
    // A7.3: delivery_notice appears in pane header (>1 · ...) AND inside composer box.
    assert!(
        ru_t3.matches("вставлено, не отправлено").count() >= 2,
        "{ru_t3}"
    );
    // A7.4: rail card "docs opencode 1:28" remains visible above the M5 composer modal and borders are intact.
    assert!(ru_t3.contains("docs opencode 1:28"), "{ru_t3}");
    assert!(
        ru_t3.contains('╭') && ru_t3.contains('╰') && ru_t3.contains('╯'),
        "missing rounded composer modal border:\n{ru_t3}"
    );
    // B5 & B15: 60 Б из 32 КБ and intact quote card content.
    assert!(ru_t3.contains("Размер: 60 Б из 32 КБ"), "{ru_t3}");
    assert!(
        ru_t3.contains("guide.md:3") && ru_t3.contains("Check the retry path."),
        "{ru_t3}"
    );

    // B14: T0 RU renders Shift+Вверх/Вниз and Delete - убрать (never Shift+^v).
    let ru_t0 = render_text(&mut p, &r, 120, Tier::T0, UiLang::Ru);
    assert!(
        ru_t0.contains("Delete - убрать")
            && ru_t0.contains("Shift+Вверх/Вниз")
            && !ru_t0.contains("Shift+^v"),
        "{ru_t0}"
    );

    // B5: 40 KiB renders "40,0 КБ из 32 КБ" in RU and "40.0 KB of 32 KB" in EN, plus EN rail footer & keys.
    p.stage.message.as_mut().unwrap().quote = None;
    p.stage.message.as_mut().unwrap().draft = "x".repeat(40 * 1024);
    let large_ru = render_text(&mut p, &r, 120, Tier::T3, UiLang::Ru);
    assert!(large_ru.contains("Размер: 40,0 КБ из 32 КБ"), "{large_ru}");

    p.stage.sessions.get_mut(&id0).unwrap().delivery_notice = "inserted, not sent".into();
    let large_en = render_text(&mut p, &r, 120, Tier::T3, UiLang::En);
    assert!(large_en.contains("Size: 40.0 KB of 32 KB"), "{large_en}");
    assert!(large_en.contains("* Pin  s Sets  f Finished"), "{large_en}");
    assert!(
        large_en
            .lines()
            .last()
            .unwrap()
            .contains("Desk · Agent · F2 / Ctrl+Enter Insert · F5 to · F6 Pocket · Esc close"),
        "{large_en}"
    );
}

#[test]
fn pult_col0_hints_shift_target_right_without_hiding_chars() {
    let r = test_rows(1);
    let mut p = Pult::default();
    p.stage.sync(&r);
    let id = SetMember::agent(&r[0]);
    let mut term = vibe_agents::term::Terminal::new(60, 22, 10);
    term.feed(b"src/main.rs:88:5\r\n    https://example.org/guide");
    let sess = p.stage.sessions.get_mut(&id).unwrap();
    sess.hosted = true;
    sess.title = "worker".into();
    sess.terminal = Some(std::sync::Arc::new(std::sync::Mutex::new(term)));
    p.stage.place(id.clone(), 1, false);
    p.stage.layout.rail = false;

    let _ = render_text(&mut p, &r, 120, Tier::T3, UiLang::Ru);
    let mut hints = p.stage.hints.take().unwrap_or_default();
    hints.hits = p.stage.hits(true);
    p.stage.hints = Some(hints);
    let ru = render_text(&mut p, &r, 120, Tier::T3, UiLang::Ru);
    assert!(ru.contains("аrc/main.rs:88:5"), "{ru}");
    assert!(ru.contains("    бttps://example.org/guide"), "{ru}");

    p.stage.hints = None;
    let mut many = vibe_agents::term::Terminal::new(60, 22, 10);
    for i in 0..16 {
        many.feed(format!("https://a.org/search/{i} https://b.org/{i}\r\n").as_bytes());
    }
    p.stage.sessions.get_mut(&id).unwrap().terminal =
        Some(std::sync::Arc::new(std::sync::Mutex::new(many)));
    let _ = render_text(&mut p, &r, 120, Tier::T3, UiLang::Ru);
    let mut hints = p.stage.hints.take().unwrap_or_default();
    hints.hits = p.stage.hits(true);
    p.stage.hints = Some(hints);
    let overflow = render_text(&mut p, &r, 120, Tier::T3, UiLang::Ru);
    assert!(
        overflow.contains("ааtps://a.org/search/0 абtps://b.org/0"),
        "{overflow}"
    );
}

#[test]
fn pult_unc_and_link_popups_render_localized_rows_and_status_bar() {
    let r = test_rows(1);
    let mut p = Pult::default();
    p.stage.sync(&r);
    p.stage.settings.load_link_preview = false;
    let id = SetMember::agent(&r[0]);
    let mut term = vibe_agents::term::Terminal::new(60, 14, 10);
    term.feed(b"src/main.rs:88:5\r\nhttps://example.org/guide");
    let sess = p.stage.sessions.get_mut(&id).unwrap();
    sess.hosted = true;
    sess.title = "links".into();
    sess.terminal = Some(std::sync::Arc::new(std::sync::Mutex::new(term)));
    p.stage.place(id, 1, false);
    p.stage.layout.rail = false;

    let _ = render_text(&mut p, &r, 120, Tier::T3, UiLang::Ru);
    let hits = p.stage.hits(false);
    assert_eq!(hits.len(), 2);

    let mut unc_hit = hits[0].clone();
    unc_hit.raw = r"\\server\share\main.rs".into();
    p.stage.link = Some(unc_hit);
    p.stage.link_popup = true;
    p.stage.unc = true;
    let ru_unc = render_text(&mut p, &r, 120, Tier::T3, UiLang::Ru);
    assert!(
        ru_unc.contains("Открыть сетевой путь?")
            && ru_unc.contains(r"\\server\share\main.rs")
            && ru_unc.contains("окно links")
            && ru_unc.contains("▸ Отмена"),
        "{ru_unc}"
    );
    let en_unc = render_text(&mut p, &r, 120, Tier::T3, UiLang::En);
    assert!(
        en_unc.contains("Open network path?") && en_unc.contains("▸ Cancel"),
        "{en_unc}"
    );
    p.stage.link = Some(hits[0].clone());
    p.stage.unc = false;
    p.stage.link_popup = true;
    let ru_file = render_text(&mut p, &r, 120, Tier::T3, UiLang::Ru);
    assert!(
        ru_file.contains("Ф Показать в Файлах (2)")
            && ru_file.contains("Ж История строки в Журнале (4)"),
        "{ru_file}"
    );
    assert!(
        ru_file.lines().last().unwrap().contains("Enter — открыть"),
        "{ru_file}"
    );
    let en_file = render_text(&mut p, &r, 120, Tier::T3, UiLang::En);
    assert!(
        en_file.contains("A Show in Files (2)") && en_file.contains("; Line history in Log (4)"),
        "{en_file}"
    );
    assert!(
        en_file.lines().last().unwrap().contains("Enter open"),
        "{en_file}"
    );

    p.stage.link = Some(hits[1].clone());
    p.stage.link_popup = true;
    let ru_web = render_text(&mut p, &r, 120, Tier::T3, UiLang::Ru);
    assert!(ru_web.contains("С Копировать адрес"), "{ru_web}");
    assert!(
        !ru_web.lines().last().unwrap().trim().is_empty(),
        "{ru_web}"
    );
    let en_web = render_text(&mut p, &r, 120, Tier::T3, UiLang::En);
    assert!(en_web.contains("C Copy address"), "{en_web}");
    assert!(
        !en_web.lines().last().unwrap().trim().is_empty(),
        "{en_web}"
    );
}

#[test]
fn clicking_top_strip_presets_span_opens_presets_modal_across_layouts() {
    let r = test_rows(2);
    let mut p = Pult::default();
    p.stage.sync(&r);
    let id0 = SetMember::agent(&r[0]);
    let id1 = SetMember::agent(&r[1]);
    p.stage.sessions.get_mut(&id0).unwrap().hosted = true;
    p.stage.sessions.get_mut(&id1).unwrap().hosted = true;
    p.stage.place(id0, 1, false);
    p.stage.place(id1, 2, false);
    p.stage.layout.rail = false;

    let area = Rect::new(0, 0, 120, 36);
    for (preset, zoomed, lang, tier, title) in [
        (Preset::Focus, false, UiLang::Ru, Tier::T3, "Заготовки"),
        (
            Preset::Pair(Some(Axis::Across)),
            false,
            UiLang::Ru,
            Tier::T0,
            "Заготовки",
        ),
        (Preset::Grid(4), false, UiLang::En, Tier::T3, "Presets"),
        (Preset::Custom, true, UiLang::En, Tier::T0, "Presets"),
    ] {
        p.stage.dialog = None;
        if p.stage.layout.zoomed() {
            p.stage.layout.zoom(true);
        }
        p.stage.layout.preset(preset);
        if zoomed {
            p.stage.layout.zoom(false);
        }
        let mut buf = Buffer::empty(area);
        p.render(
            &mut buf,
            area,
            &Theme::new(PaletteName::RosePine, tier),
            lang,
            &r,
        );
        let hit = p.stage.presets_hit_rect().expect("top-strip presets rect");
        let rendered: String = (hit.x..hit.right())
            .map(|x| buf[(x, hit.y)].symbol())
            .collect();
        assert_eq!(rendered, title);
        assert_eq!(buf[(hit.x - 1, hit.y)].symbol(), " ");
        if hit.right() < area.right() {
            assert_eq!(buf[(hit.right(), hit.y)].symbol(), " ");
        }
        assert!(p.stage.mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: hit.right() - 1,
            row: hit.y,
            modifiers: M::NONE,
        }));
        assert_eq!(
            p.stage.dialog.as_ref().map(|d| d.title.as_str()),
            Some(title)
        );
    }
}

#[test]
fn pause_above_workspace() {
    let mut p = Pult::default();
    p.stage.paused = Some("pressure".into());
    let text = render_text(&mut p, &test_rows(1), 120, Tier::T3, UiLang::Ru);
    assert!(
        text.lines()
            .next()
            .unwrap()
            .contains("‖  Автоматизации на паузе")
    );
    assert!(text.contains("‖ автоматизации на паузе"));
}

#[test]
fn quit_and_resume_over_live_desk() {
    let mut p = Pult::default();
    let r = test_rows(1);
    p.stage.sync(&r);
    p.stage.ru = true;
    p.stage.quit_prompt();
    let text = render_text(&mut p, &r, 64, Tier::T3, UiLang::Ru);
    assert!(
        text.contains("⚠ Выйти и остановить агентов?")
            && text.contains("▸ Отмена")
            && text.contains("Выйти и остановить ")
            && text.contains("Esc — отмена"),
        "{text}"
    );
    p.stage.modal(KeyEvent::new(K::Enter, M::NONE), false);
    assert!(p.stage.dialog.is_none() && p.stage.requests.is_empty());
    p.stage.paused = Some("pressure".into());
    p.stage.paused_pending = 3;
    p.stage.action("resume", None);
    let text = render_text(&mut p, &r, 64, Tier::T3, UiLang::Ru);
    assert!(
        text.contains("‖ Возобновить автоматизации?")
            && text.contains("▸ Да")
            && text.contains("высокая нагрузка"),
        "{text}"
    );
}
