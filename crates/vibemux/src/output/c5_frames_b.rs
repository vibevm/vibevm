#![deny(unsafe_code)]
use super::c4_frames_b::Live;
use vibe_mux::{
    protocol::{PaneId, WindowId},
    wm::DesktopIntention,
};

fn save(l: &Live, name: &str) {
    write_frame("VMX_C5_FRAMES_DIR", name, l.ansi.clone());
}
fn write_frame(env: &str, name: &str, bytes: Vec<u8>) {
    if let Some(dir) = std::env::var_os(env).map(std::path::PathBuf::from) {
        std::fs::create_dir_all(&dir).unwrap();
        // Convert absolute row starts to lines for the static ANSI renderer.
        let mut frame = String::from_utf8(bytes)
            .unwrap()
            .replace("\x1b[?2026h", "")
            .replace("\x1b[?2026l", "")
            .replace("\x1b[1;1H", "");
        for row in 2..=36 {
            frame = frame.replace(&format!("\x1b[{row};1H"), "\n");
        }
        assert_eq!(frame.lines().count(), 36);
        std::fs::write(dir.join(format!("{name}-ru-T3.ansi")), frame).unwrap();
    }
}

#[test]
fn tiled_move() {
    for menu in [true, false] {
        let mut l = Live::new(false);
        if menu {
            l.menu(16);
            l.tick(b"\r");
            assert!(l.tick(b"\x1b[D").script.is_none());
        } else {
            l.tick(b"\x02");
            l.tick(b"g");
        }
        assert_eq!(
            l.tick(b"\x1b[C").script.as_deref(),
            Some("swap-pane -s %1 -t %2 ; select-pane -t %1")
        );
        // Apply the server's swap to the next snapshot, preserving focus on %1.
        let DesktopIntention::Tiled(tree) = &mut l
            .state
            .windows
            .get_mut(&WindowId(1))
            .unwrap()
            .intention
            .desktop
        else {
            panic!()
        };
        tree.swap(1, 2);
        l.tick(b"");
        assert!(l.views.pointer.moving.unwrap().1.x >= 59);
        assert!(l.rows[35].contains("Shift+стрелки"));
        assert!(!l.rows.join("").contains("◱ плавает"));
        if menu {
            save(&l, "02a-tiled-move-during");
        } else {
            assert!(l.tick(b"\x1b[D").script.is_some());
        }
        let result = l.tick(if menu { b"\r" } else { b"\x1b" });
        assert_eq!(result.script.is_none(), menu);
        assert!(l.views.pointer.moving.is_none());
        assert!(
            l.state.windows[&WindowId(1)]
                .intention
                .floating_overlay
                .is_none()
        );
        assert!(!l.state.panes[&PaneId(1)].floating);
        assert!(!l.rows[35].contains("Shift+стрелки"));
        if menu {
            save(&l, "02b-tiled-move-after-enter");
        }
    }
}

const C6: &str = "VMX_C6_FRAMES_DIR";

fn apply_move(l: &mut Live, script: &str) {
    let DesktopIntention::Tiled(tree) = &mut l
        .state
        .windows
        .get_mut(&WindowId(1))
        .unwrap()
        .intention
        .desktop
    else {
        panic!()
    };
    let commands = script
        .strip_suffix(" ; select-pane -t %1")
        .unwrap()
        .split(" ; ");
    for cmd in commands {
        let target = cmd.strip_prefix("swap-pane -s %1 -t %").unwrap();
        tree.swap(1, target.parse().unwrap());
    }
    l.tick(b"");
}

#[test]
fn tiled_move_two_swaps() {
    for cancel in [true, false] {
        let mut l = Live::new(false);
        let mut third = l.state.panes[&PaneId(2)].clone();
        third.title = "Проверка".into();
        l.state.panes.insert(PaneId(3), third);
        let mut t3 = vibe_mux::term::Terminal::new(56, 15, 100);
        t3.feed(b"$ git status -s\r\n M src/main.rs\r\n$ ");
        l.surfaces
            .insert(PaneId(3), std::sync::Arc::new(t3.grid().clone()));
        let w = l.state.windows.get_mut(&WindowId(1)).unwrap();
        let DesktopIntention::Tiled(tree) = &mut w.intention.desktop else {
            panic!()
        };
        assert!(tree.split(2, 3, vibe_mux::wm::split::Axis::Vertical));
        let initial = w.intention.clone();
        l.tick(b"");
        l.menu(16);
        l.tick(b"\r");
        for (arrow, target) in [(b"\x1b[C", 2), (b"\x1b[B", 3)] {
            let script = l.tick(arrow).script.unwrap();
            assert_eq!(
                script,
                format!("swap-pane -s %1 -t %{target} ; select-pane -t %1")
            );
            apply_move(&mut l, &script);
        }
        let moved = l.state.windows[&WindowId(1)].intention.clone();
        assert_ne!(initial, moved);
        if cancel {
            let undo = l.tick(b"\x1b").script.unwrap();
            apply_move(&mut l, &undo);
            assert_eq!(l.state.windows[&WindowId(1)].intention, initial);
            write_frame(C6, "01-tiled-move-esc-undo", l.ansi.clone());
        } else {
            assert!(l.tick(b"\r").script.is_none());
            assert_eq!(l.state.windows[&WindowId(1)].intention, moved);
        }
        assert!(l.views.pointer.moving.is_none());
        assert!(!l.state.panes[&PaneId(1)].floating);
    }
}

