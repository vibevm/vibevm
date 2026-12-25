#![deny(unsafe_code)]
use super::{
    super::agents_stage::pane::{Appearance, Display},
    measuring_backend::*,
};
use ratatui_core::{
    layout::Rect,
    terminal::{Terminal, TerminalOptions, Viewport},
};
use std::time::{Duration, Instant};
use vibe_agents::term::{Terminal as Emulator, pace::Pacer};

#[test]
#[ignore = "Tier 2 --release latency budget gate"]
fn w2_agent_panes_release_latency_gate() {
    let mut failures = vec![];
    for (width, height) in [(120, 36), (200, 60)] {
        for count in [1, 2, 4, 9] {
            if count == 9 && width < 200 {
                continue;
            }
            let mut terminal = Terminal::with_options(
                MeasuringBackend::new(CountingWriter::default()),
                TerminalOptions {
                    viewport: Viewport::Fixed(Rect::new(0, 0, width, height)),
                },
            )
            .unwrap();
            let cols = match count {
                1 => 1,
                2 if width < 160 => 1,
                9 => 3,
                _ => 2,
            };
            let rows = count as u16 / cols;
            let (w, h) = (width / cols, height / rows);
            let mut panes: Vec<_> = (0..count)
                .map(|i| {
                    let mut t = Emulator::new(w.into(), h.into(), 2000);
                    for n in 0..h - 1 {
                        t.feed(
                            format!(
                                "\x1b[36m{i}:\x1b[0m checking src/lib.rs:{n} \x1b[32mok\x1b[0m\r\n"
                            )
                            .as_bytes(),
                        );
                    }
                    (Rect::new(i as u16 % cols * w, i as u16 / cols * h, w, h), t)
                })
                .collect();
            let mut pacer = Pacer::default();
            let start = Instant::now();
            let mut times = vec![];
            let mut bytes = vec![];
            for n in 0..110 {
                let frame = measure_draw(&mut terminal, |_, buf| {
                    for (i, budget) in pacer.tick(start + Duration::from_millis(n * 34), count, 0) {
                        let output = format!(
                            "\x1b[1;38;2;80;150;255mtest\x1b[0m pane_{i}::case_{n} ... \x1b[32mok\x1b[0m\r\n"
                        );
                        assert!(output.len() <= budget);
                        panes[i].1.feed(output.as_bytes());
                    }
                    for (i, (rect, t)) in panes.iter().enumerate() {
                        Display::default().draw(
                            t,
                            buf,
                            *rect,
                            &Appearance::default(),
                            i == 0,
                            false,
                            false,
                        );
                    }
                });
                assert!(frame.sync_balanced);
                if n >= 10 {
                    times.push(frame.elapsed);
                    bytes.push(frame.ansi_bytes);
                }
            }
            times.sort();
            bytes.sort();
            eprintln!(
                "{width}x{height} panes={count} p95={:?} ansi_p95={} ansi_max={}",
                times[94], bytes[94], bytes[99]
            );
            assert!(bytes[94] > 16);
            if times[94] > Duration::from_millis(8) {
                failures.push((width, height, count));
            }
        }
    }
    assert!(failures.is_empty(), "Over budget: {failures:?}");
}
