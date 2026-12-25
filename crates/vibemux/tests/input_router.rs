use InputRoute::*;
use KeyCode as K;
use KeyModifiers as M;
use ShellAction::*;
use std::time::{Duration, Instant};
use vibe_mux::{
    protocol::{BusCommand, ClientId, PaneId, WindowId},
    wm::{Rect, WindowPlacement},
};
use vibe_tui_kit::collision::{Terminal, audit_catalogue};
use vibemux::input::*;
const W: WindowId = WindowId(7);
fn key(r: &mut InputRouter, e: KeyEvent, t: Instant) -> InputRoute {
    r.key(e, t, ClientId(9), W, b"raw")
}
fn plain(k: K) -> KeyEvent {
    KeyEvent::new(k, M::NONE)
}
fn prefix(r: &mut InputRouter, t: Instant) {
    assert!(matches!(key(r, LeaderKey::CtrlB.key(), t), Consumed));
}
fn shell(route: InputRoute) -> ShellAction {
    let Shell(a) = route else { panic!("{route:?}") };
    a
}

#[test]
fn leaders_are_exclusive_and_literal() {
    let t = Instant::now();
    for (active, other, literal) in [
        (LeaderKey::CtrlB, LeaderKey::F12, &b"\x02"[..]),
        (LeaderKey::F12, LeaderKey::CtrlB, b"\x1b[24~"),
    ] {
        let mut r = InputRouter::new(active);
        assert!(matches!(key(&mut r,other.key(),t),PaneBytes(b) if b==b"raw"));
        assert!(matches!(key(&mut r, active.key(), t), Consumed));
        assert!(matches!(key(&mut r,active.key(),t),PaneBytes(b) if b==literal));
        assert_eq!(r.table(), KeyTable::Root);
    }
}
#[test]
fn repeat_slides_expires_and_does_not_capture_text() {
    let mut r = InputRouter::default();
    let t = Instant::now();
    prefix(&mut r, t);
    let mut right = plain(K::Right);
    for ms in [0, 499, 998] {
        assert_eq!(
            shell(key(&mut r, right, t + Duration::from_millis(ms))),
            NextDesktop
        );
        right.kind = KeyEventKind::Repeat;
    }
    assert!(matches!(
        key(&mut r, right, t + Duration::from_millis(1498)),
        PaneBytes(_)
    ));
    prefix(&mut r, t);
    let up = KeyEvent::new(K::Up, M::SHIFT);
    for _ in 0..2 {
        assert_eq!(shell(key(&mut r, up, t)), Focus(Direction::Up));
    }
    assert!(matches!(key(&mut r, plain(K::Char('H')), t), PaneBytes(_)));
}
#[test]
fn commands_and_ru() {
    let mut r = InputRouter::default();
    let t = Instant::now();
    for (c, a) in [
        ('[', EnterScroll),
        (',', RenameWindow),
        ('h', Minimize(W)),
        ('H', RestoreLastMinimized),
        ('>', GreenMenu(W)),
        ('@', ToggleFloating(W)),
        ('F', ToggleFloating(W)),
        ('G', GridPicker),
        ('o', NextPane),
        (';', LastPane),
        ('9', SelectDesktop(9)),
    ] {
        prefix(&mut r, t);
        assert_eq!(shell(key(&mut r, plain(K::Char(c)), t)), a);
    }
    for (c, a) in [
        ('Ю', GreenMenu(W)),
        ('Ж', CommandPrompt),
        ('Э', SplitVertical),
        ('Х', SwapPreviousPane),
        ('Ъ', SwapNextPane),
    ] {
        prefix(&mut r, t);
        assert_eq!(
            shell(key(&mut r, KeyEvent::new(K::Char(c), M::SHIFT), t)),
            a
        );
    }
    prefix(&mut r, t);
    assert!(matches!(
        key(&mut r, plain(K::Char('r')), t),
        Command(BusCommand::RefreshClient {
            client: ClientId(9),
            window: W
        })
    ));
}
#[test]
fn move_and_keytips() {
    let mut r = InputRouter::default().with_tips(vec![KeyTip {
        tab: 'b',
        key: 'b',
        action: "open",
    }]);
    let t = Instant::now();
    prefix(&mut r, t);
    key(&mut r, plain(K::Char('g')), t);
    assert_eq!(r.table(), KeyTable::Move);
    assert_eq!(shell(key(&mut r, plain(K::Char('q')), t)), GridSlot('q'));
    prefix(&mut r, t);
    key(&mut r, plain(K::Char('g')), t);
    for _ in 0..2 {
        assert_eq!(shell(key(&mut r, plain(K::Left), t)), Move(Direction::Left));
    }
    prefix(&mut r, t);
    assert_eq!(shell(key(&mut r, plain(K::Char('и')), t)), RibbonTab('b'));
    assert_eq!(
        shell(key(&mut r, plain(K::Char('и')), t)),
        RibbonAction("open")
    );
}
#[test]
fn full_catalogue() {
    for l in [LeaderKey::CtrlB, LeaderKey::F12] {
        let bindings = InputRouter::new(l).catalogue();
        let refs = bindings.iter().map(Vec::as_slice).collect::<Vec<_>>();
        for konsole in [false, true] {
            let audit = audit_catalogue(
                &refs,
                l,
                Terminal {
                    macos: true,
                    konsole,
                },
            );
            assert!(audit.errors.is_empty());
            assert_eq!(audit.warning, konsole.then_some(l.konsole_hint()));
        }
        for seq in bindings {
            let mut r = InputRouter::new(l);
            let t = Instant::now();
            let route = seq.into_iter().map(|e| key(&mut r, e, t)).last().unwrap();
            assert!(!matches!(route, Consumed) || r.table() == KeyTable::Move);
        }
    }
}
#[test]
fn hit_priority_and_drags() {
    let mut m = MouseRouter::default();
    let area = Rect::new(0, 0, 20, 20);
    let id = PaneId(2);
    let regions = [
        (Rect::new(0, 0, 1, 1), WindowHit::Red),
        (Rect::new(1, 0, 1, 1), WindowHit::Amber),
        (Rect::new(2, 0, 1, 1), WindowHit::Green),
        (Rect::new(0, 0, 20, 1), WindowHit::Title),
        (Rect::new(9, 1, 1, 19), WindowHit::Border(id, PaneId(3))),
        (area, WindowHit::Pane(id)),
    ];
    let layers = [
        (Rect::new(0, 1, 5, 5), LayerHit::Overlay(4)),
        (Rect::new(0, 19, 3, 1), LayerHit::Dock(W)),
        (Rect::new(19, 0, 1, 1), LayerHit::DesktopDot(3)),
    ];
    for floating in [true, false] {
        let windows = [WindowGeometry {
            placement: WindowPlacement {
                id: W,
                rect: area,
                z_order: 1,
                floating,
                minimized: false,
            },
            regions: &regions,
        }];
        let map = HitMap {
            area,
            layers: &layers,
            windows: &windows,
        };
        for (x, y, a) in [
            (0, 0, CloseWindow(W)),
            (1, 0, Minimize(W)),
            (2, 0, GreenMenu(W)),
            (
                0,
                1,
                OverlayClick {
                    layer: 4,
                    x: 0,
                    y: 1,
                },
            ),
            (0, 19, DockItem(W)),
            (19, 0, SelectDesktop(3)),
        ] {
            assert!(matches!(m.down(&map,x,y,b"x").as_slice(),[Shell(actual)] if *actual==a));
        }
        assert!(
            matches!(m.down(&map,5,5,b"click").as_slice(),[Shell(FocusPane(p)),PaneBytes(b)] if *p==id && b==b"click")
        );
        if floating {
            m.down(&map, 3, 0, b"");
            assert_eq!(
                shell(m.drag(area, 8, 6)),
                MoveFloating {
                    window: W,
                    x: 5,
                    y: 6
                }
            );
            use vibe_mux::wm::floating::SnapZone as Z;
            for (x, y, z) in [
                (19, 6, Z::Right),
                (0, 6, Z::Left),
                (7, 0, Z::Full),
                (7, 19, Z::Bottom),
                (1, 1, Z::TopLeft),
                (18, 1, Z::TopRight),
                (0, 19, Z::BottomLeft),
                (19, 19, Z::BottomRight),
            ] {
                assert_eq!(shell(m.drag(area, x, y)), Snap(W, z));
            }
        } else {
            m.down(&map, 9, 3, b"");
            assert_eq!(
                shell(m.drag(area, 8, 3)),
                ResizeBorder {
                    first: id,
                    second: PaneId(3),
                    dx: -1,
                    dy: 0
                }
            );
        }
        m.up();
        assert!(matches!(m.drag(area, 2, 2), Consumed));
    }
}

