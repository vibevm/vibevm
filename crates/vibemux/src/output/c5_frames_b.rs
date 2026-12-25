#![deny(unsafe_code)]
use super::c4_frames_b::Live;
use vibe_mux::{
    protocol::{PaneId, WindowId},
    wm::DesktopIntention,
};

fn save(l: &Live, name: &str) {
    if let Some(dir) = std::env::var_os("VMX_C5_FRAMES_DIR").map(std::path::PathBuf::from) {
        std::fs::create_dir_all(&dir).unwrap();
        // Convert absolute row starts to lines for the static ANSI renderer.
        let mut frame = String::from_utf8(l.ansi.clone())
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
        assert!(l.tick(if menu { b"\r" } else { b"\x1b" }).script.is_none());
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