#[test]
fn search_over_ribbon_and_launch_footer() {
    use crate::{
        input::LeaderKey,
        shell::{
            desktop::ribbon,
            nav::search::{self, Intent, Scope, Search},
            workflows::settings::{self, Setting},
        },
    };
    use ratatui_core::buffer::Buffer;
    use vibe_tui_kit::{
        UiLang::{En, Ru},
        UiTier::T3,
        widgets::RibbonMode,
    };
    let mut live = Live::new(false);
    live.tick(b"");
    let mut b = live.frame.take().unwrap();
    let save = |name, frame: &Buffer| {
        write_frame(C6, name, crate::compositor::encode_frame(None, frame, T3))
    };
    let text = |b: &Buffer| b.content.iter().map(|c| c.symbol()).collect::<String>();
    for lang in [En, Ru] {
        let mut s = Search::default();
        s.set(Scope::Launch, "", &[], lang);
        let launch = s.compose(b.clone(), T3, lang);
        assert!(text(&launch).contains(lang.tr("«+» on the top bar", "«+» в верхней строке")));
        let mut items = vec![];
        search::options(
            &mut items,
            lang,
            settings::Preview {
                leader: LeaderKey::CtrlB,
                ribbon: RibbonMode::Expanded,
                dock: settings::DockMode::Always,
                tier: T3,
                reduce_motion: false,
                theme: settings::Appearance::Dark,
                mouse: true,
                slim: false,
                broadcast: true,
            },
        );
        let mut count = 0;
        for item in &items {
            if let Intent::Setting(setting) = item.intent {
                assert!(!matches!(item.preview.as_str(), "true" | "false"));
                let expected = match setting {
                    Setting::Mouse | Setting::Broadcast => lang.tr("On", "Вкл."),
                    Setting::Slim | Setting::Motion => lang.tr("Off", "Выкл."),
                    _ => continue,
                };
                assert_eq!(item.preview, expected);
                count += 1;
            }
        }
        assert_eq!(count, 4);
        if lang == Ru {
            save("02-launch-footer", &launch);
            let ribbon = ribbon::ribbon(b.area, T3, Ru, RibbonMode::Expanded, false, 'О').unwrap();
            ribbon.paint(&mut b, T3);
            s.set(Scope::All, "окно", &items, Ru);
            let frame = s.compose(b.clone(), T3, Ru);
            for cell in &frame.content[..360] {
                if !cell.symbol().trim().is_empty() {
                    assert_ne!(cell.fg, cell.bg, "{}", cell.symbol());
                }
            }
            save("03-search-over-ribbon", &frame);
            s.set(Scope::Settings, "Мышь", &items, Ru);
            let frame = s.compose(b.clone(), T3, Ru);
            assert!(text(&frame).contains("Вкл."));
            save("04-search-boolean", &frame);
        }
    }
}

#[test]
fn command_footer_after_tui_exit() {
    use ratatui_core::style::Modifier;
    let mut l = Live::new(false);
    let cursor = |l: &Live| {
        l.frame
            .as_ref()
            .unwrap()
            .content
            .chunks(120)
            .skip(2)
            .any(|row| {
                row[1..59]
                    .iter()
                    .any(|c| c.modifier.contains(Modifier::REVERSED))
            })
    };
    l.tick(b"");
    assert!(cursor(&l));
    let pane = l.state.panes.get_mut(&PaneId(1)).unwrap();
    pane.keep_on_exit = true;
    pane.exit_code = Some(101);
    l.tick(b"");
    assert!(!cursor(&l));
    assert!(
        l.rows
            .join("")
            .contains("Код выхода 101 · Enter — закрыть · R — повторить")
    );
    save(&l, "03-command-footer-vs-tui-closed");
}

#[test]
fn search_routes_green_menu_desktop_picker_and_move_table() {
    use crate::input::KeyTable;
    let run_search = |query: &str| {
        let mut l = Live::new(false);
        l.tick(b"\x02");
        l.tick(b" ");
        for ch in query.chars() {
            let mut buf = [0u8; 4];
            l.tick(ch.encode_utf8(&mut buf).as_bytes());
        }
        l.tick(b"\r");
        l
    };

    // 1. «Меню окна» opens the green window menu (never All windows or Mission Control).
    let mut l = run_search("Меню окна");
    assert!(!l.views.modal());
    let text = l.rows.join("\n");
    assert!(text.contains("Двигать с клавиатуры"), "{text}");
    assert!(!text.contains("Все окна") && !text.contains("Все столы"));
    save(&l, "01-green-menu-from-search");
    l.tick(b"\x1b");
    assert!(!l.rows.join("\n").contains("Двигать с клавиатуры"));

    // 2. «Выбрать стол» opens the desktop picker (never All windows or Mission Control).
    let mut l = run_search("Выбрать стол");
    assert!(l.views.modal());
    let text = l.rows.join("\n");
    assert!(
        text.contains("Выбрать стол") && text.contains("Тесты"),
        "{text}"
    );
    assert!(!text.contains("Все окна") && !text.contains("Все столы"));
    assert_eq!(l.tick(b"2").script.as_deref(), Some("select-window -t @2"));

    // 3. «Переместить окно» enters KeyTable::Move (never Mission Control or All windows).
    let mut l = run_search("Переместить окно");
    assert!(!l.views.modal());
    assert_eq!(l.router.table(), KeyTable::Move);
    assert_eq!(
        l.tick(b"\x1b[C").script.as_deref(),
        Some("swap-pane -s %1 -t %2 ; select-pane -t %1")
    );
}

