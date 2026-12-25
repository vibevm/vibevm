//! Release gates: synthetic time for policy, wall time through the first painted frame.
use ratatui_core::{buffer::Buffer, layout::Rect};
use std::{
    collections::BTreeMap,
    io::Write,
    sync::mpsc,
    time::{Duration, Instant},
};
use vibe_app::{SystemCatalogCache, SystemScanEnv};
use vibe_mux::{
    model::{DesktopSizing, Pane, scheduler::ResizeScheduler},
    panes::{self, Action, Ownership, Surface},
    protocol::{ClientCapabilities, ClientId, PaneId, SessionId, Size, TermSize, WindowId},
    term::Terminal,
    wm::{
        self, ArrangementIntention, DesktopIntention, FloatingEntry, WindowPlacement,
        floating::FloatingAnchor, grid::GridSpec, split::SplitNode,
    },
};
use vibe_tui_kit::{UiLang, UiTier};
use vibemux::{
    compositor::{Compositor, WindowSurface, blit_grid},
    input::{InputRoute, InputRouter, KeyCode, KeyEvent, KeyModifiers, LeaderKey},
    services::launcher::LauncherService,
    shell::nav::{
        desktops::{AllDesktops, Desktop, Session, View},
        launcher::Launcher,
        search::{Scope, Search},
        windows::{AllWindows, WindowCard},
    },
};

fn metric(fields: std::fmt::Arguments<'_>) {
    writeln!(std::io::stdout().lock(), "vmx_metric {fields}").unwrap();
}

fn project(state: &ArrangementIntention, size: Size) -> wm::FrameProjection {
    wm::project(state, size, Default::default(), 0, wm::DEFAULT_MIN_TILE)
}

#[test]
fn resize_storm() {
    let ids: Vec<_> = (0..20).collect();
    let layout = ArrangementIntention::grid(GridSpec::preset("tiled", 20).unwrap(), &ids).unwrap();
    let panes = ids
        .iter()
        .map(|&id| (PaneId(id), Pane::new(WindowId(id))))
        .collect();
    let mut terms: Vec<_> = ids.iter().map(|_| Terminal::new(40, 12, 1000)).collect();
    let mut scheduler = ResizeScheduler::default();
    let mut last = BTreeMap::new();
    let mut count = 0;
    let mut seed = 0x15a5_u32;
    let mut random = |bound| {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 16) as u16 % bound
    };
    let start = Instant::now();
    let mut final_frame = None;
    // Poll between events and through the trailing quiet period.
    for ms in (0..=5250).step_by(5) {
        let now = start + Duration::from_millis(ms);
        if ms > 0 && ms <= 5000 && ms % 25 == 0 {
            let size = Size {
                cols: 80 + random(161),
                rows: 24 + random(57),
            };
            let frame = project(&layout, size);
            assert_eq!(frame.tiles.len(), 20);
            for tile in &frame.tiles {
                let rect = tile.rect();
                let id = PaneId(tile.ids()[0]);
                scheduler.queue(
                    id,
                    Size {
                        cols: rect.width,
                        rows: rect.height,
                    },
                    now,
                );
                terms[id.0 as usize].feed(format!("{}:{ms}\r\n", id.0).as_bytes());
            }
            final_frame = Some((size, frame));
        }
        for cmd in scheduler.poll(&panes, now) {
            if let Some(prev) = last.insert(cmd.pane, ms) {
                assert!(ms - prev >= 100, "{:?}: {prev} -> {ms}", cmd.pane);
            }
            count += 1;
            terms[cmd.pane.0 as usize].resize(cmd.size.cols.into(), cmd.size.rows.into(), false);
        }
    }
    assert_eq!(last.len(), 20);
    let (size, frame) = final_frame.unwrap();
    let direct = project(&layout, size);
    assert_eq!(frame, direct);
    for tile in direct.tiles {
        let i = tile.ids()[0] as usize;
        let grid = terms[i].grid();
        assert_eq!(
            (grid.cols, grid.rows.len()),
            (tile.rect().width.into(), tile.rect().height.into())
        );
        let expected = (1..=200)
            .map(|k| format!("{i}:{}", k * 25))
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(grid.clean_copy(), expected);
    }
    metric(format_args!(
        "gate=storm events=200 duration_ms=5000 windows=20 pty_resizes={count} lost=0"
    ));
}

