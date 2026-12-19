#![deny(unsafe_code)]

use super::*;
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::ui::{MarkdownEditor, PreviewMode},
};
use PreviewMode::{Live, Reading, Source, Split};

const N: usize = 15;
pub(super) const TRACKED_SIZES: &[usize] = &[100 * 1024, 2 * 1024 * 1024];
struct Scenario {
    mode: PreviewMode,
    from_live: &'static [K],
}

const TRACKED: &[Scenario] = &[
    Scenario {
        mode: Live,
        from_live: &[],
    },
    Scenario {
        mode: Split,
        from_live: &[K::F(4)],
    },
    Scenario {
        mode: Source,
        from_live: &[K::F(3)],
    },
    Scenario {
        mode: Reading,
        from_live: &[K::F(3), K::F(3)],
    },
];

#[test]
fn tracks_all_four_preview_modes_with_working_shortcuts() {
    assert_eq!(TRACKED.len(), 4);
    for mode in [Live, Split, Source, Reading] {
        let scenario = TRACKED
            .iter()
            .find(|s| s.mode == mode)
            .expect("missing preview mode");
        let mut editor = MarkdownEditor::new("# Test", "doc.md", UiLang::En);
        for &code in scenario.from_live {
            let _ = editor.handle_key(KeyEvent::new(code, KeyModifiers::NONE));
        }
        assert_eq!(editor.preview_mode(), mode);
    }
}

fn markdown_baseline(
    size_bytes: usize,
    scenario: &Scenario,
) -> (tempfile::TempDir, WorkspaceApp, MeasuredTerminal) {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("doc.md");
    fs::write(&path, text(size_bytes, false)).unwrap();
    let mut app = WorkspaceApp::new(Screen::Files, None, root.path().into(), None, true);
    let _ = app.open_editor(files_bridge::Origin::Files, path.clone(), None);
    assert!(app.file_edit_open());
    let mut term = terminal();
    measure_frame(&mut term, &mut app);
    for &code in scenario.from_live {
        measure_event_and_frame(&mut term, &key(code), &mut app);
    }
    measure_frame(&mut term, &mut app);
    (root, app, term)
}

pub(super) fn measure_markdown_mode_down(
    size_bytes: usize,
    mode: PreviewMode,
) -> EventFrameMetrics {
    let scenario = TRACKED
        .iter()
        .find(|s| s.mode == mode)
        .expect("missing preview mode");
    let (_root, mut app, mut term) = markdown_baseline(size_bytes, scenario);
    measure_event_and_frame(&mut term, &key(K::Down), &mut app)
}

pub(super) fn run(failures: &mut Vec<String>) {
    println!("\nMarkdown · 120×36 · N={N} · peak cells and bytes");
    println!("| Scenario | p50/p95 (ms) | Dirty cells | ANSI B | Budget | Status |");
    println!("|---|---:|---:|---:|---:|---|");
    for &size in TRACKED_SIZES {
        for scenario in TRACKED {
            let spec = surface_spec(LatencySurface::MarkdownMode(scenario.mode));
            assert!(spec.strict_in_w1);
            let label = format!("Markdown {} KiB {} Down", size / 1024, spec.name);
            let (_root, mut app, mut term) = markdown_baseline(size, scenario);
            let mut valid = true;
            let mut times = [0.; N];
            let (mut dirty, mut bytes) = (0, 0);
            for time in &mut times {
                let m = measure_event_and_frame(&mut term, &key(K::Down), &mut app);
                valid &= m.sync_balanced && m.rendered && m.flushes > 0 && m.dirty_cells > 0;
                *time = m.elapsed.as_secs_f64() * 1000.;
                dirty = dirty.max(m.dirty_cells);
                bytes = bytes.max(m.ansi_bytes);
                measure_event_and_frame(&mut term, &key(K::Up), &mut app);
            }
            times.sort_by(f64::total_cmp);
            let median = times[N / 2];
            let p95 = times[(95 * N).div_ceil(100) - 1];
            let status = if valid && p95 <= spec.max_p95_ms && bytes <= spec.max_nav_bytes {
                "PASS"
            } else {
                failures.push(label.clone());
                "FAIL"
            };
            println!(
                "| {label} | {median:.4}/{p95:.4} | {dirty} | {bytes} | {} ms / {} B | {status} |",
                spec.max_p95_ms, spec.max_nav_bytes
            );
        }
    }
}

#[cfg(test)]
#[path = "w5_md_gate_tests.rs"]
mod w5_md_gate_tests;

#[path = "scroll_fills.rs"]
mod scroll_fills;
