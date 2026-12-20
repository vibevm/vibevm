#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::ui::editor_chrome::ribbon::RibbonHit;
use search_everywhere::Category;
fn frame(app: &mut WorkspaceApp, w: u16, h: u16) -> String {
    let area = Rect::new(0, 0, w, h);
    let mut b = Buffer::empty(area);
    shell::draw(area, &mut b, app);
    b.content
        .chunks(w.into())
        .map(|r| r.iter().map(|c| c.symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}
fn click_all(app: &mut WorkspaceApp, w: u16, h: u16) {
    frame(app, w, h);
    let (x, y) = (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .find(|&(x, y)| chrome(app).ribbon.hit(x, y) == Some(RibbonHit::All))
        .unwrap();
    click(app, x, y, Mouse::Down(Left));
}
#[test]
fn ribbon_actions_execute_in_active_document() {
    for mouse in [false, true] {
        let (_dir, mut app) = fixture(true);
        app.lang = UiLang::Ru;
        if mouse {
            click_all(&mut app, 120, 36);
        } else {
            send(&mut app, K::F(9), M::NONE);
            send(&mut app, K::Char('q'), M::NONE);
        }
        assert_eq!(chrome(&app).ribbon.focus, RibbonFocus::Inactive);
        let state = &app.omni.search;
        assert!(state.is_open() && state.editor_context);
        assert_eq!(state.tabs[state.tab_idx], Some(Category::Action));
        let wide = frame(&mut app, 120, 36);
        assert!(
            wide.contains("поиск везде · сначала редактор") && wide.contains("Ctrl+Y · F9 Р Н"),
            "{wide}"
        );
        for ch in "курсив".chars() {
            send(&mut app, K::Char(ch), M::NONE);
        }
        let first = &app.omni.search.matches[0].item;
        assert_eq!(first.title, "Курсив");
        assert_eq!(
            first.catalog().unwrap().addr.to_string(),
            "action://vibe.markdown.editor/italic"
        );
        for (w, h) in [(120, 36), (64, 24)] {
            let text = frame(&mut app, w, h);
            let row = text.lines().find(|r| r.contains("Курсив")).unwrap();
            assert!(row.contains("Ctrl+I"), "{text}");
            assert_eq!(row.contains(" · F9 Р 2"), w == 120, "{text}");
        }
        let rev = app.file_edit.as_ref().unwrap().editor.revision();
        send(&mut app, K::Enter, M::NONE);
        assert!(!app.navigation_open());
        assert_ne!(app.file_edit.as_ref().unwrap().editor.revision(), rev);
    }
}
#[test]
fn global_search_from_editor_boosts_only_active_editor() {
    use ratatui_crossterm::crossterm::event::{KeyEventKind, ModifierKeyCode};
    for md in [true, false] {
        let (_dir, mut app) = fixture(md);
        for route in 0..4 {
            frame(&mut app, 120, 36);
            match route {
                0 => send(&mut app, K::F(1), M::NONE),
                1 => send(&mut app, K::Char('p'), M::CONTROL),
                2 => {
                    let (r, n) = chrome(&app).last_keybar_hits[0];
                    assert_eq!(n, 1);
                    click(&mut app, r.x, r.y, Mouse::Down(Left));
                }
                _ => {
                    for _ in 0..2 {
                        let k = K::Modifier(ModifierKeyCode::LeftShift);
                        send(&mut app, k, M::SHIFT);
                        let _ = shell::handle(
                            &Event::Key(KeyEvent::new_with_kind(k, M::NONE, KeyEventKind::Release)),
                            &mut app,
                        )
                        .unwrap();
                    }
                }
            }
            let state = &app.omni.search;
            assert!(state.is_open() && state.editor_context, "{route}");
            assert_eq!(state.tab_idx, 0);
            assert_eq!(
                state.matches[0].item.catalog().unwrap().addr.group(),
                if md {
                    "vibe.markdown.editor"
                } else {
                    "vibe.editor"
                }
            );
            let text = frame(&mut app, 120, 36);
            assert!(
                text.contains("Searching everywhere · editor first"),
                "{text}"
            );
            if md {
                for c in "heading".chars() {
                    send(&mut app, K::Char(c), M::NONE);
                }
                assert!(
                    app.omni
                        .search
                        .matches
                        .iter()
                        .any(|m| m.item.title == "Heading 2")
                );
            }
            send(&mut app, K::Esc, M::NONE);
        }
        app.file_edit = None;
        send(&mut app, K::F(1), M::NONE);
        assert!(app.navigation_open() && !app.omni.search.editor_context);
    }
}

#[test]
fn editor_recent_precedes_other_commands_and_files_even_when_files_are_newer() {
    let (_dir, mut app) = fixture(true);
    app.lang = UiLang::Ru;
    app.theme = Theme::new(PaletteName::MisanthropicDark, Tier::T0);
    click_all(&mut app, 80, 24);
    let text = frame(&mut app, 80, 24);
    assert!(
        text.contains("поиск везде | сначала редактор") && text.contains(" | F9 "),
        "{text}"
    );
    assert!(
        !text.contains(['·', '│', '─', '•', '╭', '╰', '↑', '↓']),
        "{text}"
    );
    let state = &mut app.omni.search;
    let recent = state
        .matches
        .iter()
        .find(|m| m.item.title == "Курсив")
        .unwrap()
        .item
        .target
        .clone();
    state.accept(recent.clone());
    state.accept(search_everywhere::Target::Dir {
        path: app.root.clone(),
    });
    send(&mut app, K::F(1), M::NONE);
    let state = &app.omni.search;
    assert_eq!(state.matches[0].item.target, recent);
    assert!(
        state
            .matches
            .iter()
            .skip_while(|m| m.item.catalog().is_some_and(|e| e.editor.is_some()))
            .all(|m| !m.item.catalog().is_some_and(|e| e.editor.is_some()))
    );
}