#[test]
fn round_trip() {
    let mut tree = SplitNode::Leaf(0);
    for i in 1..5 {
        assert!(tree.hsplit(0, i));
    }
    let mut state = ArrangementIntention::new(DesktopIntention::Tiled(tree));
    let rect = wm::Rect::new(115, 28, 80, 30);
    state.floating_overlay = Some(FloatingEntry {
        id: 5,
        anchor: FloatingAnchor::nearest(rect, wm::Rect::new(0, 0, 200, 60)),
    });
    let mut memory = wm::ArrangementMemory::default();
    let wide = Size {
        cols: 200,
        rows: 60,
    };
    memory.save(wm::SizeClass::Wide, &state);
    let before = project(&state, wide);
    assert_eq!(before.tiles.len(), 6);
    assert_eq!(before.tiles.last().unwrap().rect(), rect);
    let compact = memory.recall(wm::SizeClass::Compact, &state);
    let small = project(&compact, Size { cols: 60, rows: 20 });
    assert!(small.summary.stacked_count > 0 && small.summary.clamped_floating);
    let restored = memory.recall(wm::SizeClass::Wide, &compact);
    assert_eq!(restored, state);
    let after = project(&restored, wide);
    assert_eq!(after, before);
    assert_eq!(
        format!("{before:?}").as_bytes(),
        format!("{after:?}").as_bytes()
    );
    metric(format_args!(
        "gate=round_trip stacked={} restored=1",
        small.summary.stacked_count
    ));
}

#[test]
fn reflow_corpus() {
    let mut term = Terminal::new(80, 40, 500);
    let long = "0123456789abcdef".repeat(18);
    let text = format!(
        "\x1b]133;A\x07$ \x1b]133;B\x07show\r\n\x1b]133;C\x07{long}\r\n日本語 中文 🚀 ❤️\r\n\x1b]133;D;0\x07done"
    );
    term.feed(text.as_bytes());
    let original = term.grid().clean_copy();
    assert_eq!(original, format!("$ show\n{long}\n日本語 中文 🚀 ❤️\ndone"));
    let snapshot = |t: &Terminal| {
        t.grid()
            .history
            .iter()
            .chain(&t.grid().rows)
            .map(|r| (r.cells.clone(), r.marks.clone(), r.wrapped))
            .collect::<Vec<_>>()
    };
    let before = snapshot(&term);
    assert_eq!(before.iter().map(|r| r.1.len()).sum::<usize>(), 4);
    for cols in [32, 120, 23, 96, 44, 132, 27, 64, 100, 80] {
        term.resize(cols, 40, false);
    }
    assert_eq!(term.grid().clean_copy(), original);
    assert_eq!(snapshot(&term), before);
    metric(format_args!("gate=reflow width_changes=10 marks=4"));
}

#[test]
fn two_clients() {
    let caps = |cols, rows| ClientCapabilities {
        size: TermSize::cells(cols, rows),
        tier_t3: true,
        read_only: false,
        ignore_size: false,
        is_ui_client: true,
        label: String::new(),
    };
    let clients = [caps(200, 60), caps(60, 20)];
    let mut sizing = DesktopSizing::new(Size { cols: 80, rows: 24 });
    let start = Instant::now();
    let mut last = None;
    for i in 0..101 {
        let ms = i * 50;
        let id = i % 2;
        let prev = sizing.size();
        sizing.update(
            ClientId(id),
            &clients[id as usize],
            Action::Key,
            start + Duration::from_millis(ms),
        );
        if sizing.size() != prev
            && let Some(old) = last.replace(ms)
        {
            assert!(ms - old >= 2000);
        }
    }
    assert_eq!(sizing.owner(), Some(ClientId(0)));
    let now = start + Duration::from_millis(7000);
    assert_eq!(
        sizing.update(ClientId(1), &clients[1], Action::Key, now),
        Some(Size { cols: 60, rows: 20 })
    );
    assert_eq!(
        sizing.update(ClientId(0), &clients[0], Action::Take, now),
        Some(Size {
            cols: 200,
            rows: 60
        })
    );
    assert_eq!(sizing.owner(), Some(ClientId(0)));
    metric(format_args!("gate=clients keys=101 idle_ms=2000 take_ms=0"));
}

const VIEW: View = View {
    width: 200,
    height: 60,
    tier: UiTier::T3,
    lang: UiLang::Ru,
};

fn snapshots(n: usize) -> Vec<Buffer> {
    (0..n)
        .map(|i| {
            let mut b = Buffer::empty(Rect::new(0, 0, 40, 12));
            let mut t = Terminal::new(40, 12, 0);
            t.feed(format!("$ window {i}\r\nready\r\n").repeat(5).as_bytes());
            blit_grid(t.grid(), 0, false, &mut b);
            b
        })
        .collect()
}

fn scene(buffers: &[Buffer]) -> Vec<WindowSurface<'_>> {
    buffers
        .iter()
        .enumerate()
        .map(|(i, b)| {
            let j = i as u16;
            WindowSurface {
                placement: WindowPlacement {
                    id: i as u64,
                    rect: wm::Rect::new(j % 5 * 40, j / 5 * 12, 40, 12),
                    z_order: i as i32,
                    floating: true,
                    minimized: false,
                },
                cells: b,
                active: i + 1 == buffers.len(),
                size_owner: true,
                fixed_size: false,
            }
        })
        .collect()
}

fn budget(gate: &str, mut samples: Vec<Duration>, limit: u64) {
    samples.sort_unstable();
    let p95 = samples[(samples.len() * 95).div_ceil(100) - 1];
    metric(format_args!(
        "gate={gate} samples={} p95_ms={:.6} limit_ms={limit}",
        samples.len(),
        p95.as_secs_f64() * 1000.
    ));
    assert!(p95 < Duration::from_millis(limit), "{gate}: {p95:?}");
}

