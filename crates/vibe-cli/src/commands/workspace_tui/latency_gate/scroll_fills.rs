#![deny(unsafe_code)]
use super::super::super::syntax_rows::{Session, syntax_fixture};
use super::*;
use crate::commands::tree::tui::{
    settings::ui_prefs::MinimapStylePref,
    theme::{PaletteName, Theme, Tier},
};

// Real Crossterm output, including frame controls. Alternate with an unmeasured
// inverse event so every sample starts on the same highlighted viewport.
fn report(label: &str, limit: usize, mut step: impl FnMut(bool) -> FrameMetrics) {
    const COUNT: usize = 40;
    let mut times = [0.; COUNT];
    let mut bytes = 0;
    for t in &mut times {
        let m = step(true);
        assert!(
            m.sync_balanced && m.flushes > 0 && m.dirty_cells > 0,
            "{label}"
        );
        *t = m.elapsed.as_secs_f64() * 1000.;
        bytes = bytes.max(m.ansi_bytes);
        step(false);
    }
    times.sort_by(f64::total_cmp);
    let p95 = times[(95 * COUNT).div_ceil(100) - 1];
    println!("{label} {bytes} B p95 {p95:.4} ms");
    assert!(p95 <= 8.0, "{label}: {p95:.4} ms exceeds 8 ms");
    assert!(bytes <= limit, "{label}: {bytes} B exceeds {limit} B");
}
fn wheel(down: bool) -> MouseEvent {
    MouseEvent {
        kind: if down {
            MouseEventKind::ScrollDown
        } else {
            MouseEventKind::ScrollUp
        },
        column: 35,
        row: 10,
        modifiers: KeyModifiers::NONE,
    }
}
#[test]
#[ignore = "release wire and event latency probe"]
fn w1_editor_word_scroll_fills_gate() {
    for (w, h) in [(120, 36), (80, 24)] {
        let scroll_limit = if w == 120 { 8192 } else { 4096 };
        for tier in [Tier::T3, Tier::T2] {
            let grid = format!("{w}x{h} {tier:?}");
            for scenario in TRACKED.iter().filter(|s| s.mode != Split) {
                let root = tempfile::tempdir().unwrap();
                let path = root.path().join("doc.md");
                fs::write(&path, text(100 * 1024, false)).unwrap();
                let mut app =
                    WorkspaceApp::new(Screen::Files, None, root.path().into(), None, true);
                app.theme = Theme::new(PaletteName::MisanthropicDark, tier);
                let _ = app.open_editor(files_bridge::Origin::Files, path, None);
                assert!(app.file_edit_open());
                let mut term = Terminal::with_options(
                    MeasuringBackend::new(CountingWriter::default()),
                    TerminalOptions {
                        viewport: Viewport::Fixed(Rect::new(0, 0, w, h)),
                    },
                )
                .unwrap();
                measure_frame(&mut term, &mut app);
                for &code in scenario.from_live {
                    measure_event_and_frame(&mut term, &key(code), &mut app);
                }
                measure_frame(&mut term, &mut app);
                for scroll in [false, true] {
                    let op = if scroll { "scroll" } else { "down" };
                    report(
                        &format!("{grid} {:?} {op}", scenario.mode),
                        if scroll {
                            scroll_limit
                        } else if scenario.mode == Reading {
                            8192
                        } else {
                            600
                        },
                        |down| {
                            let event = if scroll {
                                Event::Mouse(wheel(down))
                            } else {
                                key(if down { K::Down } else { K::Up })
                            };
                            measure_event_and_frame(&mut term, &event, &mut app).frame
                        },
                    );
                }
            }
            let mut session = Session::new(
                &syntax_fixture("rs", 100 * 1024),
                "rs",
                (w, h),
                MinimapStylePref::Off,
            );
            session.theme = Theme::new(PaletteName::MisanthropicDark, tier);
            session.editor.set_page(&Default::default(), None, None);
            let baseline = session.finish(Instant::now(), true);
            assert!(baseline.parses > 0);
            for scroll in [false, true] {
                let op = if scroll { "scroll" } else { "down" };
                report(
                    &format!("{grid} Rust {op}"),
                    if scroll { scroll_limit } else { 600 },
                    |down| {
                        let start = Instant::now();
                        if scroll {
                            session.editor.handle_mouse(wheel(down), &session.theme);
                        } else {
                            session.key(if down { K::Down } else { K::Up });
                        }
                        let mut frame = session.draw(false);
                        frame.elapsed = start.elapsed();
                        frame
                    },
                );
            }
        }
    }
}

#[test]
#[ignore = "release wire and event latency probe"]
fn editor_node_region_change() {
    for (w, h, limit) in [(80, 24, 4096), (120, 36, 8192)] {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("regions.md");
        fs::write(
            &path,
            "# First\nText\n# Second\n```rust\n    foo();\n```\n\nNext paragraph.\n",
        )
        .unwrap();
        let mut app = WorkspaceApp::new(Screen::Files, None, root.path().into(), None, true);
        app.theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
        let _ = app.open_editor(files_bridge::Origin::Files, path, None);
        assert!(app.file_edit_open());
        let mut term = Terminal::with_options(
            MeasuringBackend::new(CountingWriter::default()),
            TerminalOptions {
                viewport: Viewport::Fixed(Rect::new(0, 0, w, h)),
            },
        )
        .unwrap();
        measure_frame(&mut term, &mut app);
        for boundary in ["heading", "injection", "Zen focus"] {
            if boundary == "Zen focus" {
                app.toggle_editor_zen(std::time::Instant::now());
                app.expire_zen_hint(std::time::Instant::now() + std::time::Duration::from_secs(30));
                measure_frame(&mut term, &mut app);
            }
            if boundary != "Zen focus" {
                measure_event_and_frame(&mut term, &key(K::Down), &mut app);
            }
            report(
                &format!("Editor node/region change {boundary} {w}x{h}"),
                limit,
                |down| {
                    measure_event_and_frame(
                        &mut term,
                        &key(if down { K::Down } else { K::Up }),
                        &mut app,
                    )
                    .frame
                },
            );
            measure_event_and_frame(&mut term, &key(K::Down), &mut app);
        }
    }
}
