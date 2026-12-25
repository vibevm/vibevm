use std::time::{Duration, Instant};
use vibe_mux::{
    model::{DesktopSizePolicy, DesktopSizing, MuxState, Pane, Window, options::PaneBorderStatus},
    panes::Action,
    protocol::*,
    wm::{ArrangementIntention, DesktopIntention},
};
fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}
fn size(cols: u16) -> Size {
    Size { cols, rows: 30 }
}
fn caps(cols: u16) -> ClientCapabilities {
    ClientCapabilities {
        size: TermSize {
            cols,
            rows: 30,
            xpixel: Default::default(),
            ypixel: Default::default(),
        },
        tier_t3: false,
        read_only: false,
        ignore_size: false,
        is_ui_client: true,
        label: format!("{cols}"),
    }
}
#[test]
fn idle_handover_and_explicit_take() {
    let t = Instant::now();
    let mut desktop = DesktopSizing::new(size(60));
    let clients = [caps(80), caps(160)];
    let mut last = None;
    for i in 0..50 {
        let now = t + ms(i * 200);
        if desktop
            .update(
                ClientId(i % 2),
                &clients[(i % 2) as usize],
                Action::Key,
                now,
            )
            .is_some()
        {
            if let Some(previous) = last {
                assert!(now.duration_since(previous) >= ms(2000));
            }
            last = Some(now);
        }
    }
    assert_eq!(desktop.owner(), Some(ClientId(0)));
    assert_eq!(
        desktop.update(ClientId(1), &clients[1], Action::Take, t + ms(10000)),
        Some(size(160))
    );
    for read_only in [true, false] {
        let mut c = caps(90);
        c.read_only = read_only;
        c.ignore_size = !read_only;
        assert_eq!(
            desktop.update(ClientId(2), &c, Action::Take, t + ms(11000)),
            None
        );
    }
    assert_eq!(
        desktop.update(ClientId(0), &clients[0], Action::Key, t + ms(11999)),
        None
    );
    assert_eq!(
        desktop.update(ClientId(0), &clients[0], Action::Key, t + ms(12000)),
        Some(size(80))
    );
}
#[test]
fn interactive_defaults_respect_explicit_settings() {
    let mut state = MuxState::default();
    let a = SessionId(1);
    let b = SessionId(2);
    state.create_session(a, "shell".into(), false);
    let snap = state.snapshot();
    assert_eq!(snap.sessions[&a].options.base_index(), 0);
    assert_eq!(state.options.session(true).base_index(), 1);
    state.options.set_base_index(0);
    state.options.set_pane_border_status(PaneBorderStatus::Off);
    state.create_session(b, "custom".into(), true);
    state.attach(ClientId(1), a, caps(80));
    state.attach(ClientId(2), b, caps(90));
    assert_eq!(
        snap.sessions[&a].options.pane_border_status(),
        PaneBorderStatus::Off
    );
    assert_eq!(
        state.sessions[&a].options.pane_border_status(),
        PaneBorderStatus::Top
    );
    assert!(!state.sessions[&a].options.pane_border_status_explicit());
    assert_eq!(
        state.sessions[&b].options.pane_border_status(),
        PaneBorderStatus::Off
    );
    assert_eq!(state.sessions[&b].options.base_index(), 0);
}
#[test]
fn continuous_drag() {
    let mut state = MuxState::default();
    let t = Instant::now();
    let mut seed = 17u32;
    let mut last = [0u64; 2];
    for i in 0..2 {
        state.panes.insert(PaneId(i), Pane::new(WindowId(1)));
    }
    for i in 0..200 {
        let now = t + ms(i * 25);
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        for id in state.panes.keys() {
            state
                .scheduler
                .queue(*id, size(80 + (seed % 1000) as u16), now);
        }
        for cmd in state.scheduler.poll(&state.panes, now) {
            let prev = &mut last[cmd.pane.0 as usize];
            assert!((100..=250).contains(&(i * 25 - *prev)));
            *prev = i * 25;
        }
        assert!(last.iter().all(|n| i * 25 - n <= 250));
    }
}
#[test]
fn quiet_visibility_sync_and_fixed() {
    let mut state = MuxState::default();
    let t = Instant::now();
    let id = PaneId(1);
    let w = WindowId(2);
    state.panes.insert(id, Pane::new(w));
    let q = &mut state.scheduler;
    q.queue(id, size(99), t);
    assert!(q.poll(&state.panes, t + ms(99)).is_empty());
    assert_eq!(q.poll(&state.panes, t + ms(100)).len(), 1);
    q.queue(id, size(99), t + ms(101));
    assert!(q.flush_sync(&state.panes, t + ms(101)).is_empty());
    q.set_visible(w, false);
    q.queue(id, size(100), t + ms(110));
    assert!(q.poll(&state.panes, t + ms(500)).is_empty());
    q.set_visible(w, true);
    assert_eq!(q.poll(&state.panes, t + ms(500))[0].size, size(100));
    q.queue(id, size(120), t + ms(510));
    assert_eq!(q.flush_sync(&state.panes, t + ms(510))[0].size, size(120));
    q.queue(id, size(160), t + ms(520));
    state.panes.get_mut(&id).unwrap().fixed_size = Some(size(120));
    assert!(q.flush_sync(&state.panes, t + ms(520)).is_empty());
}
#[test]
fn manual_locks_memory_and_overrides_clients() {
    let mut w = Window::new(
        "desk".into(),
        ArrangementIntention::new(DesktopIntention::Floating(vec![])),
        PaneId(1),
        &Default::default(),
    );
    let now = Instant::now();
    w.set_policy(DesktopSizePolicy::Manual(90, 30));
    assert!(w.memory.manual_size_lock);
    w.update_size(ClientId(1), &caps(80), Action::Take, now);
    w.update_size(ClientId(2), &caps(140), Action::Take, now);
    assert_eq!(w.sizing().size(), size(90));
    assert_eq!(w.set_policy(DesktopSizePolicy::Largest), Some(size(140)));
    assert!(!w.memory.manual_size_lock);
    assert_eq!(w.set_policy(DesktopSizePolicy::Smallest), Some(size(80)));
}