#[test]
fn drag_frames() {
    let buffers = snapshots(8);
    let mut windows = scene(&buffers);
    let compositor = Compositor::new(VIEW.tier);
    let mut samples = Vec::new();
    for i in 0..200 {
        let start = Instant::now();
        windows[7].placement.rect = wm::Rect::new(i % 161, i % 49, 40, 12);
        let frame = compositor.compose_with_snap(
            200,
            60,
            &windows,
            &[],
            Some((Rect::new(100, 0, 100, 60), 7)),
        );
        std::hint::black_box(&frame);
        samples.push(start.elapsed());
    }
    budget("drag_8", samples, 16);
}

#[test]
fn key_to_frame() {
    let mut router = InputRouter::new(LeaderKey::CtrlB);
    let mut buffers = snapshots(20);
    let mut term = Terminal::new(40, 12, 500);
    let compositor = Compositor::new(VIEW.tier);
    let mut samples = Vec::new();
    for i in 0..200 {
        let byte = b'a' + i % 26;
        let event = KeyEvent::new(KeyCode::Char(byte as char), KeyModifiers::NONE);
        let start = Instant::now();
        let InputRoute::PaneBytes(bytes) =
            router.key(event, start, ClientId(1), WindowId(19), &[byte])
        else {
            panic!("ordinary key not routed")
        };
        // In-memory echo replaces only the external process and transport.
        term.feed(b"\r");
        term.feed(&bytes);
        blit_grid(term.grid(), 0, true, &mut buffers[19]);
        let frame = compositor.compose(200, 60, &scene(&buffers), &[]);
        samples.push(start.elapsed());
        assert_eq!(frame[(160, 36)].symbol(), (byte as char).to_string());
    }
    budget("key_20", samples, 8);
}

#[test]
fn overview() {
    let buffers = snapshots(50);
    let compositor = Compositor::new(VIEW.tier);
    for desktops in [false, true] {
        let start = Instant::now();
        let mut resizes = 0;
        let cards: Vec<_> = buffers
            .iter()
            .enumerate()
            .map(|(i, b)| {
                let mut ownership = Ownership::default();
                resizes += usize::from(
                    ownership
                        .update(
                            "overview",
                            Surface::Preview,
                            Action::Enter,
                            panes::Size(40, 12),
                        )
                        .is_some(),
                );
                assert!(!ownership.attached());
                WindowCard {
                    id: WindowId(i as u64),
                    title: "Shell",
                    minimized: false,
                    snapshot: b,
                }
            })
            .collect();
        let layer = if desktops {
            let desks: Vec<_> = cards
                .chunks(10)
                .map(|windows| Desktop {
                    title: "Desktop",
                    snapshot: windows[0].snapshot,
                    windows,
                })
                .collect();
            let session = Session {
                id: SessionId(1),
                name: "test",
                desktops: &desks,
            };
            AllDesktops::new(0, 0).render(VIEW, &[session])
        } else {
            AllWindows::default().render(VIEW, &cards)
        };
        let frame = compositor.compose(200, 60, &[], &[layer]);
        let elapsed = start.elapsed();
        std::hint::black_box(frame);
        assert_eq!(resizes, 0);
        let gate = if desktops {
            "desktops_50"
        } else {
            "windows_50"
        };
        metric(format_args!(
            "gate={gate} elapsed_ms={:.6} pty_resizes={resizes}",
            elapsed.as_secs_f64() * 1000.
        ));
        assert!(elapsed < Duration::from_millis(100));
    }
}

#[test]
fn launch_during_refresh() {
    let cache = SystemCatalogCache::default();
    // Repeated misses keep discovery busy without depending on installed applications.
    let env = SystemScanEnv {
        path_dirs: vec!["missing-vmx-test-bin".into(); 100_000],
        ..Default::default()
    };
    let (tx, rx) = mpsc::channel();
    let mut service = LauncherService::new(cache.clone(), env, move || {
        tx.send(()).unwrap();
        vec![]
    });
    service.open_launch_gallery();
    rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(cache.snapshot_immediate().revision, 0);
    let start = Instant::now();
    let mut search = Search::default();
    search.launcher = Launcher::open(&mut service);
    search.set(Scope::Launch, "", &[], VIEW.lang);
    let frame = search.compose(
        Buffer::empty(Rect::new(0, 0, 200, 60)),
        VIEW.tier,
        VIEW.lang,
    );
    let elapsed = start.elapsed();
    std::hint::black_box(frame);
    metric(format_args!(
        "gate=launcher elapsed_ms={:.6}",
        elapsed.as_secs_f64() * 1000.
    ));
    assert!(elapsed < Duration::from_millis(100));
    let wait = Instant::now();
    while !service.poll_refresh() {
        assert!(wait.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(cache.snapshot_immediate().revision, 1);
}