const C7: &str = "VMX_C7_FRAMES_DIR";

#[test]
fn c7_search_and_quick_settings() {
    for (query, label, name) in [
        ("Лента", "Скрывать", "01-search-setting-preview"),
        ("Быстрые настройки", "Ctrl+B Н", "02-quick-settings-label"),
    ] {
        let mut l = Live::new(false);
        l.tick(b"\x02");
        l.tick(b" ");
        for ch in query.chars() {
            l.tick(ch.encode_utf8(&mut [0; 4]).as_bytes());
        }
        let text = l.rows.join("\n");
        assert!(text.contains(label), "{text}");
        write_frame(C7, name, l.ansi.clone());
        if query == "Быстрые настройки" {
            l.tick(b"\r");
            assert!(
                l.rows.join("").contains("Все настройки…"),
                "{}",
                l.rows.join("\n")
            );
        }
    }
    for (lang, expected) in [
        (vibe_tui_kit::UiLang::Ru, "Все настройки…"),
        (vibe_tui_kit::UiLang::En, "All settings…"),
    ] {
        let hint = crate::shell::desktop::ribbon::shortcut_for_lang(
            "settings",
            crate::input::LeaderKey::CtrlB,
            lang,
        )
        .unwrap();
        let suffix = hint.strip_prefix("Ctrl+B ").unwrap();
        let mut l = Live::new_lang(false, lang);
        l.tick(b"\x02");
        for token in suffix.split_whitespace() {
            l.tick(token.as_bytes());
        }
        let screen = l.rows.join("\n");
        assert!(
            screen.contains(expected) && !screen.contains("Appearance"),
            "{hint} -> {screen}"
        );
    }
}

fn tiled_geometry(l: &Live) -> vibe_mux::wm::split::Geometry<u64> {
    let DesktopIntention::Tiled(tree) = &l.state.windows[&WindowId(1)].intention.desktop else {
        panic!()
    };
    tree.geometry(
        vibe_mux::wm::split::WideRect {
            x: 0,
            y: 0,
            width: 120,
            height: 32,
        },
        (1, 1),
    )
    .unwrap()
}

// Apply the server's absolute width command to the right tile's leading divider.
fn apply_width(l: &mut Live, cmd: &str) {
    let width: u32 = cmd
        .strip_prefix("resize-pane -t %1 -x ")
        .unwrap()
        .parse()
        .unwrap();
    let g = tiled_geometry(l);
    let DesktopIntention::Tiled(tree) = &mut l
        .state
        .windows
        .get_mut(&WindowId(1))
        .unwrap()
        .intention
        .desktop
    else {
        panic!()
    };
    assert!(tree.drag(&g.dividers[0], 119 - width, 0));
    l.tick(b"");
}

#[test]
fn c7_tiled_swap_and_resize() {
    for cancel in [false, true] {
        let mut l = Live::new(false);
        let initial = tiled_geometry(&l).panes;
        l.menu(16);
        l.tick(b"\r");
        let swap = l.tick(b"\x1b[C").script.unwrap();
        apply_move(&mut l, &swap);
        let before = l.views.pointer.moving.unwrap().1;
        assert!(before.x >= 59);
        let resize = l.tick(b"\x1b[1;2C").script.unwrap();
        apply_width(&mut l, &resize);
        let after = l.views.pointer.moving.unwrap().1;
        assert!(after.width > before.width && after.width > 60);
        assert!(l.rows[35].contains("Shift+стрелки"));
        let wider = tiled_geometry(&l).panes;
        assert_eq!(wider[1].0, 1);
        assert_eq!(wider[1].1.width, 63);
        if cancel {
            let undo = l.tick(b"\x1b").script.unwrap();
            let (resize, swap) = undo.split_once(" ; ").unwrap();
            apply_width(&mut l, resize);
            apply_move(&mut l, swap);
            assert_eq!(tiled_geometry(&l).panes, initial);
        } else {
            write_frame(C7, "03-tiled-move-shift-resize", l.ansi.clone());
            assert!(l.tick(b"\r").script.is_none());
            assert_eq!(tiled_geometry(&l).panes, wider);
        }
        assert!(l.views.pointer.moving.is_none());
        assert!(!l.state.panes[&PaneId(1)].floating);
        assert!(
            l.state.windows[&WindowId(1)]
                .intention
                .floating_overlay
                .is_none()
        );
    }
}
