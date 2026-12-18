#![deny(unsafe_code)]

use super::{
    super::{Screen, WorkspaceApp, shell, shortcuts_view::ShortcutsView},
    measuring_backend::*,
};
use ratatui_core::{
    layout::Rect,
    terminal::{Terminal, TerminalOptions, Viewport},
};
use ratatui_crossterm::crossterm::event::{Event, KeyCode as K, KeyEvent, KeyModifiers};
use std::time::Duration;

const N: usize = 15;
const MODAL_BYTES: usize = 10240;
const MODALS: [(&str, K); 2] = [
    ("ShortcutsView (?)", K::Char('?')),
    ("Search Everywhere (F1)", K::F(1)),
];

struct Fixture {
    app: WorkspaceApp,
    term: MeasuredTerminal,
    _root: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let mut app = WorkspaceApp::new(Screen::Files, None, root.path().into(), None, true);
        assert!(ShortcutsView::action_entries(&app).len() >= 551);
        let mut term = Terminal::with_options(
            MeasuringBackend::new(CountingWriter::default()),
            TerminalOptions {
                viewport: Viewport::Fixed(Rect::new(0, 0, 120, 36)),
            },
        )
        .unwrap();
        measure_frame(&mut term, &mut app);
        Self {
            app,
            term,
            _root: root,
        }
    }

    fn press(&mut self, code: K) -> FrameMetrics {
        let event = Event::Key(KeyEvent::new(code, KeyModifiers::NONE));
        let m = measure_event_and_frame(&mut self.term, &event, &mut self.app);
        assert!(
            m.rendered && m.sync_balanced && m.flushes > 0 && m.dirty_cells > 0,
            "invalid frame: {code:?}"
        );
        m.frame
    }
}

#[test]
fn modal_typing_filters_actions() {
    for (name, key) in MODALS {
        let mut fixture = Fixture::new();
        fixture.press(key);
        for c in "branchh".chars() {
            fixture.press(K::Char(c));
        }
        fixture.press(K::Backspace);
        let app = &mut fixture.app;
        let frame = fixture
            .term
            .draw(|f| shell::draw(f.area(), f.buffer_mut(), app))
            .unwrap();
        let rows: Vec<_> = frame
            .buffer
            .content
            .chunks(120)
            .map(|row| {
                row.iter()
                    .map(|c| c.symbol())
                    .collect::<String>()
                    .to_lowercase()
            })
            .collect();
        assert!(
            rows.iter().filter(|row| row.contains("branch")).count() >= 2,
            "{name}: expected query and matching result\n{}",
            rows.join("\n")
        );
    }
}

fn report(label: String, frames: [FrameMetrics; N], ms: u64, failures: &mut Vec<String>) {
    let mut times = frames.each_ref().map(|frame| frame.elapsed);
    times.sort_unstable();
    let p50 = times[N / 2];
    let p95 = times[(95 * N).div_ceil(100) - 1];
    let dirty = frames.iter().map(|f| f.dirty_cells).max().unwrap();
    let bytes = frames.iter().map(|f| f.ansi_bytes).max().unwrap();
    let pass = p95 <= Duration::from_millis(ms) && bytes <= MODAL_BYTES;
    println!(
        "| {label} | {:.4}/{:.4} | {dirty} | {bytes} | {ms} ms / {MODAL_BYTES} B | {} |",
        p50.as_secs_f64() * 1000.,
        p95.as_secs_f64() * 1000.,
        if pass { "PASS" } else { "FAIL" }
    );
    if !pass {
        failures.push(label);
    }
}

#[test]
#[ignore = "Tier 2 --release latency budget gate"]
fn w1d_keymap_search_release_latency_gate() {
    assert!(!cfg!(debug_assertions), "run this gate with --release");
    let mut failures = Vec::new();
    println!("\nKeymap · 120×36 · N={N} · peak cells and bytes");
    println!("| Scenario | p50/p95 (ms) | Dirty cells | ANSI B | Budget | Status |");
    println!("|---|---:|---:|---:|---:|---|");
    for (name, key) in MODALS {
        let mut fixture = Fixture::new();
        fixture.press(key);
        let opens = std::array::from_fn(|_| {
            fixture.press(K::Esc);
            fixture.press(key)
        });
        report(format!("{name} open"), opens, 16, &mut failures);
        fixture.press(K::Char('b'));
        fixture.press(K::Backspace);
        let mut keys = "branch"
            .chars()
            .map(K::Char)
            .chain([K::Backspace; 6])
            .chain("bra".chars().map(K::Char));
        let typing = std::array::from_fn(|_| fixture.press(keys.next().unwrap()));
        report(format!("{name} typing"), typing, 8, &mut failures);
    }
    assert!(failures.is_empty(), "budget violations: {failures:?}");
}