#[test]
fn localized_badges_and_physical_fallback() {
    use vibe_tui_kit::UiLang::*;
    use vibemux::shell::desktop::ribbon::key_tips;
    let t = Instant::now();
    for (lang, badges, fallback) in [(En, "DWLCSVT", "ВЦДСЫМЕ"), (Ru, "СОЛКЕВН", "CJKRTDY")]
    {
        let mut r = InputRouter::default().with_tips(key_tips(lang));
        for (tab, alt) in badges.chars().zip(fallback.chars()) {
            for ch in [tab, alt] {
                for mods in [M::NONE, M::SHIFT] {
                    prefix(&mut r, t);
                    assert_eq!(
                        shell(key(&mut r, KeyEvent::new(K::Char(ch), mods), t)),
                        RibbonTab(tab)
                    );
                    key(&mut r, plain(K::Esc), t);
                }
            }
        }
        for (ch, action) in [
            ('d', Detach),
            ('c', NewWindow),
            ('s', Sessions),
            ('G', GridPicker),
        ] {
            prefix(&mut r, t);
            assert_eq!(shell(key(&mut r, plain(K::Char(ch)), t)), action);
        }
        prefix(&mut r, t);
        key(&mut r, plain(K::Char('g')), t);
        assert_eq!(r.table(), KeyTable::Move);
    }
}

#[test]
fn no_tab_badge_collides_with_prefix_binding() {
    use std::collections::BTreeSet;
    use vibe_tui_kit::{UiLang::*, keymap_bridge::event_to_key_with_repeat};
    use vibemux::shell::desktop::ribbon::key_tips;

    let t = Instant::now();
    for (lang, opposite) in [(En, 'А'..='Я'), (Ru, 'A'..='Z')] {
        let tips = key_tips(lang);
        let tabs: BTreeSet<_> = tips.iter().map(|tip| tip.tab).collect();
        assert_eq!(tabs.len(), 7);
        let mut r = InputRouter::default().with_tips(tips);
        for tab in tabs {
            let physical = |ch| event_to_key_with_repeat(&KeyEvent::new(K::Char(ch), M::SHIFT));
            let key_id = physical(tab).expect("mapped tab badge");
            let alt = opposite
                .clone()
                .find(|&ch| physical(ch).as_ref() == Some(&key_id))
                .expect("opposite layout key");
            for ch in [tab, alt] {
                for mods in [M::NONE, M::SHIFT] {
                    prefix(&mut r, t);
                    assert_eq!(
                        shell(key(&mut r, KeyEvent::new(K::Char(ch), mods), t)),
                        RibbonTab(tab),
                        "{lang:?} {ch} {mods:?}"
                    );
                    key(&mut r, plain(K::Esc), t);
                }
            }
        }
    }
}

#[test]
fn restore_precedes_russian_layout_badge() {
    use vibe_tui_kit::UiLang::*;
    use vibemux::shell::desktop::ribbon::key_tips;
    let t = Instant::now();
    for lang in [En, Ru] {
        let mut r = InputRouter::default().with_tips(key_tips(lang));
        for mods in [M::NONE, M::SHIFT] {
            prefix(&mut r, t);
            assert_eq!(
                shell(key(&mut r, KeyEvent::new(K::Char('H'), mods), t)),
                RestoreLastMinimized
            );
        }
        prefix(&mut r, t);
        assert_eq!(shell(key(&mut r, plain(K::Char('h')), t)), Minimize(W));
    }
}
